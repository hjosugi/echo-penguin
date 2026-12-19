mod audio;
mod budget;
mod config;
mod models;
mod providers;
mod storage;
mod ui;

use crate::audio::discover_devices;
use crate::budget::UsageLedger;
use crate::config::AppConfig;
use crate::models::sample_utterances;
use crate::storage::gdrive::is_rclone_available;
use crate::storage::subtitle_fmt::{to_srt, to_vtt, SubtitleLangMode};
use libadwaita as adw;
use libadwaita::prelude::*;

const APP_ID: &str = "io.github.hjosugi.echo-penguin";

fn run_self_test() -> i32 {
    let cfg = AppConfig::load();
    let ledger = UsageLedger::load();
    let snap = ledger.snapshot(&cfg);
    let devices = discover_devices();
    let rclone_ok = is_rclone_available();
    let sample = sample_utterances();
    let srt = to_srt(
        &sample,
        &SubtitleLangMode::StackedAll(vec!["en".into(), "zh-Hans".into()]),
    );
    let vtt = to_vtt(&sample, &SubtitleLangMode::Original);

    let report = serde_json::json!({
        "config_path": AppConfig::config_path().to_string_lossy(),
        "local_save_dir": cfg.local_save_dir,
        "stt_provider": format!("{:?}", cfg.stt_provider),
        "stt_model": cfg.stt_model,
        "translate_provider": format!("{:?}", cfg.translate_provider),
        "llm_provider": format!("{:?}", cfg.llm_provider),
        "llm_model": cfg.llm_model,
        "azure_free_tier_guard": cfg.azure_free_tier_guard,
        "mic_sources_count": devices.mics.len(),
        "monitor_sources_count": devices.monitors.len(),
        "rclone_available": rclone_ok,
        "budget_state": snap.state_label,
        "srt_sample_ok": srt.contains("00:00:00,000 --> 00:00:04,800"),
        "vtt_sample_ok": vtt.starts_with("WEBVTT\n\n"),
        "display_wayland": std::env::var("WAYLAND_DISPLAY").ok(),
        "display_x11": std::env::var("DISPLAY").ok(),
    });

    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    0
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--self-test") {
        std::process::exit(run_self_test());
    }
    let demo_mode = args.iter().any(|a| a == "--demo");

    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(move |app| {
        ui::build_app(app, demo_mode);
    });
    // Pass only argv[0] so GTK doesn't reject our custom --demo flag.
    app.run_with_args(&args[..1]);
}
