use crate::config::AppConfig;
use crate::models::{
    estimate_gemini_audio_cost_usd, estimate_llm_cost_usd, estimate_stt_cost_usd, BudgetSnapshot,
    LlmKind, SttKind,
};
use anyhow::{Context, Result};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Stop Azure Speech F0 slightly below 5 hours (18,000s) to prevent overage/throttling.
pub const AZURE_SPEECH_F0_GUARD_SECS: f64 = 17_400.0;
/// Stop Azure Translator F0 slightly below 2,000,000 chars/month.
pub const AZURE_TRANSLATOR_F0_GUARD_CHARS: u64 = 1_950_000;
/// Cloudflare Workers AI free daily allowance (~10,000 Neurons / 46.63 Neurons/min = ~214 min/day).
/// Guard triggers at 205 min/day (~9,560 Neurons) to stay strictly inside the free tier.
pub const CLOUDFLARE_FREE_DAY_GUARD_SECS: f64 = 12_300.0;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MonthlyUsage {
    pub tokens: u64,
    pub cost_usd: f64,
    pub audio_secs: f64,
    pub azure_speech_secs: f64,
    pub azure_translator_chars: u64,
    #[serde(default)]
    pub cloudflare_day: String,
    #[serde(default)]
    pub cloudflare_day_secs: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UsageLedger {
    pub months: BTreeMap<String, MonthlyUsage>,
    #[serde(skip)]
    pub session_tokens: u64,
    #[serde(skip)]
    pub session_cost_usd: f64,
    #[serde(skip)]
    pub session_audio_secs: f64,
    #[serde(skip)]
    path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetDecision {
    Allowed,
    Blocked(String),
}

impl UsageLedger {
    pub fn default_path() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("echo-penguin")
            .join("usage.json")
    }

    pub fn load() -> Self {
        let path = Self::default_path();
        let mut ledger: Self = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        ledger.path = Some(path);
        ledger
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self::default()
    }

    pub fn current_month_key() -> String {
        Local::now().format("%Y-%m").to_string()
    }

    pub fn current_day_key() -> String {
        Local::now().format("%Y-%m-%d").to_string()
    }

    pub fn current_month(&self) -> MonthlyUsage {
        let mut m = self
            .months
            .get(&Self::current_month_key())
            .cloned()
            .unwrap_or_default();
        if m.cloudflare_day != Self::current_day_key() {
            m.cloudflare_day_secs = 0.0;
        }
        m
    }

    fn current_month_mut(&mut self) -> &mut MonthlyUsage {
        let m = self.months.entry(Self::current_month_key()).or_default();
        let today = Self::current_day_key();
        if m.cloudflare_day != today {
            m.cloudflare_day = today;
            m.cloudflare_day_secs = 0.0;
        }
        m
    }

    pub fn reset_session(&mut self) {
        self.session_tokens = 0;
        self.session_cost_usd = 0.0;
        self.session_audio_secs = 0.0;
    }

    pub fn save(&self) -> Result<()> {
        let Some(ref path) = self.path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).with_context(|| {
                format!("データディレクトリを作成できません: {}", parent.display())
            })?;
        }
        let body =
            serde_json::to_string_pretty(self).context("使用量台帳のシリアライズに失敗")?;
        std::fs::write(path, body)
            .with_context(|| format!("使用量台帳を保存できません: {}", path.display()))?;
        Ok(())
    }

    pub fn can_use_llm(&self, config: &AppConfig, estimated_tokens: u64) -> BudgetDecision {
        let month = self.current_month();
        if config.session_max_tokens > 0
            && self.session_tokens.saturating_add(estimated_tokens) > config.session_max_tokens
        {
            return BudgetDecision::Blocked(format!(
                "セッションのトークン上限 ({} / {}) に到達しました",
                self.session_tokens, config.session_max_tokens
            ));
        }
        if config.monthly_max_tokens > 0
            && month.tokens.saturating_add(estimated_tokens) > config.monthly_max_tokens
        {
            return BudgetDecision::Blocked(format!(
                "月間トークン上限 ({} / {}) に到達しました",
                month.tokens, config.monthly_max_tokens
            ));
        }
        if config.monthly_max_cost_usd > 0.0 && month.cost_usd >= config.monthly_max_cost_usd {
            return BudgetDecision::Blocked(format!(
                "月間概算コスト上限 (${:.3} / ${:.2}) に到達しました",
                month.cost_usd, config.monthly_max_cost_usd
            ));
        }
        BudgetDecision::Allowed
    }

    pub fn can_use_azure_speech(&self, config: &AppConfig, audio_secs: f64) -> BudgetDecision {
        if !config.azure_free_tier_guard {
            return BudgetDecision::Allowed;
        }
        let used = self.current_month().azure_speech_secs;
        if used + audio_secs > AZURE_SPEECH_F0_GUARD_SECS {
            return BudgetDecision::Blocked(format!(
                "Azure Speech F0 無料枠保護上限 (4時間50分/月) に到達しました ({:.1}分 使用済)",
                used / 60.0
            ));
        }
        BudgetDecision::Allowed
    }

    pub fn can_use_azure_translator(&self, config: &AppConfig, char_count: u64) -> BudgetDecision {
        if !config.azure_free_tier_guard {
            return BudgetDecision::Allowed;
        }
        let used = self.current_month().azure_translator_chars;
        if used.saturating_add(char_count) > AZURE_TRANSLATOR_F0_GUARD_CHARS {
            return BudgetDecision::Blocked(format!(
                "Azure Translator F0 無料枠保護上限 (195万文字/月) に到達しました ({used}文字 使用済)"
            ));
        }
        BudgetDecision::Allowed
    }

    pub fn can_use_cloudflare_free(&self, config: &AppConfig, audio_secs: f64) -> BudgetDecision {
        if !config.azure_free_tier_guard {
            return BudgetDecision::Allowed;
        }
        let used = self.current_month().cloudflare_day_secs;
        if used + audio_secs > CLOUDFLARE_FREE_DAY_GUARD_SECS {
            return BudgetDecision::Blocked(format!(
                "Cloudflare Workers AI 無料枠保護上限 (205分/日) に到達しました ({:.1}分 使用済)",
                used / 60.0
            ));
        }
        BudgetDecision::Allowed
    }

    pub fn can_use_paid_stt(&self, config: &AppConfig) -> BudgetDecision {
        let month = self.current_month();
        if config.monthly_max_cost_usd > 0.0 && month.cost_usd >= config.monthly_max_cost_usd {
            return BudgetDecision::Blocked(format!(
                "月間概算コスト上限 (${:.3} / ${:.2}) に到達しました",
                month.cost_usd, config.monthly_max_cost_usd
            ));
        }
        BudgetDecision::Allowed
    }

    pub fn record_stt(
        &mut self,
        kind: SttKind,
        model: &str,
        audio_secs: f64,
        gemini_input_tokens: u64,
        gemini_output_tokens: u64,
    ) {
        let cost = if kind == SttKind::GeminiAudio {
            estimate_gemini_audio_cost_usd(model, gemini_input_tokens, gemini_output_tokens)
        } else if kind == SttKind::CloudflareWhisper {
            let prev = self.current_month().cloudflare_day_secs;
            let free_remaining = (CLOUDFLARE_FREE_DAY_GUARD_SECS - prev).max(0.0);
            let overage_secs = (audio_secs - free_remaining).max(0.0);
            estimate_stt_cost_usd(kind, model, overage_secs)
        } else {
            estimate_stt_cost_usd(kind, model, audio_secs)
        };
        let tokens = gemini_input_tokens.saturating_add(gemini_output_tokens);

        self.session_audio_secs += audio_secs;
        self.session_tokens = self.session_tokens.saturating_add(tokens);
        self.session_cost_usd += cost;

        let month = self.current_month_mut();
        month.audio_secs += audio_secs;
        month.tokens = month.tokens.saturating_add(tokens);
        month.cost_usd += cost;
        if kind == SttKind::AzureSpeech {
            month.azure_speech_secs += audio_secs;
        }
        if kind == SttKind::CloudflareWhisper {
            month.cloudflare_day_secs += audio_secs;
        }
        let _ = self.save();
    }

    pub fn record_azure_translator(&mut self, billed_chars: u64) {
        let month = self.current_month_mut();
        month.azure_translator_chars = month.azure_translator_chars.saturating_add(billed_chars);
        let _ = self.save();
    }

    pub fn record_llm(
        &mut self,
        kind: LlmKind,
        model: &str,
        input_tokens: u64,
        output_tokens: u64,
    ) {
        let tokens = input_tokens.saturating_add(output_tokens);
        let cost = estimate_llm_cost_usd(kind, model, input_tokens, output_tokens);

        self.session_tokens = self.session_tokens.saturating_add(tokens);
        self.session_cost_usd += cost;

        let month = self.current_month_mut();
        month.tokens = month.tokens.saturating_add(tokens);
        month.cost_usd += cost;
        let _ = self.save();
    }

    pub fn snapshot(&self, config: &AppConfig) -> BudgetSnapshot {
        let month = self.current_month();
        let sess_ratio = if config.session_max_tokens > 0 {
            self.session_tokens as f64 / config.session_max_tokens as f64
        } else {
            0.0
        };
        let month_tok_ratio = if config.monthly_max_tokens > 0 {
            month.tokens as f64 / config.monthly_max_tokens as f64
        } else {
            0.0
        };
        let month_cost_ratio = if config.monthly_max_cost_usd > 0.0 {
            month.cost_usd / config.monthly_max_cost_usd
        } else {
            0.0
        };
        let azure_speech_ratio = if config.azure_free_tier_guard {
            month.azure_speech_secs / AZURE_SPEECH_F0_GUARD_SECS
        } else {
            0.0
        };
        let azure_trans_ratio = if config.azure_free_tier_guard {
            month.azure_translator_chars as f64 / AZURE_TRANSLATOR_F0_GUARD_CHARS as f64
        } else {
            0.0
        };
        let cf_ratio = if config.azure_free_tier_guard {
            month.cloudflare_day_secs / CLOUDFLARE_FREE_DAY_GUARD_SECS
        } else {
            0.0
        };

        let peak = sess_ratio
            .max(month_tok_ratio)
            .max(month_cost_ratio)
            .max(azure_speech_ratio)
            .max(azure_trans_ratio)
            .max(cf_ratio);

        let (state_label, warn, capped) = if peak >= 1.0 {
            ("上限到達".into(), true, true)
        } else if peak >= 0.8 {
            (format!("上限{}%", (peak * 100.0).round() as u32), true, false)
        } else {
            ("上限内".into(), false, false)
        };

        BudgetSnapshot {
            session_audio_secs: self.session_audio_secs,
            session_tokens: self.session_tokens,
            session_cost_usd: self.session_cost_usd,
            monthly_tokens: month.tokens,
            monthly_cost_usd: month.cost_usd,
            monthly_audio_secs: month.audio_secs,
            monthly_azure_speech_secs: month.azure_speech_secs,
            monthly_azure_translator_chars: month.azure_translator_chars,
            cloudflare_day_secs: month.cloudflare_day_secs,
            session_max_tokens: config.session_max_tokens,
            monthly_max_tokens: config.monthly_max_tokens,
            monthly_max_cost_usd: config.monthly_max_cost_usd,
            state_label,
            warn,
            capped,
        }
    }

    pub fn remaining_summary_tokens(&self, config: &AppConfig) -> usize {
        let mut remaining = config.summary_max_input_tokens;
        if config.session_max_tokens > 0 {
            let sess_rem = config.session_max_tokens.saturating_sub(self.session_tokens) as usize;
            remaining = remaining.min(sess_rem);
        }
        if config.monthly_max_tokens > 0 {
            let month_rem = config
                .monthly_max_tokens
                .saturating_sub(self.current_month().tokens) as usize;
            remaining = remaining.min(month_rem);
        }
        remaining
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{estimate_stt_cost_usd, ChunkMode, CostPreset};

    #[test]
    fn groq_applies_ten_second_minimum_billing() {
        let c_short = estimate_stt_cost_usd(SttKind::GroqWhisper, "whisper-large-v3-turbo", 2.0);
        let c_ten = estimate_stt_cost_usd(SttKind::GroqWhisper, "whisper-large-v3-turbo", 10.0);
        let c_twenty = estimate_stt_cost_usd(SttKind::GroqWhisper, "whisper-large-v3-turbo", 20.0);
        assert!((c_short - c_ten).abs() < 1e-12);
        assert!((c_twenty - 2.0 * c_ten).abs() < 1e-12);
    }

    #[test]
    fn deepinfra_bills_exact_duration_at_cheapest_rate() {
        // 70 hours of active speech (100h meeting with 30% VAD silence) = $0.84
        let cost = estimate_stt_cost_usd(
            SttKind::DeepInfraWhisper,
            "openai/whisper-large-v3-turbo",
            70.0 * 3600.0,
        );
        assert!((cost - 0.84).abs() < 1e-6);
    }

    #[test]
    fn cloudflare_daily_free_allowance_and_overage() {
        let cfg = AppConfig {
            azure_free_tier_guard: true,
            ..Default::default()
        };
        let mut ledger = UsageLedger::in_memory();
        ledger.record_stt(
            SttKind::CloudflareWhisper,
            "@cf/openai/whisper-large-v3-turbo",
            12_000.0, // 200 min/day -> still $0
            0,
            0,
        );
        assert!((ledger.session_cost_usd - 0.0).abs() < 1e-12);
        assert_eq!(
            ledger.can_use_cloudflare_free(&cfg, 200.0),
            BudgetDecision::Allowed
        );
        assert!(matches!(
            ledger.can_use_cloudflare_free(&cfg, 600.0),
            BudgetDecision::Blocked(_)
        ));
        // Recording 600s over the 12,300s cap bills only the 300s (5 min) overage.
        ledger.record_stt(
            SttKind::CloudflareWhisper,
            "@cf/openai/whisper-large-v3-turbo",
            600.0,
            0,
            0,
        );
        assert!((ledger.session_cost_usd - (0.00051 * 5.0)).abs() < 1e-6);
    }

    #[test]
    fn session_and_monthly_token_caps_block_llm() {
        let cfg = AppConfig {
            session_max_tokens: 1_000,
            monthly_max_tokens: 2_000,
            ..Default::default()
        };
        let mut ledger = UsageLedger::in_memory();

        assert_eq!(ledger.can_use_llm(&cfg, 400), BudgetDecision::Allowed);
        ledger.record_llm(LlmKind::Gemini, "gemini-2.5-flash-lite", 700, 150);
        assert!(matches!(
            ledger.can_use_llm(&cfg, 200),
            BudgetDecision::Blocked(_)
        ));
    }

    #[test]
    fn azure_f0_free_tier_guards_enforce_limits() {
        let mut cfg = AppConfig {
            azure_free_tier_guard: true,
            ..Default::default()
        };
        let mut ledger = UsageLedger::in_memory();

        ledger.record_stt(SttKind::AzureSpeech, "azure-f0-realtime", 17_390.0, 0, 0);
        assert_eq!(
            ledger.can_use_azure_speech(&cfg, 5.0),
            BudgetDecision::Allowed
        );
        assert!(matches!(
            ledger.can_use_azure_speech(&cfg, 20.0),
            BudgetDecision::Blocked(_)
        ));

        ledger.record_azure_translator(1_949_900);
        assert_eq!(
            ledger.can_use_azure_translator(&cfg, 50),
            BudgetDecision::Allowed
        );
        assert!(matches!(
            ledger.can_use_azure_translator(&cfg, 200),
            BudgetDecision::Blocked(_)
        ));

        cfg.azure_free_tier_guard = false;
        assert_eq!(
            ledger.can_use_azure_speech(&cfg, 20.0),
            BudgetDecision::Allowed
        );
        assert_eq!(
            ledger.can_use_azure_translator(&cfg, 200),
            BudgetDecision::Allowed
        );
    }

    #[test]
    fn relay_candidates_prioritize_free_tiers_before_paid() {
        let mut cfg = AppConfig {
            stt_provider: SttKind::CloudflareWhisper,
            llm_provider: LlmKind::NvidiaNim,
            auto_fallback_on_free_limit: true,
            openai_api_key: "sk-test".into(),
            deepinfra_api_key: "di-test".into(),
            nvidia_api_key: "nv-test".into(),
            siliconflow_api_key: "sf-test".into(),
            openrouter_api_key: "or-test".into(),
            ..Default::default()
        };

        let stt_order: Vec<SttKind> = cfg
            .stt_relay_candidates()
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        assert_eq!(
            stt_order,
            vec![
                SttKind::NvidiaNimAsr,
                SttKind::SiliconFlowAsr,
                SttKind::DeepInfraWhisper,
                SttKind::OpenAiTranscribe
            ]
        );

        let llm_order: Vec<LlmKind> = cfg
            .llm_relay_candidates()
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        assert_eq!(llm_order[0], LlmKind::NvidiaNim);
        assert_eq!(llm_order[1], LlmKind::SiliconFlow);
        assert_eq!(llm_order[2], LlmKind::OpenRouter);
        assert_eq!(llm_order[3], LlmKind::DeepInfra);
        assert_eq!(llm_order[4], LlmKind::OpenAi);

        cfg.apply_preset(CostPreset::CommercialCheapestHundredHours);
        assert_eq!(cfg.stt_provider, SttKind::DeepInfraWhisper);
        assert_eq!(cfg.chunk_mode, ChunkMode::Realtime);
    }
}
