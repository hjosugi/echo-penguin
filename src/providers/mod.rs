pub mod llm;
pub mod stt;
pub mod translate;

use crate::audio::vad::AudioChunk;
use crate::budget::{BudgetDecision, UsageLedger};
use crate::config::AppConfig;
use crate::models::{AppEvent, CapAction, SttKind, TranslateKind, Utterance};
use crate::storage::SessionRecorder;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

pub fn build_http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_default()
}

pub async fn run_pipeline(
    client: reqwest::Client,
    config: AppConfig,
    ledger: Arc<Mutex<UsageLedger>>,
    mut chunk_rx: UnboundedReceiver<AudioChunk>,
    event_tx: async_channel::Sender<AppEvent>,
    recorder: Arc<Mutex<SessionRecorder>>,
) {
    let mut next_id = 1u64;
    let mut prev_line: Option<String> = None;
    let mut stt_fallback_notified = false;
    let mut tr_fallback_notified = false;
    let target_langs = config.normalized_target_langs();

    while let Some(chunk) = chunk_rx.recv().await {
        let dur_secs = chunk.duration_secs();

        // Check STT budget / Azure F0 free-tier guard (with optional automatic relay to cheapest STT).
        let mut eff_stt_cfg = config.clone();
        let stt_decision = {
            let guard = ledger.lock().unwrap();
            match config.stt_provider {
                SttKind::AzureSpeech => guard.can_use_azure_speech(&config, dur_secs),
                SttKind::WhisperCppLocal => BudgetDecision::Allowed,
                SttKind::GeminiAudio => guard.can_use_llm(&config, 150),
                _ => guard.can_use_paid_stt(&config),
            }
        };

        if let BudgetDecision::Blocked(msg) = stt_decision {
            let mut relayed = false;
            if config.stt_provider == SttKind::AzureSpeech {
                if let Some((fb_kind, fb_model)) = config.fallback_stt_provider() {
                    let fb_allowed = {
                        let guard = ledger.lock().unwrap();
                        if fb_kind == SttKind::GeminiAudio {
                            guard.can_use_llm(&config, 150)
                        } else {
                            guard.can_use_paid_stt(&config)
                        }
                    };
                    if fb_allowed == BudgetDecision::Allowed {
                        eff_stt_cfg.stt_provider = fb_kind;
                        eff_stt_cfg.stt_model = fb_model.clone();
                        relayed = true;
                        if !stt_fallback_notified {
                            stt_fallback_notified = true;
                            let _ = event_tx
                                .send(AppEvent::Status(format!(
                                    "[無料枠リレー] Azure Speech 無料枠上限のため {fb_kind:?} ({fb_model}) へ自動切替しました"
                                )))
                                .await;
                        }
                    }
                }
            }
            if !relayed {
                let _ = event_tx
                    .send(AppEvent::CapTriggered {
                        message: msg,
                        stop_recording: config.cap_action == CapAction::StopRecording,
                    })
                    .await;
                continue;
            }
        }

        let stt_res =
            match stt::transcribe_chunk(&client, &eff_stt_cfg, chunk.wav_bytes, chunk.avg_rms).await
            {
                Ok(r) => r,
                Err(e) => {
                    let _ = event_tx.send(AppEvent::Error(e.to_string())).await;
                    continue;
                }
            };

        // Record STT usage against the provider that actually processed the chunk.
        let snap = {
            let mut guard = ledger.lock().unwrap();
            guard.record_stt(
                eff_stt_cfg.stt_provider,
                &eff_stt_cfg.stt_model,
                dur_secs,
                stt_res.gemini_input_tokens,
                stt_res.gemini_output_tokens,
            );
            guard.snapshot(&config)
        };
        let _ = event_tx.send(AppEvent::BudgetUpdated(snap)).await;

        let text = stt_res.text.trim().to_string();
        if text.is_empty() {
            continue;
        }

        let utt_id = next_id;
        next_id += 1;
        let utterance = Utterance {
            id: utt_id,
            start_ms: chunk.start_ms,
            end_ms: chunk.end_ms,
            speaker: chunk.speaker,
            source_lang: config.source_lang.clone(),
            text: text.clone(),
            translations: BTreeMap::new(),
            is_sample: false,
        };

        if let Ok(mut rec) = recorder.lock() {
            rec.append_utterance(&utterance);
        }
        let _ = event_tx
            .send(AppEvent::UtteranceAdded(utterance.clone()))
            .await;

        // Multi-language translation (all target languages in ONE request).
        if !target_langs.is_empty() && config.translate_provider != TranslateKind::None {
            let translations = match config.translate_provider {
                TranslateKind::AzureTranslator => {
                    let est_chars = (text.chars().count() as u64).saturating_mul(target_langs.len() as u64);
                    let allowed = {
                        let guard = ledger.lock().unwrap();
                        guard.can_use_azure_translator(&config, est_chars)
                    };
                    match allowed {
                        BudgetDecision::Allowed => {
                            match translate::translate_azure(&client, &config, &text, &target_langs)
                                .await
                            {
                                Ok((map, billed)) => {
                                    let snap = {
                                        let mut guard = ledger.lock().unwrap();
                                        guard.record_azure_translator(billed);
                                        guard.snapshot(&config)
                                    };
                                    let _ = event_tx.send(AppEvent::BudgetUpdated(snap)).await;
                                    map
                                }
                                Err(e) => {
                                    let _ = event_tx.send(AppEvent::Error(e.to_string())).await;
                                    BTreeMap::new()
                                }
                            }
                        }
                        BudgetDecision::Blocked(msg) => {
                            let est_tokens = llm::estimate_tokens(&text).saturating_add(120);
                            let can_relay = config.can_fallback_to_llm_translation()
                                && ledger.lock().unwrap().can_use_llm(&config, est_tokens)
                                    == BudgetDecision::Allowed;
                            if can_relay {
                                if !tr_fallback_notified {
                                    tr_fallback_notified = true;
                                    let _ = event_tx
                                        .send(AppEvent::Status(
                                            "[無料枠リレー] Azure翻訳 無料枠(195万文字)到達のため LLM一括翻訳へ自動切替しました"
                                                .into(),
                                        ))
                                        .await;
                                }
                                match translate::translate_llm_batch(
                                    &client,
                                    &config,
                                    prev_line.as_deref(),
                                    &text,
                                    &target_langs,
                                )
                                .await
                                {
                                    Ok((map, resp)) => {
                                        let snap = {
                                            let mut guard = ledger.lock().unwrap();
                                            guard.record_llm(
                                                config.llm_provider,
                                                &config.llm_model,
                                                resp.input_tokens,
                                                resp.output_tokens,
                                            );
                                            guard.snapshot(&config)
                                        };
                                        let _ = event_tx.send(AppEvent::BudgetUpdated(snap)).await;
                                        map
                                    }
                                    Err(e) => {
                                        let _ = event_tx.send(AppEvent::Error(e.to_string())).await;
                                        BTreeMap::new()
                                    }
                                }
                            } else {
                                let _ = event_tx
                                    .send(AppEvent::CapTriggered {
                                        message: msg,
                                        stop_recording: false,
                                    })
                                    .await;
                                BTreeMap::new()
                            }
                        }
                    }
                }
                TranslateKind::LlmBatch => {
                    let est_tokens = llm::estimate_tokens(&text).saturating_add(120);
                    let allowed = {
                        let guard = ledger.lock().unwrap();
                        guard.can_use_llm(&config, est_tokens)
                    };
                    match allowed {
                        BudgetDecision::Allowed => {
                            match translate::translate_llm_batch(
                                &client,
                                &config,
                                prev_line.as_deref(),
                                &text,
                                &target_langs,
                            )
                            .await
                            {
                                Ok((map, resp)) => {
                                    let snap = {
                                        let mut guard = ledger.lock().unwrap();
                                        guard.record_llm(
                                            config.llm_provider,
                                            &config.llm_model,
                                            resp.input_tokens,
                                            resp.output_tokens,
                                        );
                                        guard.snapshot(&config)
                                    };
                                    let _ = event_tx.send(AppEvent::BudgetUpdated(snap)).await;
                                    map
                                }
                                Err(e) => {
                                    let _ = event_tx.send(AppEvent::Error(e.to_string())).await;
                                    BTreeMap::new()
                                }
                            }
                        }
                        BudgetDecision::Blocked(msg) => {
                            let _ = event_tx
                                .send(AppEvent::CapTriggered {
                                    message: format!("{msg}（LLM翻訳を停止し文字起こしのみ継続します）"),
                                    stop_recording: config.cap_action == CapAction::StopRecording,
                                })
                                .await;
                            BTreeMap::new()
                        }
                    }
                }
                TranslateKind::None => BTreeMap::new(),
            };

            if !translations.is_empty() {
                if let Ok(mut rec) = recorder.lock() {
                    rec.update_translations(utt_id, &translations);
                }
                let _ = event_tx
                    .send(AppEvent::UtteranceTranslated {
                        id: utt_id,
                        translations,
                    })
                    .await;
            }
        }

        prev_line = Some(text);
    }
}
