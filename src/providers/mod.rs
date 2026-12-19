pub mod llm;
pub mod stt;
pub mod translate;

use crate::audio::vad::AudioChunk;
use crate::budget::{BudgetDecision, UsageLedger};
use crate::config::AppConfig;
use crate::models::{AppEvent, CapAction, SttKind, TranslateKind, Utterance};
use crate::providers::stt::is_rate_limit_or_quota_error;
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

fn check_stt_budget(
    ledger: &Arc<Mutex<UsageLedger>>,
    config: &AppConfig,
    kind: SttKind,
    dur_secs: f64,
) -> BudgetDecision {
    let guard = ledger.lock().unwrap();
    match kind {
        SttKind::CloudflareWhisper => guard.can_use_cloudflare_free(config, dur_secs),
        SttKind::AzureSpeech => guard.can_use_azure_speech(config, dur_secs),
        SttKind::NvidiaNimAsr | SttKind::SiliconFlowAsr | SttKind::WhisperCppLocal => {
            BudgetDecision::Allowed
        }
        SttKind::GeminiAudio => guard.can_use_llm(config, 150),
        _ => guard.can_use_paid_stt(config),
    }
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
    let mut last_relayed_stt: Option<SttKind> = None;
    let mut last_relayed_llm: Option<crate::models::LlmKind> = None;
    let target_langs = config.normalized_target_langs();

    while let Some(chunk) = chunk_rx.recv().await {
        let dur_secs = chunk.duration_secs();

        // Build STT waterfall: primary first, then configured free->cheap relay candidates.
        let mut stt_attempts: Vec<(SttKind, String)> =
            vec![(config.stt_provider, config.stt_model.clone())];
        stt_attempts.extend(config.stt_relay_candidates());

        let mut stt_outcome: Option<(SttKind, String, stt::SttResult)> = None;
        let mut last_error: Option<String> = None;
        let mut last_block: Option<String> = None;

        for (idx, (kind, model)) in stt_attempts.into_iter().enumerate() {
            match check_stt_budget(&ledger, &config, kind, dur_secs) {
                BudgetDecision::Allowed => {}
                BudgetDecision::Blocked(msg) => {
                    last_block = Some(msg);
                    continue;
                }
            }

            let mut eff_cfg = config.clone();
            eff_cfg.stt_provider = kind;
            eff_cfg.stt_model = model.clone();

            match stt::transcribe_chunk(&client, &eff_cfg, chunk.wav_bytes.clone(), chunk.avg_rms)
                .await
            {
                Ok(res) => {
                    if idx > 0 && last_relayed_stt != Some(kind) {
                        last_relayed_stt = Some(kind);
                        let _ = event_tx
                            .send(AppEvent::Status(format!(
                                "[自動リレー] STT を {kind:?} ({model}) へ切替しました"
                            )))
                            .await;
                    }
                    stt_outcome = Some((kind, model, res));
                    break;
                }
                Err(e) => {
                    let msg = e.to_string();
                    last_error = Some(msg.clone());
                    if config.auto_fallback_on_free_limit && is_rate_limit_or_quota_error(&msg) {
                        continue;
                    }
                    // Non-429 errors stop immediately unless primary is unconfigured/quota error.
                    break;
                }
            }
        }

        let Some((used_kind, used_model, stt_res)) = stt_outcome else {
            if let Some(msg) = last_error {
                let _ = event_tx.send(AppEvent::Error(msg)).await;
            } else if let Some(msg) = last_block {
                let _ = event_tx
                    .send(AppEvent::CapTriggered {
                        message: msg,
                        stop_recording: config.cap_action == CapAction::StopRecording,
                    })
                    .await;
            }
            continue;
        };

        // Record STT usage against the provider that actually processed the chunk.
        let snap = {
            let mut guard = ledger.lock().unwrap();
            guard.record_stt(
                used_kind,
                &used_model,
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

        // Multi-language simultaneous translation (single request per utterance).
        if !target_langs.is_empty() && config.translate_provider != TranslateKind::None {
            let mut translations = BTreeMap::new();
            let mut try_llm_waterfall = config.translate_provider == TranslateKind::LlmBatch;

            if config.translate_provider == TranslateKind::AzureTranslator {
                let est_chars =
                    (text.chars().count() as u64).saturating_mul(target_langs.len() as u64);
                let allowed = ledger
                    .lock()
                    .unwrap()
                    .can_use_azure_translator(&config, est_chars);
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
                                translations = map;
                            }
                            Err(e) => {
                                let msg = e.to_string();
                                if config.auto_fallback_on_free_limit
                                    && is_rate_limit_or_quota_error(&msg)
                                {
                                    try_llm_waterfall = true;
                                } else {
                                    let _ = event_tx.send(AppEvent::Error(msg)).await;
                                }
                            }
                        }
                    }
                    BudgetDecision::Blocked(msg) => {
                        if config.auto_fallback_on_free_limit {
                            try_llm_waterfall = true;
                        } else {
                            let _ = event_tx
                                .send(AppEvent::CapTriggered {
                                    message: msg,
                                    stop_recording: false,
                                })
                                .await;
                        }
                    }
                }
            }

            if try_llm_waterfall {
                let est_tokens = llm::estimate_tokens(&text).saturating_add(120);
                let can_llm = ledger.lock().unwrap().can_use_llm(&config, est_tokens);
                match can_llm {
                    BudgetDecision::Allowed => {
                        let candidates = config.llm_relay_candidates();
                        for (idx, (llm_kind, llm_model)) in candidates.into_iter().enumerate() {
                            let mut eff_cfg = config.clone();
                            eff_cfg.llm_provider = llm_kind;
                            eff_cfg.llm_model = llm_model.clone();

                            match translate::translate_llm_batch(
                                &client,
                                &eff_cfg,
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
                                            llm_kind,
                                            &llm_model,
                                            resp.input_tokens,
                                            resp.output_tokens,
                                        );
                                        guard.snapshot(&config)
                                    };
                                    let _ = event_tx.send(AppEvent::BudgetUpdated(snap)).await;
                                    if (config.translate_provider == TranslateKind::AzureTranslator
                                        || idx > 0)
                                        && last_relayed_llm != Some(llm_kind)
                                    {
                                        last_relayed_llm = Some(llm_kind);
                                        let _ = event_tx
                                            .send(AppEvent::Status(format!(
                                                "[自動リレー] 翻訳を {llm_kind:?} ({llm_model}) で継続中"
                                            )))
                                            .await;
                                    }
                                    translations = map;
                                    break;
                                }
                                Err(e) => {
                                    let msg = e.to_string();
                                    if config.auto_fallback_on_free_limit
                                        && is_rate_limit_or_quota_error(&msg)
                                    {
                                        continue;
                                    }
                                    let _ = event_tx.send(AppEvent::Error(msg)).await;
                                    break;
                                }
                            }
                        }
                    }
                    BudgetDecision::Blocked(msg) => {
                        let _ = event_tx
                            .send(AppEvent::CapTriggered {
                                message: format!(
                                    "{msg}（LLM翻訳を停止し文字起こしのみ継続します）"
                                ),
                                stop_recording: config.cap_action == CapAction::StopRecording,
                            })
                            .await;
                    }
                }
            }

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
