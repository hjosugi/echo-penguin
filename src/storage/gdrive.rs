use anyhow::{bail, Context, Result};
use std::path::Path;
use tokio::process::Command;

pub fn is_rclone_available() -> bool {
    std::process::Command::new("rclone")
        .arg("version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn parse_rclone_error(remote: &str, stderr: &str) -> String {
    let lower = stderr.to_lowercase();
    if lower.contains("invalid_grant") || lower.contains("expired") || lower.contains("token") {
        return format!(
            "Google Drive (rclone) の認証トークンが失効しています。端末で以下を実行して再認証してください:\n  rclone config reconnect {remote}:"
        );
    }
    if lower.contains("didn't find section in config") {
        return format!(
            "rclone のリモート '{remote}' が見つかりません。`rclone config` で Google Drive を設定するか、設定画面でリモート名を確認してください。"
        );
    }
    let snippet: String = stderr.trim().chars().take(280).collect();
    format!("rclone 同期エラー: {snippet}")
}

/// Copies a local session directory to `<remote>:<remote_dir>/<folder_name>`.
pub async fn sync_to_gdrive_rclone(
    local_session_dir: &Path,
    remote: &str,
    remote_dir: &str,
    upload_audio: bool,
) -> Result<String> {
    let clean_remote = remote.trim().trim_end_matches(':');
    if clean_remote.is_empty() {
        bail!("rclone リモート名が未設定です");
    }
    let folder_name = local_session_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("session");

    let clean_dir = remote_dir.trim().trim_matches('/');
    let dest = if clean_dir.is_empty() {
        format!("{clean_remote}:{folder_name}")
    } else {
        format!("{clean_remote}:{clean_dir}/{folder_name}")
    };

    let mut cmd = Command::new("rclone");
    cmd.arg("copy").arg(local_session_dir).arg(&dest);
    if !upload_audio {
        cmd.args(["--exclude", "audio.wav"]);
    }

    let output = cmd
        .output()
        .await
        .context("rclone コマンドの実行に失敗しました（rclone がインストールされているか確認してください）")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("{}", parse_rclone_error(clean_remote, &stderr));
    }

    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnoses_expired_google_token() {
        let msg = parse_rclone_error(
            "gdrive",
            "couldn't fetch token: oauth2: \"invalid_grant\" \"Token has been expired or revoked.\"",
        );
        assert!(msg.contains("rclone config reconnect gdrive:"));
    }

    #[test]
    fn diagnoses_missing_remote() {
        let msg = parse_rclone_error("mygdrive", "didn't find section in config file");
        assert!(msg.contains("mygdrive"));
    }
}
