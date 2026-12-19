use crate::models::Utterance;

#[derive(Debug, Clone)]
pub enum SubtitleLangMode {
    Original,
    SingleLang(String),
    StackedAll(Vec<String>),
}

pub fn format_srt_time(ms: u64) -> String {
    let hrs = ms / 3_600_000;
    let mins = (ms % 3_600_000) / 60_000;
    let secs = (ms % 60_000) / 1_000;
    let millis = ms % 1_000;
    format!("{hrs:02}:{mins:02}:{secs:02},{millis:03}")
}

pub fn format_vtt_time(ms: u64) -> String {
    let hrs = ms / 3_600_000;
    let mins = (ms % 3_600_000) / 60_000;
    let secs = (ms % 60_000) / 1_000;
    let millis = ms % 1_000;
    format!("{hrs:02}:{mins:02}:{secs:02}.{millis:03}")
}

fn render_cue_text(u: &Utterance, mode: &SubtitleLangMode, show_speaker: bool) -> String {
    let prefix = if show_speaker {
        format!("{}: ", u.display_speaker())
    } else {
        String::new()
    };

    match mode {
        SubtitleLangMode::Original => format!("{prefix}{}", u.text.trim()),
        SubtitleLangMode::SingleLang(code) => {
            let line = u
                .translations
                .get(code)
                .map(String::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| u.text.trim());
            format!("{prefix}{}", line.trim())
        }
        SubtitleLangMode::StackedAll(langs) => {
            let mut lines = vec![format!("{prefix}{}", u.text.trim())];
            for code in langs {
                if let Some(tr) = u.translations.get(code) {
                    let trimmed = tr.trim();
                    if !trimmed.is_empty() {
                        lines.push(trimmed.to_string());
                    }
                }
            }
            lines.join("\n")
        }
    }
}

fn has_multiple_speakers(utterances: &[Utterance]) -> bool {
    if utterances.len() <= 1 {
        return false;
    }
    let first = utterances[0].display_speaker();
    utterances.iter().any(|u| u.display_speaker() != first)
}

pub fn to_srt(utterances: &[Utterance], mode: &SubtitleLangMode) -> String {
    let show_speaker = has_multiple_speakers(utterances);
    let mut out = String::new();
    let mut index = 1usize;

    for u in utterances {
        if u.text.trim().is_empty() {
            continue;
        }
        let end = u.end_ms.max(u.start_ms + 500);
        out.push_str(&format!(
            "{index}\n{} --> {}\n{}\n\n",
            format_srt_time(u.start_ms),
            format_srt_time(end),
            render_cue_text(u, mode, show_speaker)
        ));
        index += 1;
    }
    out
}

pub fn to_vtt(utterances: &[Utterance], mode: &SubtitleLangMode) -> String {
    let show_speaker = has_multiple_speakers(utterances);
    let mut out = String::from("WEBVTT\n\n");

    for u in utterances {
        if u.text.trim().is_empty() {
            continue;
        }
        let end = u.end_ms.max(u.start_ms + 500);
        out.push_str(&format!(
            "{} --> {}\n{}\n\n",
            format_vtt_time(u.start_ms),
            format_vtt_time(end),
            render_cue_text(u, mode, show_speaker)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::sample_utterances;

    #[test]
    fn generates_valid_srt_and_vtt_multilang() {
        let items = sample_utterances();
        let srt = to_srt(
            &items,
            &SubtitleLangMode::StackedAll(vec!["en".into(), "zh-Hans".into()]),
        );
        assert!(srt.contains("00:00:00,000 --> 00:00:04,800"));
        assert!(srt.contains("Let's review the transcription cost"));
        assert!(srt.contains("我们来回顾一下本周会议"));

        let vtt = to_vtt(&items, &SubtitleLangMode::SingleLang("en".into()));
        assert!(vtt.starts_with("WEBVTT\n\n"));
        assert!(vtt.contains("00:00:05.200 --> 00:00:11.400"));
        assert!(vtt.contains("Azure Translator free tier"));
    }

    #[test]
    fn timestamp_formatting_handles_hours() {
        let ms = 3_723_456; // 01:02:03.456
        assert_eq!(format_srt_time(ms), "01:02:03,456");
        assert_eq!(format_vtt_time(ms), "01:02:03.456");
    }
}
