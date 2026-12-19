use crate::config::AppConfig;
use crate::models::{LlmKind, Utterance};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct LlmResponse {
    pub text: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// Conservative heuristic for mixed Japanese/English token estimation (~3 chars/token).
pub fn estimate_tokens(text: &str) -> u64 {
    let chars = text.chars().count() as u64;
    chars.div_ceil(3).max(1)
}

pub async fn complete_chat(
    client: &reqwest::Client,
    config: &AppConfig,
    system_prompt: &str,
    user_prompt: &str,
    max_output_tokens: u32,
    json_mode: bool,
) -> Result<LlmResponse> {
    match config.llm_provider {
        LlmKind::Gemini => {
            complete_gemini(client, config, system_prompt, user_prompt, max_output_tokens, json_mode).await
        }
        LlmKind::Anthropic => {
            complete_anthropic(client, config, system_prompt, user_prompt, max_output_tokens).await
        }
        LlmKind::OpenAi => {
            let key = config.effective_openai_key();
            if key.is_empty() {
                bail!("OPENAI_API_KEY が未設定です");
            }
            complete_openai_compat(
                client,
                "https://api.openai.com/v1/chat/completions",
                Some(&key),
                &config.llm_model,
                system_prompt,
                user_prompt,
                max_output_tokens,
                json_mode,
            )
            .await
        }
        LlmKind::NvidiaNim => {
            let key = config.effective_nvidia_key();
            if key.is_empty() {
                bail!("NVIDIA_API_KEY が未設定です");
            }
            complete_openai_compat(
                client,
                "https://integrate.api.nvidia.com/v1/chat/completions",
                Some(&key),
                &config.llm_model,
                system_prompt,
                user_prompt,
                max_output_tokens,
                false,
            )
            .await
        }
        LlmKind::DeepInfra => {
            let key = config.effective_deepinfra_key();
            if key.is_empty() {
                bail!("DEEPINFRA_API_KEY が未設定です");
            }
            complete_openai_compat(
                client,
                "https://api.deepinfra.com/v1/openai/chat/completions",
                Some(&key),
                &config.llm_model,
                system_prompt,
                user_prompt,
                max_output_tokens,
                json_mode,
            )
            .await
        }
        LlmKind::SiliconFlow => {
            let key = config.effective_siliconflow_key();
            if key.is_empty() {
                bail!("SILICONFLOW_API_KEY が未設定です");
            }
            complete_openai_compat(
                client,
                "https://api.siliconflow.com/v1/chat/completions",
                Some(&key),
                &config.llm_model,
                system_prompt,
                user_prompt,
                max_output_tokens,
                false,
            )
            .await
        }
        LlmKind::SambaNova => {
            let key = config.effective_sambanova_key();
            if key.is_empty() {
                bail!("SAMBANOVA_API_KEY が未設定です");
            }
            complete_openai_compat(
                client,
                "https://api.sambanova.ai/v1/chat/completions",
                Some(&key),
                &config.llm_model,
                system_prompt,
                user_prompt,
                max_output_tokens,
                false,
            )
            .await
        }
        LlmKind::Cerebras => {
            let key = config.effective_cerebras_key();
            if key.is_empty() {
                bail!("CEREBRAS_API_KEY が未設定です");
            }
            complete_openai_compat(
                client,
                "https://api.cerebras.ai/v1/chat/completions",
                Some(&key),
                &config.llm_model,
                system_prompt,
                user_prompt,
                max_output_tokens,
                false,
            )
            .await
        }
        LlmKind::OpenRouter => {
            let key = config.effective_openrouter_key();
            if key.is_empty() {
                bail!("OPENROUTER_API_KEY が未設定です");
            }
            complete_openai_compat(
                client,
                "https://openrouter.ai/api/v1/chat/completions",
                Some(&key),
                &config.llm_model,
                system_prompt,
                user_prompt,
                max_output_tokens,
                false,
            )
            .await
        }
        LlmKind::CloudflareAi => {
            let token = config.effective_cloudflare_token();
            let account = config.effective_cloudflare_account_id();
            if token.is_empty() || account.is_empty() {
                bail!("CLOUDFLARE_API_TOKEN と CLOUDFLARE_ACCOUNT_ID が未設定です");
            }
            let url = format!(
                "https://api.cloudflare.com/client/v4/accounts/{account}/ai/v1/chat/completions"
            );
            complete_openai_compat(
                client,
                &url,
                Some(&token),
                &config.llm_model,
                system_prompt,
                user_prompt,
                max_output_tokens,
                false,
            )
            .await
        }
        LlmKind::Mistral => {
            let key = config.effective_mistral_key();
            if key.is_empty() {
                bail!("MISTRAL_API_KEY が未設定です");
            }
            complete_openai_compat(
                client,
                "https://api.mistral.ai/v1/chat/completions",
                Some(&key),
                &config.llm_model,
                system_prompt,
                user_prompt,
                max_output_tokens,
                json_mode,
            )
            .await
        }
        LlmKind::Groq => {
            let key = config.effective_groq_key();
            if key.is_empty() {
                bail!("GROQ_API_KEY が未設定です");
            }
            complete_openai_compat(
                client,
                "https://api.groq.com/openai/v1/chat/completions",
                Some(&key),
                &config.llm_model,
                system_prompt,
                user_prompt,
                max_output_tokens,
                json_mode,
            )
            .await
        }
        LlmKind::OpenAiCompatible => {
            let base = config.llm_custom_base_url.trim().trim_end_matches('/');
            if base.is_empty() {
                bail!("カスタム LLM の Base URL が未設定です");
            }
            let url = format!("{base}/chat/completions");
            let key_opt = if config.custom_api_key.trim().is_empty() {
                None
            } else {
                Some(config.custom_api_key.trim())
            };
            complete_openai_compat(
                client,
                &url,
                key_opt,
                &config.llm_model,
                system_prompt,
                user_prompt,
                max_output_tokens,
                json_mode,
            )
            .await
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn complete_openai_compat(
    client: &reqwest::Client,
    url: &str,
    bearer_key: Option<&str>,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    max_output_tokens: u32,
    json_mode: bool,
) -> Result<LlmResponse> {
    let mut payload = json!({
        "model": model,
        "messages": [
            {"role": "system", "content": system_prompt},
            {"role": "user", "content": user_prompt}
        ],
        "temperature": 0.1,
        "max_tokens": max_output_tokens
    });
    if json_mode {
        payload["response_format"] = json!({"type": "json_object"});
    }

    let mut req = client.post(url).json(&payload);
    if let Some(key) = bearer_key {
        req = req.bearer_auth(key);
    }

    let resp = req.send().await.context("LLM API リクエストに失敗しました")?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("LLM API エラー ({status}): {}", truncate(&body, 280));
    }

    let val: Value = serde_json::from_str(&body).context("LLM JSON 解析に失敗しました")?;
    let text = val
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let in_tok = val
        .pointer("/usage/prompt_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| estimate_tokens(system_prompt) + estimate_tokens(user_prompt));
    let out_tok = val
        .pointer("/usage/completion_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| estimate_tokens(&text));

    Ok(LlmResponse {
        text,
        input_tokens: in_tok,
        output_tokens: out_tok,
    })
}

async fn complete_gemini(
    client: &reqwest::Client,
    config: &AppConfig,
    system_prompt: &str,
    user_prompt: &str,
    max_output_tokens: u32,
    json_mode: bool,
) -> Result<LlmResponse> {
    let key = config.effective_gemini_key();
    if key.is_empty() {
        bail!("GEMINI_API_KEY が未設定です");
    }
    let model = if config.llm_model.trim().is_empty() {
        "gemini-2.5-flash-lite"
    } else {
        config.llm_model.trim()
    };
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={key}"
    );
    let mut gen_cfg = json!({
        "temperature": 0.1,
        "maxOutputTokens": max_output_tokens
    });
    if json_mode {
        gen_cfg["responseMimeType"] = json!("application/json");
    }

    let payload = json!({
        "systemInstruction": {"parts": [{"text": system_prompt}]},
        "contents": [{"role": "user", "parts": [{"text": user_prompt}]}],
        "generationConfig": gen_cfg
    });

    let resp = client
        .post(&url)
        .json(&payload)
        .send()
        .await
        .context("Gemini API リクエストに失敗しました")?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("Gemini API エラー ({status}): {}", truncate(&body, 280));
    }

    let val: Value = serde_json::from_str(&body).context("Gemini JSON 解析に失敗しました")?;
    let text = val
        .pointer("/candidates/0/content/parts/0/text")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let in_tok = val
        .pointer("/usageMetadata/promptTokenCount")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| estimate_tokens(system_prompt) + estimate_tokens(user_prompt));
    let out_tok = val
        .pointer("/usageMetadata/candidatesTokenCount")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| estimate_tokens(&text));

    Ok(LlmResponse {
        text,
        input_tokens: in_tok,
        output_tokens: out_tok,
    })
}

async fn complete_anthropic(
    client: &reqwest::Client,
    config: &AppConfig,
    system_prompt: &str,
    user_prompt: &str,
    max_output_tokens: u32,
) -> Result<LlmResponse> {
    let key = config.effective_anthropic_key();
    if key.is_empty() {
        bail!("ANTHROPIC_API_KEY が未設定です");
    }
    let payload = json!({
        "model": config.llm_model,
        "max_tokens": max_output_tokens,
        "temperature": 0.1,
        "system": system_prompt,
        "messages": [{"role": "user", "content": user_prompt}]
    });

    let resp = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .json(&payload)
        .send()
        .await
        .context("Anthropic API リクエストに失敗しました")?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("Anthropic API エラー ({status}): {}", truncate(&body, 280));
    }

    let val: Value = serde_json::from_str(&body).context("Anthropic JSON 解析に失敗しました")?;
    let text = val
        .pointer("/content/0/text")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let in_tok = val
        .pointer("/usage/input_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| estimate_tokens(system_prompt) + estimate_tokens(user_prompt));
    let out_tok = val
        .pointer("/usage/output_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| estimate_tokens(&text));

    Ok(LlmResponse {
        text,
        input_tokens: in_tok,
        output_tokens: out_tok,
    })
}

/// Formats utterances compactly and bounds character count to fit `max_input_tokens`.
pub fn format_bounded_transcript(utterances: &[Utterance], max_input_tokens: usize) -> (String, bool) {
    let max_chars = max_input_tokens.max(300).saturating_mul(3);
    let lines: Vec<String> = utterances
        .iter()
        .filter(|u| !u.text.trim().is_empty())
        .map(|u| {
            format!(
                "[{} {}] {}",
                Utterance::format_mm_ss(u.start_ms),
                u.display_speaker(),
                u.text.trim()
            )
        })
        .collect();

    let joined = lines.join("\n");
    if joined.chars().count() <= max_chars || lines.len() <= 6 {
        return (joined, false);
    }

    // Deterministically keep opening, closing, and evenly sampled middle lines.
    let head_count = (lines.len() / 5).clamp(2, 10);
    let tail_count = (lines.len() / 5).clamp(2, 10);
    let head: Vec<String> = lines[..head_count].to_vec();
    let tail: Vec<String> = lines[lines.len() - tail_count..].to_vec();
    let used_chars: usize = head.iter().chain(tail.iter()).map(|l| l.chars().count() + 1).sum();
    let mid_budget = max_chars.saturating_sub(used_chars + 40);

    let middle = &lines[head_count..lines.len() - tail_count];
    let mut picked_mid = Vec::new();
    let mut cur = 0usize;
    if !middle.is_empty() && mid_budget > 0 {
        let step = (middle.len() / ((mid_budget / 60).max(1))).max(1);
        for (i, line) in middle.iter().enumerate() {
            if i % step == 0 {
                let len = line.chars().count() + 1;
                if cur + len <= mid_budget {
                    picked_mid.push(line.clone());
                    cur += len;
                }
            }
        }
    }

    let mut combined = head;
    combined.push("[...トークン上限のため一部中略...]".to_string());
    combined.extend(picked_mid);
    combined.push("[...トークン上限のため一部中略...]".to_string());
    combined.extend(tail);
    (combined.join("\n"), true)
}

pub async fn summarize_session(
    client: &reqwest::Client,
    config: &AppConfig,
    utterances: &[Utterance],
    max_input_tokens: usize,
) -> Result<(LlmResponse, bool)> {
    if utterances.is_empty() {
        bail!("要約する文字起こしがありません");
    }
    let (transcript, truncated) = format_bounded_transcript(utterances, max_input_tokens);
    let system_prompt = "あなたは会議・講義ノートの要約アシスタントです。事実に基づき簡潔な日本語Markdownで出力してください。見出しは「## 概要」「## 主な論点と決定事項」「## アクションアイテム」を使ってください。";
    let user_prompt = if truncated {
        format!("以下はトークン上限に合わせて抜粋した文字起こしです。要約してください。\n\n{transcript}")
    } else {
        format!("以下の文字起こしを要約してください。\n\n{transcript}")
    };

    let resp = complete_chat(client, config, system_prompt, &user_prompt, 1024, false).await?;
    Ok((resp, truncated))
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
    use crate::models::Speaker;
    use std::collections::BTreeMap;

    #[test]
    fn bounded_transcript_compresses_long_meetings() {
        let utterances: Vec<Utterance> = (0..120)
            .map(|i| Utterance {
                id: i,
                start_ms: i * 5_000,
                end_ms: i * 5_000 + 4_000,
                speaker: Speaker::SelfMic,
                source_lang: "ja".into(),
                text: format!("これはテスト発話の番号 {i} で、十分な長さのテキストを含んでいます。"),
                translations: BTreeMap::new(),
                is_sample: false,
            })
            .collect();

        let (text, truncated) = format_bounded_transcript(&utterances, 500);
        assert!(truncated);
        assert!(text.contains("中略"));
        assert!(text.contains("番号 0"));
        assert!(text.contains("番号 119"));
    }
}
