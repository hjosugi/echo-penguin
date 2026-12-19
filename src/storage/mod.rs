pub mod gdrive;
pub mod subtitle_fmt;

use crate::config::AppConfig;
use crate::models::{BudgetSnapshot, Utterance};
use crate::storage::subtitle_fmt::{to_srt, to_vtt, SubtitleLangMode};
use anyhow::{Context, Result};
use chrono::Local;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SessionRecorder {
    pub session_dir: PathBuf,
    jsonl_path: PathBuf,
    pub utterances: Vec<Utterance>,
}

impl SessionRecorder {
    pub fn new(base_dir: &Path) -> Result<Self> {
        let stamp = Local::now().format("%Y-%m-%d_%H%M%S").to_string();
        let session_dir = base_dir.join(stamp);
        std::fs::create_dir_all(&session_dir).with_context(|| {
            format!(
                "セッション保存ディレクトリを作成できません: {}",
                session_dir.display()
            )
        })?;
        let jsonl_path = session_dir.join("segments.jsonl");
        Ok(Self {
            session_dir,
            jsonl_path,
            utterances: Vec::new(),
        })
    }

    pub fn append_utterance(&mut self, utterance: &Utterance) {
        self.utterances.push(utterance.clone());
        self.append_jsonl_line(utterance);
    }

    pub fn update_translations(&mut self, id: u64, translations: &BTreeMap<String, String>) {
        if let Some(u) = self.utterances.iter_mut().find(|x| x.id == id) {
            for (k, v) in translations {
                u.translations.insert(k.clone(), v.clone());
            }
            let copy = u.clone();
            self.append_jsonl_line(&copy);
        }
    }

    fn append_jsonl_line(&self, utterance: &Utterance) {
        if let Ok(line) = serde_json::to_string(utterance) {
            if let Ok(mut f) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.jsonl_path)
            {
                let _ = writeln!(f, "{line}");
            }
        }
    }
}

#[derive(Serialize)]
struct TranscriptBundle<'a> {
    created_at: String,
    source_lang: &'a str,
    target_langs: Vec<String>,
    stt_provider: String,
    stt_model: &'a str,
    translate_provider: String,
    llm_provider: String,
    llm_model: &'a str,
    session_audio_secs: f64,
    session_tokens: u64,
    session_cost_usd: f64,
    utterances: &'a [Utterance],
    summary: &'a str,
}

pub fn save_session_bundle(
    session_dir: &Path,
    config: &AppConfig,
    utterances: &[Utterance],
    summary: &str,
    snapshot: &BudgetSnapshot,
) -> Result<PathBuf> {
    std::fs::create_dir_all(session_dir).with_context(|| {
        format!(
            "保存先ディレクトリを作成できません: {}",
            session_dir.display()
        )
    })?;

    let target_langs = config.normalized_target_langs();

    // 1. Original subtitles
    std::fs::write(
        session_dir.join("subtitles.orig.srt"),
        to_srt(utterances, &SubtitleLangMode::Original),
    )?;
    std::fs::write(
        session_dir.join("subtitles.orig.vtt"),
        to_vtt(utterances, &SubtitleLangMode::Original),
    )?;

    // 2. Per-language & stacked bilingual/multilingual subtitles
    for lang in &target_langs {
        let mode = SubtitleLangMode::SingleLang(lang.clone());
        std::fs::write(
            session_dir.join(format!("subtitles.{lang}.srt")),
            to_srt(utterances, &mode),
        )?;
        std::fs::write(
            session_dir.join(format!("subtitles.{lang}.vtt")),
            to_vtt(utterances, &mode),
        )?;
    }

    let stacked_mode = SubtitleLangMode::StackedAll(target_langs.clone());
    std::fs::write(
        session_dir.join("subtitles.bilingual.srt"),
        to_srt(utterances, &stacked_mode),
    )?;
    std::fs::write(
        session_dir.join("subtitles.bilingual.vtt"),
        to_vtt(utterances, &stacked_mode),
    )?;

    // 3. Markdown transcript
    let mut md = String::new();
    md.push_str(&format!(
        "# 文字起こし ({})\n\n",
        Local::now().format("%Y-%m-%d %H:%M")
    ));
    md.push_str(&format!(
        "- 音声長: {:.1}秒 / セッション消費トークン: {} / 概算コスト: ${:.4}\n",
        snapshot.session_audio_secs, snapshot.session_tokens, snapshot.session_cost_usd
    ));
    md.push_str(&format!(
        "- STT: `{:?}` (`{}`) / 翻訳: `{:?}` / LLM: `{:?}` (`{}`)\n\n",
        config.stt_provider,
        config.stt_model,
        config.translate_provider,
        config.llm_provider,
        config.llm_model
    ));
    md.push_str("## 会話ログ\n\n");
    for u in utterances {
        md.push_str(&format!(
            "### [{}] {}\n\n{}\n\n",
            Utterance::format_mm_ss(u.start_ms),
            u.display_speaker(),
            u.text.trim()
        ));
        for lang in &target_langs {
            if let Some(tr) = u.translations.get(lang) {
                if !tr.trim().is_empty() {
                    md.push_str(&format!("- `{lang}`: {}\n", tr.trim()));
                }
            }
        }
        if !u.translations.is_empty() {
            md.push('\n');
        }
    }
    std::fs::write(session_dir.join("transcript.md"), md)?;

    // 4. Structured JSON transcript
    let bundle = TranscriptBundle {
        created_at: Local::now().to_rfc3339(),
        source_lang: &config.source_lang,
        target_langs,
        stt_provider: format!("{:?}", config.stt_provider),
        stt_model: &config.stt_model,
        translate_provider: format!("{:?}", config.translate_provider),
        llm_provider: format!("{:?}", config.llm_provider),
        llm_model: &config.llm_model,
        session_audio_secs: snapshot.session_audio_secs,
        session_tokens: snapshot.session_tokens,
        session_cost_usd: snapshot.session_cost_usd,
        utterances,
        summary,
    };
    let json_body = serde_json::to_string_pretty(&bundle)?;
    std::fs::write(session_dir.join("transcript.json"), json_body)?;

    // 5. Summary Markdown
    let summary_body = if summary.trim().is_empty() {
        "# 要約\n\n（要約はまだ生成されていません）\n".to_string()
    } else {
        format!("# 要約\n\n{}\n", summary.trim())
    };
    std::fs::write(session_dir.join("summary.md"), summary_body)?;

    Ok(session_dir.to_path_buf())
}
