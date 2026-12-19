use crate::audio::vad::{AudioChunk, VadSegmenter, SAMPLE_RATE};
use crate::models::{AppEvent, CaptureSourceMode, ChunkMode, Speaker};
use anyhow::{Context, Result};
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::Direction;
use libpulse_simple_binding::Simple;
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

/// Simple 16kHz mono PCM WAV writer that patches RIFF/data sizes on drop.
pub struct StreamingWavWriter {
    writer: BufWriter<File>,
    samples_written: u32,
}

impl StreamingWavWriter {
    pub fn create(path: &PathBuf) -> Result<Self> {
        let file = File::create(path)
            .with_context(|| format!("録音ファイルを作成できません: {}", path.display()))?;
        let mut writer = BufWriter::new(file);
        writer.write_all(&[0u8; 44])?;
        Ok(Self {
            writer,
            samples_written: 0,
        })
    }

    pub fn append(&mut self, samples: &[i16]) {
        for &s in samples {
            let _ = self.writer.write_all(&s.to_le_bytes());
        }
        self.samples_written = self.samples_written.saturating_add(samples.len() as u32);
    }

    fn finalize(&mut self) {
        let data_len = self.samples_written.saturating_mul(2);
        let riff_len = 36u32.saturating_add(data_len);
        let byte_rate = SAMPLE_RATE * 2;
        let _ = self.writer.flush();
        let _ = self.writer.seek(SeekFrom::Start(0));
        let _ = self.writer.write_all(b"RIFF");
        let _ = self.writer.write_all(&riff_len.to_le_bytes());
        let _ = self.writer.write_all(b"WAVE");
        let _ = self.writer.write_all(b"fmt ");
        let _ = self.writer.write_all(&16u32.to_le_bytes());
        let _ = self.writer.write_all(&1u16.to_le_bytes());
        let _ = self.writer.write_all(&1u16.to_le_bytes());
        let _ = self.writer.write_all(&SAMPLE_RATE.to_le_bytes());
        let _ = self.writer.write_all(&byte_rate.to_le_bytes());
        let _ = self.writer.write_all(&2u16.to_le_bytes());
        let _ = self.writer.write_all(&16u16.to_le_bytes());
        let _ = self.writer.write_all(b"data");
        let _ = self.writer.write_all(&data_len.to_le_bytes());
        let _ = self.writer.flush();
    }
}

impl Drop for StreamingWavWriter {
    fn drop(&mut self) {
        self.finalize();
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_capture_threads(
    mode: CaptureSourceMode,
    mic_device: String,
    monitor_device: String,
    chunk_mode: ChunkMode,
    vad_threshold: f32,
    stop_flag: Arc<AtomicBool>,
    chunk_tx: UnboundedSender<AudioChunk>,
    event_tx: async_channel::Sender<AppEvent>,
    wav_path: Option<PathBuf>,
) -> Result<Vec<JoinHandle<()>>> {
    let wav_writer = match wav_path {
        Some(p) => Some(Arc::new(Mutex::new(StreamingWavWriter::create(&p)?))),
        None => None,
    };

    let mut targets: Vec<(String, Speaker)> = Vec::new();
    match mode {
        CaptureSourceMode::MicAndSystem => {
            targets.push((mic_device, Speaker::SelfMic));
            targets.push((monitor_device, Speaker::RemoteSystem));
        }
        CaptureSourceMode::MicOnly => {
            targets.push((mic_device, Speaker::SelfMic));
        }
        CaptureSourceMode::SystemOnly => {
            targets.push((monitor_device, Speaker::RemoteSystem));
        }
    }

    let write_audio_enabled = matches!(mode, CaptureSourceMode::MicOnly | CaptureSourceMode::SystemOnly);
    let mut handles = Vec::new();

    for (idx, (device, speaker)) in targets.into_iter().enumerate() {
        let stop = Arc::clone(&stop_flag);
        let tx = chunk_tx.clone();
        let ev_tx = event_tx.clone();
        // Record mic stream directly to WAV in single-source or dual-source (primary track).
        let wav_ref = if write_audio_enabled || idx == 0 {
            wav_writer.clone()
        } else {
            None
        };

        let handle = thread::Builder::new()
            .name(format!("ep-cap-{speaker:?}"))
            .spawn(move || {
                run_single_capture(
                    &device,
                    speaker,
                    chunk_mode,
                    vad_threshold,
                    stop,
                    tx,
                    ev_tx,
                    wav_ref,
                );
            })
            .context("録音スレッドの起動に失敗しました")?;
        handles.push(handle);
    }

    Ok(handles)
}

#[allow(clippy::too_many_arguments)]
fn run_single_capture(
    device: &str,
    speaker: Speaker,
    chunk_mode: ChunkMode,
    vad_threshold: f32,
    stop_flag: Arc<AtomicBool>,
    chunk_tx: UnboundedSender<AudioChunk>,
    event_tx: async_channel::Sender<AppEvent>,
    wav_writer: Option<Arc<Mutex<StreamingWavWriter>>>,
) {
    let spec = Spec {
        format: Format::S16le,
        channels: 1,
        rate: SAMPLE_RATE,
    };

    let dev_opt = if device.trim().is_empty() {
        None
    } else {
        Some(device.trim())
    };

    let stream_name = match speaker {
        Speaker::SelfMic => "echo-penguin-mic",
        Speaker::RemoteSystem => "echo-penguin-monitor",
        _ => "echo-penguin-audio",
    };

    let simple = match Simple::new(
        None,
        "echo-penguin",
        Direction::Record,
        dev_opt,
        stream_name,
        &spec,
        None,
        None,
    ) {
        Ok(s) => s,
        Err(e) => {
            let _ = event_tx.send_blocking(AppEvent::Error(format!(
                "音声入力を開けませんでした ({} / {}): {e}",
                speaker.label(),
                device
            )));
            return;
        }
    };

    let mut vad = VadSegmenter::new(speaker, chunk_mode, vad_threshold);
    // 100ms chunk = 1600 samples = 3200 bytes.
    let mut byte_buf = vec![0u8; 3200];
    let mut sample_buf = Vec::with_capacity(1600);
    let mut last_level_emit = Instant::now();

    while !stop_flag.load(Ordering::Relaxed) {
        if let Err(e) = simple.read(&mut byte_buf) {
            let _ = event_tx.send_blocking(AppEvent::Error(format!(
                "音声読み取りエラー ({}): {e}",
                speaker.label()
            )));
            break;
        }

        sample_buf.clear();
        for pair in byte_buf.as_chunks::<2>().0 {
            sample_buf.push(i16::from_le_bytes(*pair));
        }

        if let Some(ref writer) = wav_writer {
            if let Ok(mut w) = writer.lock() {
                w.append(&sample_buf);
            }
        }

        let (chunks, peak_rms) = vad.push_samples(&sample_buf);
        for chunk in chunks {
            if chunk_tx.send(chunk).is_err() {
                return;
            }
        }

        if last_level_emit.elapsed() >= Duration::from_millis(100) {
            last_level_emit = Instant::now();
            let _ = event_tx.try_send(AppEvent::Level { rms: peak_rms });
        }
    }

    if let Some(tail) = vad.flush() {
        let _ = chunk_tx.send(tail);
    }
}
