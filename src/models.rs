use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Speaker {
    SelfMic,
    RemoteSystem,
    Mixed,
    Sample,
}

impl Speaker {
    pub fn label(self) -> &'static str {
        match self {
            Speaker::SelfMic => "自分",
            Speaker::RemoteSystem => "相手",
            Speaker::Mixed => "音声",
            Speaker::Sample => "[見本]",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Utterance {
    pub id: u64,
    pub start_ms: u64,
    pub end_ms: u64,
    pub speaker: Speaker,
    pub source_lang: String,
    pub text: String,
    #[serde(default)]
    pub translations: BTreeMap<String, String>,
    #[serde(default)]
    pub is_sample: bool,
}

impl Utterance {
    pub fn format_mm_ss(ms: u64) -> String {
        let total_secs = ms / 1000;
        let mins = total_secs / 60;
        let secs = total_secs % 60;
        format!("{mins:02}:{secs:02}")
    }

    pub fn display_speaker(&self) -> &'static str {
        if self.is_sample {
            "[見本]"
        } else {
            self.speaker.label()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CaptureSourceMode {
    #[default]
    MicAndSystem,
    MicOnly,
    SystemOnly,
}

impl CaptureSourceMode {
    pub const ALL: &'static [CaptureSourceMode] = &[
        CaptureSourceMode::MicAndSystem,
        CaptureSourceMode::MicOnly,
        CaptureSourceMode::SystemOnly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CaptureSourceMode::MicAndSystem => "マイク + PC内部音声（話者分離: 自分 / 相手）",
            CaptureSourceMode::MicOnly => "マイクのみ",
            CaptureSourceMode::SystemOnly => "PC内部音声のみ",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChunkMode {
    #[default]
    GroqEconomical,
    Realtime,
}

impl ChunkMode {
    pub const ALL: &'static [ChunkMode] = &[ChunkMode::GroqEconomical, ChunkMode::Realtime];

    pub fn label(self) -> &'static str {
        match self {
            ChunkMode::GroqEconomical => "最安バッチ（Groq 10秒最低課金最適化）",
            ChunkMode::Realtime => "リアルタイム優先（低遅延）",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SttKind {
    #[default]
    GroqWhisper,
    AzureSpeech,
    OpenAiTranscribe,
    Deepgram,
    GeminiAudio,
    WhisperCppLocal,
}

impl SttKind {
    pub const ALL: &'static [SttKind] = &[
        SttKind::GroqWhisper,
        SttKind::AzureSpeech,
        SttKind::OpenAiTranscribe,
        SttKind::Deepgram,
        SttKind::GeminiAudio,
        SttKind::WhisperCppLocal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SttKind::GroqWhisper => "Groq Whisper（$0.04/h・無料枠あり）",
            SttKind::AzureSpeech => "Azure AI Speech（旧Bing・月5時間無料）",
            SttKind::OpenAiTranscribe => "OpenAI Audio（gpt-4o-mini-transcribe）",
            SttKind::Deepgram => "Deepgram（秒単位課金）",
            SttKind::GeminiAudio => "Google Gemini Audio（無料枠あり）",
            SttKind::WhisperCppLocal => "ローカル whisper.cpp / 互換API（無料）",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            SttKind::GroqWhisper => "whisper-large-v3-turbo",
            SttKind::AzureSpeech => "azure-f0-realtime",
            SttKind::OpenAiTranscribe => "gpt-4o-mini-transcribe",
            SttKind::Deepgram => "nova-3",
            SttKind::GeminiAudio => "gemini-2.5-flash-lite",
            SttKind::WhisperCppLocal => "whisper-1",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TranslateKind {
    #[default]
    AzureTranslator,
    LlmBatch,
    None,
}

impl TranslateKind {
    pub const ALL: &'static [TranslateKind] = &[
        TranslateKind::AzureTranslator,
        TranslateKind::LlmBatch,
        TranslateKind::None,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TranslateKind::AzureTranslator => "Azure AI Translator（旧Bing・月200万文字無料・0トークン）",
            TranslateKind::LlmBatch => "LLM一括JSON翻訳（O(1)省トークン）",
            TranslateKind::None => "翻訳オフ（文字起こしのみ）",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LlmKind {
    #[default]
    Gemini,
    OpenAi,
    Anthropic,
    Groq,
    OpenAiCompatible,
}

impl LlmKind {
    pub const ALL: &'static [LlmKind] = &[
        LlmKind::Gemini,
        LlmKind::OpenAi,
        LlmKind::Anthropic,
        LlmKind::Groq,
        LlmKind::OpenAiCompatible,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LlmKind::Gemini => "Google Gemini（AI Studio 無料枠あり）",
            LlmKind::OpenAi => "OpenAI",
            LlmKind::Anthropic => "Anthropic Claude",
            LlmKind::Groq => "Groq（高速・無料枠あり）",
            LlmKind::OpenAiCompatible => "互換API（OpenRouter / DeepSeek / Ollama等）",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            LlmKind::Gemini => "gemini-2.5-flash-lite",
            LlmKind::OpenAi => "gpt-4.1-nano",
            LlmKind::Anthropic => "claude-haiku-4-5",
            LlmKind::Groq => "llama-3.1-8b-instant",
            LlmKind::OpenAiCompatible => "llama3.2",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CapAction {
    #[default]
    StopLlmOnly,
    StopRecording,
}

impl CapAction {
    pub const ALL: &'static [CapAction] = &[CapAction::StopLlmOnly, CapAction::StopRecording];

    pub fn label(self) -> &'static str {
        match self {
            CapAction::StopLlmOnly => "LLMのみ停止（文字起こしと無料翻訳は継続）",
            CapAction::StopRecording => "録音も自動停止",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostPreset {
    HundredHoursMonthly,
    FreeTierFirst,
    CheapestPractical,
    OpenAiUnified,
    LocalZeroCost,
}

/// Pricing helpers returning conservative USD estimates.
pub fn estimate_stt_cost_usd(kind: SttKind, model: &str, audio_secs: f64) -> f64 {
    if audio_secs <= 0.0 {
        return 0.0;
    }
    match kind {
        SttKind::GroqWhisper => {
            // Groq bills a minimum of 10 seconds per audio request.
            let billed_secs = audio_secs.max(10.0);
            let hourly = if model.contains("turbo") {
                0.04
            } else {
                0.111
            };
            hourly * (billed_secs / 3600.0)
        }
        SttKind::AzureSpeech => {
            // F0 is free up to 5h/month; guard stops before overage when enabled.
            // Paid S0 fallback rate is ~$1.00/hour.
            0.0
        }
        SttKind::OpenAiTranscribe => {
            let per_min = if model.contains("mini") {
                0.003
            } else {
                0.006
            };
            per_min * (audio_secs / 60.0)
        }
        SttKind::Deepgram => {
            let per_min = if model.contains("nova-3") {
                0.0052
            } else {
                0.0043
            };
            per_min * (audio_secs / 60.0)
        }
        SttKind::GeminiAudio => {
            // Usually covered by token billing recorded separately.
            0.0
        }
        SttKind::WhisperCppLocal => 0.0,
    }
}

/// Returns (input_usd_per_1m_tokens, output_usd_per_1m_tokens).
pub fn llm_token_rates(kind: LlmKind, model: &str) -> (f64, f64) {
    let m = model.to_lowercase();
    match kind {
        LlmKind::Gemini => {
            if m.contains("flash-lite") {
                (0.10, 0.40)
            } else if m.contains("flash") {
                (0.30, 2.50)
            } else {
                (1.25, 10.0)
            }
        }
        LlmKind::OpenAi => {
            if m.contains("nano") {
                (0.10, 0.40)
            } else if m.contains("4o-mini") || m.contains("5-mini") {
                (0.15, 0.60)
            } else {
                (2.00, 8.00)
            }
        }
        LlmKind::Anthropic => {
            if m.contains("haiku") {
                (0.80, 4.00)
            } else {
                (3.00, 15.00)
            }
        }
        LlmKind::Groq => {
            if m.contains("8b") {
                (0.05, 0.08)
            } else {
                (0.59, 0.79)
            }
        }
        LlmKind::OpenAiCompatible => (0.0, 0.0),
    }
}

pub fn estimate_llm_cost_usd(
    kind: LlmKind,
    model: &str,
    input_tokens: u64,
    output_tokens: u64,
) -> f64 {
    let (in_rate, out_rate) = llm_token_rates(kind, model);
    (input_tokens as f64 / 1_000_000.0) * in_rate + (output_tokens as f64 / 1_000_000.0) * out_rate
}

pub fn estimate_gemini_audio_cost_usd(model: &str, input_tokens: u64, output_tokens: u64) -> f64 {
    let (in_rate, out_rate) = if model.to_lowercase().contains("flash-lite") {
        (0.30, 1.50)
    } else {
        (1.00, 2.50)
    };
    (input_tokens as f64 / 1_000_000.0) * in_rate + (output_tokens as f64 / 1_000_000.0) * out_rate
}

#[derive(Debug, Clone)]
pub enum AppEvent {
    Level {
        rms: f32,
    },
    RecordingStarted {
        session_dir: String,
    },
    UtteranceAdded(Utterance),
    UtteranceTranslated {
        id: u64,
        translations: BTreeMap<String, String>,
    },
    SummaryReady {
        summary: String,
    },
    Status(String),
    Error(String),
    BudgetUpdated(BudgetSnapshot),
    CapTriggered {
        message: String,
        stop_recording: bool,
    },
    SavedLocal {
        dir: String,
    },
    SyncedDrive {
        remote_path: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct BudgetSnapshot {
    pub session_audio_secs: f64,
    pub session_tokens: u64,
    pub session_cost_usd: f64,
    pub monthly_tokens: u64,
    pub monthly_cost_usd: f64,
    pub monthly_audio_secs: f64,
    pub monthly_azure_speech_secs: f64,
    pub monthly_azure_translator_chars: u64,
    pub session_max_tokens: u64,
    pub monthly_max_tokens: u64,
    pub monthly_max_cost_usd: f64,
    pub state_label: String,
    pub warn: bool,
    pub capped: bool,
}

pub fn sample_utterances() -> Vec<Utterance> {
    let mut t1 = BTreeMap::new();
    t1.insert(
        "en".into(),
        "Let's review the transcription cost and latency for this week's meetings.".into(),
    );
    t1.insert(
        "zh-Hans".into(),
        "我们来回顾一下本周会议的转录成本和延迟。".into(),
    );

    let mut t2 = BTreeMap::new();
    t2.insert(
        "en".into(),
        "Azure Translator free tier covers 2 million characters per month with zero LLM tokens."
            .into(),
    );
    t2.insert(
        "zh-Hans".into(),
        "Azure 翻译免费版每月涵盖 200 万字符，且不消耗 LLM token。".into(),
    );

    let mut t3 = BTreeMap::new();
    t3.insert(
        "en".into(),
        "Combining Groq 10-second batching keeps STT around $0.04 per hour.".into(),
    );
    t3.insert(
        "zh-Hans".into(),
        "结合 Groq 的 10 秒批处理可将语音识别成本保持在每小时约 0.04 美元。".into(),
    );

    vec![
        Utterance {
            id: 1,
            start_ms: 0,
            end_ms: 4_800,
            speaker: Speaker::SelfMic,
            source_lang: "ja".into(),
            text: "[見本] 今週の定例会議の文字起こしコストと遅延を確認しましょう。".into(),
            translations: t1,
            is_sample: true,
        },
        Utterance {
            id: 2,
            start_ms: 5_200,
            end_ms: 11_400,
            speaker: Speaker::RemoteSystem,
            source_lang: "ja".into(),
            text: "[見本] Azure Translatorの無料枠なら月200万文字までLLMトークン消費ゼロで翻訳できます。".into(),
            translations: t2,
            is_sample: true,
        },
        Utterance {
            id: 3,
            start_ms: 12_000,
            end_ms: 17_200,
            speaker: Speaker::SelfMic,
            source_lang: "ja".into(),
            text: "[見本] Groqの10秒バッチと組み合わせると、音声認識は1時間あたり約$0.04で運用できます。".into(),
            translations: t3,
            is_sample: true,
        },
    ]
}

pub const COMMON_LANGS: &[(&str, &str)] = &[
    ("en", "英語 (en)"),
    ("ja", "日本語 (ja)"),
    ("zh-Hans", "中国語・簡体 (zh-Hans)"),
    ("ko", "韓国語 (ko)"),
    ("es", "スペイン語 (es)"),
    ("fr", "フランス語 (fr)"),
    ("de", "ドイツ語 (de)"),
];
