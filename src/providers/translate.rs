use crate::config::AppConfig;
use crate::providers::llm::{complete_chat, LlmResponse};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Translates a single utterance into ALL target languages in one Azure AI Translator HTTP call.
/// Returns (translations_map, azure_billed_chars).
pub async fn translate_azure(
    client: &reqwest::Client,
    config: &AppConfig,
    text: &str,
    targets: &[String],
) -> Result<(BTreeMap<String, String>, u64)> {
    let key = config.effective_azure_translator_key();
    if key.is_empty() {
        bail!("AZURE_TRANSLATOR_KEY が未設定です（Azure AI Translator F0 のキーを入力してください）");
    }
    if targets.is_empty() || text.trim().is_empty() {
        return Ok((BTreeMap::new(), 0));
    }

    let query_to = targets
        .iter()
        .map(|l| format!("to={}", urlencoding_simple(l)))
        .collect::<Vec<_>>()
        .join("&");
    let url = format!("https://api.cognitive.microsofttranslator.com/translate?api-version=3.0&{query_to}");

    let mut req = client
        .post(&url)
        .header("Ocp-Apim-Subscription-Key", key)
        .header("Content-Type", "application/json");

    let region = config.effective_azure_translator_region();
    if !region.is_empty() && region != "global" {
        req = req.header("Ocp-Apim-Subscription-Region", region);
    }

    let body = json!([{ "Text": text }]);
    let resp = req
        .json(&body)
        .send()
        .await
        .context("Azure AI Translator リクエストに失敗しました")?;
    let status = resp.status();
    let resp_text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("Azure Translator エラー ({status}): {resp_text}");
    }

    let val: Value =
        serde_json::from_str(&resp_text).context("Azure Translator JSON 解析に失敗しました")?;
    let mut map = BTreeMap::new();
    if let Some(arr) = val.pointer("/0/translations").and_then(|v| v.as_array()) {
        for item in arr {
            if let (Some(to), Some(t)) = (
                item.get("to").and_then(|v| v.as_str()),
                item.get("text").and_then(|v| v.as_str()),
            ) {
                map.insert(to.to_string(), t.to_string());
            }
        }
    }

    // Azure bills per source character multiplied by target language count.
    let billed_chars = (text.chars().count() as u64).saturating_mul(targets.len() as u64);
    Ok((map, billed_chars))
}

/// Translates a single utterance into ALL target languages in one compact JSON LLM call.
/// Context is capped to 1 short previous line (<=120 chars) for O(1) token usage.
pub async fn translate_llm_batch(
    client: &reqwest::Client,
    config: &AppConfig,
    prev_line: Option<&str>,
    text: &str,
    targets: &[String],
) -> Result<(BTreeMap<String, String>, LlmResponse)> {
    let target_json = serde_json::to_string(targets).unwrap_or_else(|_| "[\"en\"]".into());
    let system_prompt = format!(
        "Translate the user's [Text] into every language code in {target_json}. Return ONLY a compact JSON object mapping each code to its translation. No explanations or markdown."
    );

    let user_prompt = match prev_line {
        Some(prev) if config.translate_context_line && !prev.trim().is_empty() => {
            let short_prev: String = prev.trim().chars().take(120).collect();
            format!("[Prev] {short_prev}\n[Text] {text}")
        }
        _ => format!("[Text] {text}"),
    };

    let resp = complete_chat(client, config, &system_prompt, &user_prompt, 512, true).await?;
    let map = parse_translation_json(&resp.text, targets);
    Ok((map, resp))
}

/// Parses a JSON object mapping language code -> translation, tolerating markdown fences.
pub fn parse_translation_json(raw: &str, targets: &[String]) -> BTreeMap<String, String> {
    let cleaned = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    let json_slice = if let (Some(start), Some(end)) = (cleaned.find('{'), cleaned.rfind('}')) {
        if start <= end {
            &cleaned[start..=end]
        } else {
            cleaned
        }
    } else {
        cleaned
    };

    let mut out = BTreeMap::new();
    if let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(json_slice) {
        for lang in targets {
            if let Some(val) = obj.get(lang).and_then(|v| v.as_str()) {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    out.insert(lang.clone(), trimmed.to_string());
                }
            }
        }
    }
    out
}

fn urlencoding_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_json_translations() {
        let raw = "```json\n{\"en\":\"Hello world\",\"zh-Hans\":\"你好世界\"}\n```";
        let targets = vec!["en".to_string(), "zh-Hans".to_string()];
        let parsed = parse_translation_json(raw, &targets);
        assert_eq!(parsed.get("en").map(String::as_str), Some("Hello world"));
        assert_eq!(parsed.get("zh-Hans").map(String::as_str), Some("你好世界"));
    }

    #[test]
    fn parses_json_with_extra_prose() {
        let raw = "Here you go: {\"en\":\"Test\"} done.";
        let targets = vec!["en".to_string()];
        let parsed = parse_translation_json(raw, &targets);
        assert_eq!(parsed.get("en").map(String::as_str), Some("Test"));
    }
}
