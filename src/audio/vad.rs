use crate::models::{ChunkMode, Speaker};
use std::collections::VecDeque;

pub const SAMPLE_RATE: u32 = 16_000;
/// 20ms frame at 16kHz mono.
pub const FRAME_SAMPLES: usize = 320;
const FRAME_MS: u64 = 20;
/// Keep 300ms of pre-roll so initial consonants are never clipped.
const PRE_ROLL_FRAMES: usize = 15;

#[derive(Debug, Clone)]
pub struct AudioChunk {
    pub speaker: Speaker,
    pub start_ms: u64,
    pub end_ms: u64,
    pub wav_bytes: Vec<u8>,
    pub avg_rms: f32,
}

impl AudioChunk {
    pub fn duration_secs(&self) -> f64 {
        self.end_ms.saturating_sub(self.start_ms) as f64 / 1000.0
    }
}

pub fn rms_i16(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples
        .iter()
        .map(|&s| {
            let v = s as f64 / 32768.0;
            v * v
        })
        .sum();
    (sum_sq / samples.len() as f64).sqrt() as f32
}

/// Encodes 16kHz mono signed 16-bit PCM into a standard 44-byte RIFF/WAVE buffer.
pub fn encode_wav_16k_mono(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let riff_len = 36u32.saturating_add(data_len);
    let byte_rate = SAMPLE_RATE * 2; // 16kHz * 1ch * 16bit/8

    let mut buf = Vec::with_capacity(44 + data_len as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_len.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    buf.extend_from_slice(&1u16.to_le_bytes()); // mono
    buf.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes()); // block align
    buf.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        buf.extend_from_slice(&s.to_le_bytes());
    }
    buf
}

pub struct VadSegmenter {
    speaker: Speaker,
    chunk_mode: ChunkMode,
    min_threshold: f32,
    noise_floor: f32,
    pre_roll: VecDeque<Vec<i16>>,
    active_samples: Vec<i16>,
    active_rms_sum: f64,
    active_rms_frames: u64,
    active_start_ms: u64,
    speech_ms: u64,
    trailing_silence_ms: u64,
    in_speech: bool,
    pending_frame: Vec<i16>,
    elapsed_ms: u64,
}

impl VadSegmenter {
    pub fn new(speaker: Speaker, chunk_mode: ChunkMode, min_threshold: f32) -> Self {
        Self {
            speaker,
            chunk_mode,
            min_threshold: min_threshold.max(0.002),
            noise_floor: min_threshold.max(0.002) * 0.5,
            pre_roll: VecDeque::with_capacity(PRE_ROLL_FRAMES),
            active_samples: Vec::new(),
            active_rms_sum: 0.0,
            active_rms_frames: 0,
            active_start_ms: 0,
            speech_ms: 0,
            trailing_silence_ms: 0,
            in_speech: false,
            pending_frame: Vec::with_capacity(FRAME_SAMPLES),
            elapsed_ms: 0,
        }
    }

    /// Push arbitrary-length 16kHz mono PCM samples. Returns emitted speech chunks and peak RMS.
    pub fn push_samples(&mut self, samples: &[i16]) -> (Vec<AudioChunk>, f32) {
        let mut emitted = Vec::new();
        let mut peak_rms = 0.0f32;

        self.pending_frame.extend_from_slice(samples);
        while self.pending_frame.len() >= FRAME_SAMPLES {
            let frame: Vec<i16> = self.pending_frame.drain(..FRAME_SAMPLES).collect();
            let rms = rms_i16(&frame);
            if rms > peak_rms {
                peak_rms = rms;
            }
            if let Some(chunk) = self.process_frame(frame, rms) {
                emitted.push(chunk);
            }
        }
        (emitted, peak_rms)
    }

    /// Flush any remaining spoken audio when recording stops.
    pub fn flush(&mut self) -> Option<AudioChunk> {
        if self.in_speech && self.speech_ms >= 300 && !self.active_samples.is_empty() {
            Some(self.emit_active())
        } else {
            self.reset_active();
            None
        }
    }

    fn current_threshold(&self) -> f32 {
        (self.noise_floor * 2.5).max(self.min_threshold).min(0.12)
    }

    fn process_frame(&mut self, frame: Vec<i16>, rms: f32) -> Option<AudioChunk> {
        let threshold = self.current_threshold();
        let is_speech = rms >= threshold;
        let frame_start_ms = self.elapsed_ms;
        self.elapsed_ms += FRAME_MS;

        if !self.in_speech {
            if is_speech {
                self.in_speech = true;
                let pre_roll_ms = (self.pre_roll.len() as u64) * FRAME_MS;
                self.active_start_ms = frame_start_ms.saturating_sub(pre_roll_ms);
                self.active_samples.clear();
                for prev in self.pre_roll.drain(..) {
                    self.active_samples.extend_from_slice(&prev);
                }
                self.active_samples.extend_from_slice(&frame);
                self.active_rms_sum = rms as f64;
                self.active_rms_frames = 1;
                self.speech_ms = FRAME_MS;
                self.trailing_silence_ms = 0;
            } else {
                // Slow adaptive noise floor update during silence.
                self.noise_floor = self.noise_floor * 0.96 + rms * 0.04;
                if self.pre_roll.len() >= PRE_ROLL_FRAMES {
                    self.pre_roll.pop_front();
                }
                self.pre_roll.push_back(frame);
            }
            return None;
        }

        // Currently in active segment.
        self.active_samples.extend_from_slice(&frame);
        self.active_rms_sum += rms as f64;
        self.active_rms_frames += 1;

        if is_speech {
            self.speech_ms += FRAME_MS;
            self.trailing_silence_ms = 0;
        } else {
            self.trailing_silence_ms += FRAME_MS;
        }

        let total_ms = (self.active_samples.len() as u64 * 1000) / SAMPLE_RATE as u64;
        let should_flush = match self.chunk_mode {
            ChunkMode::Realtime => {
                (self.speech_ms >= 700 && self.trailing_silence_ms >= 450) || total_ms >= 10_000
            }
            ChunkMode::GroqEconomical => {
                // Coalesce short utterances up to ~9.5-12s to minimize Groq's 10s minimum billing penalty.
                (total_ms >= 9_500 && self.trailing_silence_ms >= 250)
                    || total_ms >= 12_000
                    || (self.speech_ms >= 700 && self.trailing_silence_ms >= 1_800)
            }
        };

        if should_flush {
            if self.speech_ms >= 400 {
                return Some(self.emit_active());
            } else {
                self.reset_active();
            }
        }
        None
    }

    fn emit_active(&mut self) -> AudioChunk {
        let total_ms = (self.active_samples.len() as u64 * 1000) / SAMPLE_RATE as u64;
        let end_ms = self.active_start_ms.saturating_add(total_ms);
        let avg_rms = if self.active_rms_frames > 0 {
            (self.active_rms_sum / self.active_rms_frames as f64) as f32
        } else {
            0.0
        };
        let wav_bytes = encode_wav_16k_mono(&self.active_samples);
        let chunk = AudioChunk {
            speaker: self.speaker,
            start_ms: self.active_start_ms,
            end_ms,
            wav_bytes,
            avg_rms,
        };
        self.reset_active();
        chunk
    }

    fn reset_active(&mut self) {
        self.active_samples.clear();
        self.active_rms_sum = 0.0;
        self.active_rms_frames = 0;
        self.speech_ms = 0;
        self.trailing_silence_ms = 0;
        self.in_speech = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn silence(ms: usize) -> Vec<i16> {
        vec![0i16; ms * (SAMPLE_RATE as usize / 1000)]
    }

    fn tone(ms: usize, amp: i16) -> Vec<i16> {
        let n = ms * (SAMPLE_RATE as usize / 1000);
        (0..n)
            .map(|i| {
                let t = i as f32 / SAMPLE_RATE as f32;
                ((t * 440.0 * std::f32::consts::TAU).sin() * amp as f32) as i16
            })
            .collect()
    }

    #[test]
    fn silence_emits_no_chunks() {
        let mut vad = VadSegmenter::new(Speaker::SelfMic, ChunkMode::Realtime, 0.012);
        let (chunks, peak) = vad.push_samples(&silence(5_000));
        assert!(chunks.is_empty());
        assert_eq!(peak, 0.0);
        assert!(vad.flush().is_none());
    }

    #[test]
    fn realtime_emits_valid_wav_with_preroll() {
        let mut vad = VadSegmenter::new(Speaker::SelfMic, ChunkMode::Realtime, 0.012);
        let mut audio = silence(600);
        audio.extend(tone(1_200, 8_000));
        audio.extend(silence(600));

        let (chunks, peak) = vad.push_samples(&audio);
        assert_eq!(chunks.len(), 1);
        assert!(peak > 0.1);
        let chunk = &chunks[0];
        assert_eq!(&chunk.wav_bytes[0..4], b"RIFF");
        assert_eq!(&chunk.wav_bytes[8..12], b"WAVE");
        // Pre-roll (300ms) preserved so start_ms is ~300ms instead of 600ms.
        assert!(chunk.start_ms <= 340);
        assert!(chunk.duration_secs() > 1.8);
    }

    #[test]
    fn groq_economical_coalesces_short_utterances() {
        let mut vad = VadSegmenter::new(Speaker::SelfMic, ChunkMode::GroqEconomical, 0.012);
        let mut audio = Vec::new();
        // Two 2s utterances separated by a 600ms pause must stay in ONE chunk.
        audio.extend(tone(2_000, 8_000));
        audio.extend(silence(600));
        audio.extend(tone(2_000, 8_000));
        let (chunks, _) = vad.push_samples(&audio);
        assert!(chunks.is_empty());

        // Long 1.9s pause flushes the combined chunk.
        let (chunks, _) = vad.push_samples(&silence(1_900));
        assert_eq!(chunks.len(), 1);
        assert!(chunks[0].duration_secs() > 6.0);
    }
}
