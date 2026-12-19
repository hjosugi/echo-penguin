pub mod capture;
pub mod vad;

use std::process::Command;

#[derive(Debug, Clone)]
pub struct AudioDevices {
    pub mics: Vec<String>,
    pub monitors: Vec<String>,
}

/// Discovers PulseAudio / PipeWire input sources via `pactl list short sources`.
pub fn discover_devices() -> AudioDevices {
    let mut mics = vec!["@DEFAULT_SOURCE@".to_string()];
    let mut monitors = vec!["@DEFAULT_MONITOR@".to_string()];

    if let Ok(output) = Command::new("pactl").args(["list", "short", "sources"]).output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                let mut parts = line.split_whitespace();
                let _idx = parts.next();
                if let Some(name) = parts.next() {
                    if name.ends_with(".monitor") {
                        monitors.push(name.to_string());
                    } else {
                        mics.push(name.to_string());
                    }
                }
            }
        }
    }

    AudioDevices { mics, monitors }
}
