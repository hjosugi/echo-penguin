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
    CloudflareWhisper,
    DeepInfraWhisper,
    NvidiaNimAsr,
    SiliconFlowAsr,
    GroqWhisper,
    FireworksWhisper,
    AzureSpeech,
    GeminiAudio,
    MistralVoxtral,
    OpenAiTranscribe,
    Deepgram,
    WhisperCppLocal,
}

impl SttKind {
    pub const ALL: &'static [SttKind] = &[
        SttKind::CloudflareWhisper,
        SttKind::DeepInfraWhisper,
        SttKind::NvidiaNimAsr,
        SttKind::SiliconFlowAsr,
        SttKind::GroqWhisper,
        SttKind::FireworksWhisper,
        SttKind::AzureSpeech,
        SttKind::GeminiAudio,
        SttKind::MistralVoxtral,
        SttKind::OpenAiTranscribe,
        SttKind::Deepgram,
        SttKind::WhisperCppLocal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SttKind::CloudflareWhisper => {
                "Cloudflare Workers AI（毎日約3.5h無料=月100h $0 / 超過$0.03/h）"
            }
            SttKind::DeepInfraWhisper => {
                "DeepInfra Whisper（商用最安 $0.012/h・100h約$0.84・秒課金）"
            }
            SttKind::NvidiaNimAsr => {
                "NVIDIA NIM ASR（開発者無料枠 ~40RPM $0・Parakeet日本語/Whisper）"
            }
            SttKind::SiliconFlowAsr => "SiliconFlow SenseVoiceSmall（常時無料 $0・高速多言語）",
            SttKind::GroqWhisper => "Groq Whisper（無料枠あり / $0.04/h・10秒最低課金）",
            SttKind::FireworksWhisper => "Fireworks AI Whisper（$0.054/h・秒課金）",
            SttKind::AzureSpeech => "Azure AI Speech（旧Bing・月5時間無料 F0）",
            SttKind::GeminiAudio => "Google Gemini Audio（AI Studio無料枠 / 約$0.035/h）",
            SttKind::MistralVoxtral => "Mistral Voxtral（無料Experiment枠 / $0.21/h）",
            SttKind::OpenAiTranscribe => "OpenAI Audio（gpt-4o-mini-transcribe・約$0.18/h）",
            SttKind::Deepgram => "Deepgram（秒単位課金・約$0.26〜$0.31/h）",
            SttKind::WhisperCppLocal => "ローカル whisper.cpp / 互換API（無料）",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            SttKind::CloudflareWhisper => "@cf/openai/whisper-large-v3-turbo",
            SttKind::DeepInfraWhisper => "openai/whisper-large-v3-turbo",
            SttKind::NvidiaNimAsr => "nvidia/parakeet-tdt_ctc-0.6b-ja",
            SttKind::SiliconFlowAsr => "FunAudioLLM/SenseVoiceSmall",
            SttKind::GroqWhisper => "whisper-large-v3-turbo",
            SttKind::FireworksWhisper => "whisper-v3-turbo",
            SttKind::AzureSpeech => "azure-f0-realtime",
            SttKind::GeminiAudio => "gemini-2.5-flash-lite",
            SttKind::MistralVoxtral => "voxtral-mini-latest",
            SttKind::OpenAiTranscribe => "gpt-4o-mini-transcribe",
            SttKind::Deepgram => "nova-3",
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
    NvidiaNim,
    Gemini,
    DeepInfra,
    SiliconFlow,
    SambaNova,
    Cerebras,
    OpenRouter,
    CloudflareAi,
    Groq,
    Mistral,
    OpenAi,
    Anthropic,
    OpenAiCompatible,
}

impl LlmKind {
    pub const ALL: &'static [LlmKind] = &[
        LlmKind::NvidiaNim,
        LlmKind::Gemini,
        LlmKind::DeepInfra,
        LlmKind::SiliconFlow,
        LlmKind::SambaNova,
        LlmKind::Cerebras,
        LlmKind::OpenRouter,
        LlmKind::CloudflareAi,
        LlmKind::Groq,
        LlmKind::Mistral,
        LlmKind::OpenAi,
        LlmKind::Anthropic,
        LlmKind::OpenAiCompatible,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LlmKind::NvidiaNim => "NVIDIA NIM（開発者無料枠 ~40RPM $0）",
            LlmKind::Gemini => "Google Gemini（AI Studio無料枠 / Flash-Lite）",
            LlmKind::DeepInfra => "DeepInfra（極安従量・STTとキー共通）",
            LlmKind::SiliconFlow => "SiliconFlow（常時無料 Qwen2.5-7B $0）",
            LlmKind::SambaNova => "SambaNova Cloud（カード不要無料枠・高速）",
            LlmKind::Cerebras => "Cerebras（無料枠あり・超高速）",
            LlmKind::OpenRouter => "OpenRouter（openrouter/free 無料ルーター対応）",
            LlmKind::CloudflareAi => "Cloudflare Workers AI（毎日1万Neurons無料）",
            LlmKind::Groq => "Groq（高速・無料枠あり）",
            LlmKind::Mistral => "Mistral AI（Experiment無料枠あり）",
            LlmKind::OpenAi => "OpenAI",
            LlmKind::Anthropic => "Anthropic Claude",
            LlmKind::OpenAiCompatible => "互換API（OpenRouter / DeepSeek / Ollama等）",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            LlmKind::NvidiaNim => "meta/llama-3.3-70b-instruct",
            LlmKind::Gemini => "gemini-2.5-flash-lite",
            LlmKind::DeepInfra => "Qwen/Qwen2.5-72B-Instruct",
            LlmKind::SiliconFlow => "Qwen/Qwen2.5-7B-Instruct",
            LlmKind::SambaNova => "Meta-Llama-3.3-70B-Instruct",
            LlmKind::Cerebras => "llama-3.3-70b",
            LlmKind::OpenRouter => "openrouter/free",
            LlmKind::CloudflareAi => "@cf/meta/llama-3.3-70b-instruct-fp8-fast",
            LlmKind::Groq => "llama-3.1-8b-instant",
            LlmKind::Mistral => "mistral-small-latest",
            LlmKind::OpenAi => "gpt-4.1-nano",
            LlmKind::Anthropic => "claude-haiku-4-5",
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
    ZeroCostHundredHoursRelay,
    CommercialCheapestHundredHours,
    NvidiaFreeTier,
    HundredHoursMonthly,
    OpenAiUnified,
    LocalZeroCost,
}

/// Pricing helpers returning conservative USD estimates.
pub fn estimate_stt_cost_usd(kind: SttKind, model: &str, audio_secs: f64) -> f64 {
    if audio_secs <= 0.0 {
        return 0.0;
    }
    match kind {
        SttKind::CloudflareWhisper => {
            // Free daily quota (205 min/day) is accounted in UsageLedger::record_stt.
            // Paid overage is ~$0.00051/min ($0.0306/h).
            0.00051 * (audio_secs / 60.0)
        }
        SttKind::DeepInfraWhisper => {
            // $0.00020/min = $0.012/h, no 10-second minimum rounding.
            0.00020 * (audio_secs / 60.0)
        }
        SttKind::NvidiaNimAsr | SttKind::SiliconFlowAsr | SttKind::WhisperCppLocal => 0.0,
        SttKind::FireworksWhisper => {
            // $0.0009/min = $0.054/h, billed per audio duration.
            0.0009 * (audio_secs / 60.0)
        }
        SttKind::MistralVoxtral => {
            // Voxtral Mini Transcribe batch ~$0.0035/min.
            0.0035 * (audio_secs / 60.0)
        }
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
            // F0 is free up to 5h/month; guard stops/relays before overage when enabled.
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
    }
}

/// Returns (input_usd_per_1m_tokens, output_usd_per_1m_tokens).
pub fn llm_token_rates(kind: LlmKind, model: &str) -> (f64, f64) {
    let m = model.to_lowercase();
    match kind {
        LlmKind::NvidiaNim
        | LlmKind::SiliconFlow
        | LlmKind::SambaNova
        | LlmKind::Cerebras
        | LlmKind::CloudflareAi
        | LlmKind::OpenAiCompatible => (0.0, 0.0),
        LlmKind::OpenRouter => {
            if m.contains(":free") || m == "openrouter/free" {
                (0.0, 0.0)
            } else {
                (0.15, 0.60)
            }
        }
        LlmKind::DeepInfra => {
            if m.contains("7b") || m.contains("8b") {
                (0.04, 0.06)
            } else {
                (0.13, 0.40)
            }
        }
        LlmKind::Mistral => (0.10, 0.30),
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
    pub cloudflare_day_secs: f64,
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
