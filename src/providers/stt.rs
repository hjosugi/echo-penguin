use crate::config::AppConfig;
use crate::models::SttKind;
use anyhow::{bail, Context, Result};
use base64::Engine;
use reqwest::multipart::{Form, Part};
use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct SttResult {
    pub text: String,
    pub gemini_input_tokens: u64,
    pub gemini_output_tokens: u64,
}

pub fn is_rate_limit_or_quota_error(msg: &str) -> bool {
    let lower = msg.to_lowercase();
    lower.contains("(429)")
        || lower.contains("(402)")
        || lower.contains("429 too many")
        || lower.contains("rate limit")
        || lower.contains("quota")
        || lower.contains("neurons")
        || lower.contains("exceeded")
        || lower.contains("too many requests")
        || lower.contains("insufficient_quota")
}

/// Strips FunAudioLLM/SenseVoiceSmall metadata tags such as `<|ja|><|NEUTRAL|><|Speech|>`.
pub fn strip_sensevoice_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("<|") {
        out.push_str(&rest[..start]);
        if let Some(end) = rest[start..].find("|>") {
            rest = &rest[start + end + 2..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

pub async fn transcribe_chunk(
    client: &reqwest::Client,
    config: &AppConfig,
    wav_bytes: Vec<u8>,
    avg_rms: f32,
) -> Result<SttResult> {
    let mut res = match config.stt_provider {
        SttKind::CloudflareWhisper => transcribe_cloudflare(client, config, wav_bytes).await?,
        SttKind::DeepInfraWhisper => {
            let key = config.effective_deepinfra_key();
            if key.is_empty() {
                bail!("DEEPINFRA_API_KEY が未設定です");
            }
            transcribe_openai_compatible(
                client,
                "https://api.deepinfra.com/v1/openai/audio/transcriptions",
                Some(&key),
                &config.stt_model,
                &config.source_lang,
                wav_bytes,
            )
            .await?
        }
        SttKind::NvidiaNimAsr => {
            let key = config.effective_nvidia_key();
            if key.is_empty() {
                bail!("NVIDIA_API_KEY が未設定です（build.nvidia.com の無料キーを入力してください）");
            }
            transcribe_openai_compatible(
                client,
                &config.effective_nvidia_asr_url(),
                Some(&key),
                &config.stt_model,
                &config.source_lang,
                wav_bytes,
            )
            .await?
        }
        SttKind::SiliconFlowAsr => {
            let key = config.effective_siliconflow_key();
            if key.is_empty() {
                bail!("SILICONFLOW_API_KEY が未設定です");
            }
            let mut r = transcribe_openai_compatible(
                client,
                "https://api.siliconflow.com/v1/audio/transcriptions",
                Some(&key),
                &config.stt_model,
                &config.source_lang,
                wav_bytes,
            )
            .await?;
            r.text = strip_sensevoice_tags(&r.text);
            r
        }
        SttKind::FireworksWhisper => {
            let key = config.effective_fireworks_key();
            if key.is_empty() {
                bail!("FIREWORKS_API_KEY が未設定です");
            }
            transcribe_openai_compatible(
                client,
                "https://api.fireworks.ai/inference/v1/audio/transcriptions",
                Some(&key),
                &config.stt_model,
                &config.source_lang,
                wav_bytes,
            )
            .await?
        }
        SttKind::MistralVoxtral => {
            let key = config.effective_mistral_key();
            if key.is_empty() {
                bail!("MISTRAL_API_KEY が未設定です");
            }
            transcribe_openai_compatible(
                client,
                "https://api.mistral.ai/v1/audio/transcriptions",
                Some(&key),
                &config.stt_model,
                &config.source_lang,
                wav_bytes,
            )
            .await?
        }
        SttKind::GroqWhisper => {
            let key = config.effective_groq_key();
            if key.is_empty() {
                bail!("GROQ_API_KEY が未設定です（設定・上限タブで入力してください）");
            }
            transcribe_openai_compatible(
                client,
                "https://api.groq.com/openai/v1/audio/transcriptions",
                Some(&key),
                &config.stt_model,
                &config.source_lang,
                wav_bytes,
            )
            .await?
        }
        SttKind::OpenAiTranscribe => {
            let key = config.effective_openai_key();
            if key.is_empty() {
                bail!("OPENAI_API_KEY が未設定です（設定・上限タブで入力してください）");
            }
            transcribe_openai_compatible(
                client,
                "https://api.openai.com/v1/audio/transcriptions",
                Some(&key),
                &config.stt_model,
                &config.source_lang,
                wav_bytes,
            )
            .await?
        }
        SttKind::WhisperCppLocal => {
            let url = config.stt_custom_url.trim();
            if url.is_empty() {
                bail!("ローカル whisper.cpp の URL が未設定です");
            }
            let key_opt = if config.custom_api_key.trim().is_empty() {
                None
            } else {
                Some(config.custom_api_key.trim())
            };
            transcribe_openai_compatible(
                client,
                url,
                key_opt,
                &config.stt_model,
                &config.source_lang,
                wav_bytes,
            )
            .await?
        }
        SttKind::Deepgram => transcribe_deepgram(client, config, wav_bytes).await?,
        SttKind::AzureSpeech => transcribe_azure_speech(client, config, wav_bytes).await?,
        SttKind::GeminiAudio => transcribe_gemini_audio(client, config, wav_bytes).await?,
    };

    res.text = filter_hallucination(res.text.trim(), avg_rms);
    Ok(res)
}

async fn transcribe_cloudflare(
    client: &reqwest::Client,
    config: &AppConfig,
    wav_bytes: Vec<u8>,
) -> Result<SttResult> {
    let token = config.effective_cloudflare_token();
    let account_id = config.effective_cloudflare_account_id();
    if token.is_empty() || account_id.is_empty() {
        bail!("CLOUDFLARE_API_TOKEN と CLOUDFLARE_ACCOUNT_ID が未設定です");
    }
    let model = if config.stt_model.trim().is_empty() {
        SttKind::CloudflareWhisper.default_model()
    } else {
        config.stt_model.trim()
    };
    let url = format!("https://api.cloudflare.com/client/v4/accounts/{account_id}/ai/run/{model}");
    let b64 = base64::engine::general_purpose::STANDARD.encode(&wav_bytes);
    let mut payload = json!({ "audio": b64 });
    if !config.source_lang.trim().is_empty() && config.source_lang != "auto" {
        payload["language"] = json!(config.source_lang.trim());
    }

    let resp = client
        .post(&url)
        .bearer_auth(token)
        .json(&payload)
        .send()
        .await
        .context("Cloudflare Workers AI リクエストに失敗しました")?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("Cloudflare AI エラー ({status}): {}", truncate(&body, 280));
    }

    let val: Value =
        serde_json::from_str(&body).context("Cloudflare AI JSON 解析に失敗しました")?;
    let text = val
        .pointer("/result/text")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    Ok(SttResult {
        text,
        gemini_input_tokens: 0,
        gemini_output_tokens: 0,
    })
}

async fn transcribe_openai_compatible(
    client: &reqwest::Client,
    url: &str,
    bearer_key: Option<&str>,
    model: &str,
    source_lang: &str,
    wav_bytes: Vec<u8>,
) -> Result<SttResult> {
    let file_part = Part::bytes(wav_bytes)
        .file_name("chunk.wav")
        .mime_str("audio/wav")?;
    let mut form = Form::new()
        .part("file", file_part)
        .text("model", model.to_string())
        .text("response_format", "json");

    if !source_lang.trim().is_empty() && source_lang != "auto" {
        form = form.text("language", source_lang.trim().to_string());
    }

    let mut req = client.post(url).multipart(form);
    if let Some(key) = bearer_key {
        req = req.bearer_auth(key);
    }

    let resp = req
        .send()
        .await
        .context("STT API リクエストに失敗しました")?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("STT API エラー ({status}): {}", truncate(&body, 280));
    }

    let val: Value = serde_json::from_str(&body).context("STT JSON 応答の解析に失敗しました")?;
    let text = val
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    Ok(SttResult {
        text,
        gemini_input_tokens: 0,
        gemini_output_tokens: 0,
    })
}

async fn transcribe_deepgram(
    client: &reqwest::Client,
    config: &AppConfig,
    wav_bytes: Vec<u8>,
) -> Result<SttResult> {
    let key = config.effective_deepgram_key();
    if key.is_empty() {
        bail!("DEEPGRAM_API_KEY が未設定です（設定・上限タブで入力してください）");
    }
    let model = if config.stt_model.trim().is_empty() {
        "nova-3"
    } else {
        config.stt_model.trim()
    };

    let url = if config.source_lang.trim().is_empty() || config.source_lang == "auto" {
        format!(
            "https://api.deepgram.com/v1/listen?model={model}&smart_format=true&detect_language=true"
        )
    } else {
        format!(
            "https://api.deepgram.com/v1/listen?model={model}&smart_format=true&language={}",
            config.source_lang.trim()
        )
    };

    let resp = client
        .post(&url)
        .header("Authorization", format!("Token {key}"))
        .header("Content-Type", "audio/wav")
        .body(wav_bytes)
        .send()
        .await
        .context("Deepgram リクエストに失敗しました")?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("Deepgram エラー ({status}): {}", truncate(&body, 280));
    }

    let val: Value = serde_json::from_str(&body).context("Deepgram JSON 解析に失敗しました")?;
    let text = val
        .pointer("/results/channels/0/alternatives/0/transcript")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    Ok(SttResult {
        text,
        gemini_input_tokens: 0,
        gemini_output_tokens: 0,
    })
}

async fn transcribe_azure_speech(
    client: &reqwest::Client,
    config: &AppConfig,
    wav_bytes: Vec<u8>,
) -> Result<SttResult> {
    let key = config.effective_azure_speech_key();
    if key.is_empty() {
        bail!("AZURE_SPEECH_KEY が未設定です（Azure AI Speech F0 のキーを入力してください）");
    }
    let region = config.effective_azure_speech_region();
    let locale = config.effective_azure_locale();
    let url = format!(
        "https://{region}.stt.speech.microsoft.com/speech/recognition/conversation/cognitiveservices/v1?language={locale}&format=simple"
    );

    let resp = client
        .post(&url)
        .header("Ocp-Apim-Subscription-Key", key)
        .header("Content-Type", "audio/wav; codecs=audio/pcm; samplerate=16000")
        .header("Accept", "application/json")
        .body(wav_bytes)
        .send()
        .await
        .context("Azure AI Speech リクエストに失敗しました")?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("Azure Speech エラー ({status}): {}", truncate(&body, 280));
    }

    let val: Value = serde_json::from_str(&body).context("Azure Speech JSON 解析に失敗しました")?;
    let rec_status = val
        .get("RecognitionStatus")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    if rec_status != "Success" {
        return Ok(SttResult {
            text: String::new(),
            gemini_input_tokens: 0,
            gemini_output_tokens: 0,
        });
    }
    let text = val
        .get("DisplayText")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    Ok(SttResult {
        text,
        gemini_input_tokens: 0,
        gemini_output_tokens: 0,
    })
}

async fn transcribe_gemini_audio(
    client: &reqwest::Client,
    config: &AppConfig,
    wav_bytes: Vec<u8>,
) -> Result<SttResult> {
    let key = config.effective_gemini_key();
    if key.is_empty() {
        bail!("GEMINI_API_KEY が未設定です（設定・上限タブで入力してください）");
    }
    let model = if config.stt_model.trim().is_empty() {
        "gemini-2.5-flash-lite"
    } else {
        config.stt_model.trim()
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(&wav_bytes);
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={key}"
    );
    let payload = json!({
        "contents": [{
            "parts": [
                {"text": "Transcribe the speech verbatim. Output only the spoken text with punctuation. Output an empty string if there is no speech."},
                {"inline_data": {"mime_type": "audio/wav", "data": b64}}
            ]
        }],
        "generationConfig": {
            "temperature": 0.0,
            "maxOutputTokens": 512
        }
    });

    let resp = client
        .post(&url)
        .json(&payload)
        .send()
        .await
        .context("Gemini Audio リクエストに失敗しました")?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("Gemini Audio エラー ({status}): {}", truncate(&body, 280));
    }

    let val: Value = serde_json::from_str(&body).context("Gemini Audio JSON 解析に失敗しました")?;
    let text = val
        .pointer("/candidates/0/content/parts/0/text")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let in_tok = val
        .pointer("/usageMetadata/promptTokenCount")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let out_tok = val
        .pointer("/usageMetadata/candidatesTokenCount")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    Ok(SttResult {
        text,
        gemini_input_tokens: in_tok,
        gemini_output_tokens: out_tok,
    })
}

/// Drops common Whisper hallucinations when audio energy is very low.
pub fn filter_hallucination(text: &str, avg_rms: f32) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if avg_rms < 0.025 {
        let lower = trimmed.to_lowercase();
        const HALLUCINATIONS: &[&str] = &[
            "ご視聴ありがとうございました",
            "ご視聴ありがとう",
            "チャンネル登録",
            "字幕",
            "thank you for watching",
            "thanks for watching",
            "subtitles by",
            "amara.org",
            "mbcニュース",
        ];
        if HALLUCINATIONS
            .iter()
            .any(|p| lower.contains(&p.to_lowercase()))
        {
            return String::new();
        }
    }
    trimmed.to_string()
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut out = s.chars().take(max_chars).collect::<String>();
    if s.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_sensevoice_metadata_tags() {
        assert_eq!(
            strip_sensevoice_tags("<|ja|><|NEUTRAL|><|Speech|>こんにちは世界"),
            "こんにちは世界"
        );
        assert_eq!(strip_sensevoice_tags("Plain text"), "Plain text");
    }

    #[test]
    fn detects_rate_limit_and_quota_errors() {
        assert!(is_rate_limit_or_quota_error(
            "STT API エラー (429 Too Many Requests): rate limit"
        ));
        assert!(is_rate_limit_or_quota_error(
            "Cloudflare AI エラー (429): daily neurons exceeded"
        ));
        assert!(is_rate_limit_or_quota_error(
            "OpenAI エラー (402): insufficient_quota"
        ));
        assert!(!is_rate_limit_or_quota_error(
            "STT API エラー (400 Bad Request): invalid audio"
        ));
    }
}
