use crate::logging::log_event;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

pub const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/indoctrinatedrecluse/Angeronia/releases/latest";

#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_notes_markdown: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: u64,
    pub html_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateProgress {
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f64,
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    body: Option<String>,
    html_url: Option<String>,
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

fn update_temp_dir() -> PathBuf {
    std::env::temp_dir().join("AngeroniaUpdate")
}

/// Cleans up temporary update installers left behind after an auto-update restart.
pub fn cleanup_update_artifacts() {
    let dir = update_temp_dir();
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
        log_event("INFO", "updater", "Cleaned up temporary update artifacts.");
    }
}

/// Compares two semantic version strings (ignoring leading `v`).
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let parse = |s: &str| -> (u64, u64, u64) {
        let trimmed = s
            .trim()
            .trim_start_matches('v')
            .split('-')
            .next()
            .unwrap_or("0.0.0");
        let mut parts = trimmed.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
        (
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
        )
    };
    parse(latest) > parse(current)
}

/// Checks GitHub Releases for a newer version of Angeronia.
pub async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

    let resp = client
        .get(GITHUB_LATEST_RELEASE_URL)
        .header("User-Agent", format!("Angeronia-IDE/{current}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Failed to check for updates: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub Releases returned status {}", resp.status()));
    }

    let rel: GitHubRelease = resp
        .json()
        .await
        .map_err(|e| format!("Invalid release JSON: {e}"))?;

    let latest = rel.tag_name.trim_start_matches('v').to_string();
    let update_available = is_newer_version(&current, &latest);

    let preferred_asset = match std::env::consts::OS {
        "macos" => rel
            .assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".dmg"))
            .or_else(|| {
                rel.assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".app.tar.gz"))
            }),
        "linux" => rel
            .assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".appimage"))
            .or_else(|| {
                rel.assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".deb"))
            }),
        _ => rel
            .assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".exe") && n.contains("setup")
            })
            .or_else(|| {
                rel.assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
            }),
    };

    Ok(UpdateCheckResult {
        current_version: current,
        latest_version: latest,
        update_available,
        release_notes_markdown: rel
            .body
            .unwrap_or_else(|| "No release notes provided.".to_string()),
        download_url: preferred_asset.map(|a| a.browser_download_url.clone()),
        asset_name: preferred_asset.map(|a| a.name.clone()),
        asset_size: preferred_asset.map(|a| a.size).unwrap_or(0),
        html_url: rel.html_url,
    })
}

/// Downloads the release installer with live progress events and launches it for in-place upgrade.
pub async fn download_and_install_update<F>(
    download_url: &str,
    asset_name: &str,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(UpdateProgress),
{
    let dir = update_temp_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Failed to create update dir: {e}"))?;
    let safe_name = std::path::Path::new(asset_name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("AngeroniaSetup.exe");
    let dest_path = dir.join(safe_name);

    on_progress(UpdateProgress {
        stage: "connecting".to_string(),
        downloaded_bytes: 0,
        total_bytes: 0,
        percent: 0.0,
        message: format!("Connecting to {safe_name}..."),
    });

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let mut resp = client
        .get(download_url)
        .header(
            "User-Agent",
            format!("Angeronia-IDE/{}", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Download failed with HTTP {}", resp.status()));
    }

    let total_bytes = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(&dest_path)
        .await
        .map_err(|e| format!("Failed to create installer file: {e}"))?;

    let mut downloaded: u64 = 0;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Stream read error: {e}"))?
    {
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("File write error: {e}"))?;
        downloaded += chunk.len() as u64;
        let percent = if total_bytes > 0 {
            (downloaded as f64 / total_bytes as f64) * 100.0
        } else {
            0.0
        };
        on_progress(UpdateProgress {
            stage: "downloading".to_string(),
            downloaded_bytes: downloaded,
            total_bytes,
            percent,
            message: format!("Downloading {safe_name}... ({percent:.1}%)"),
        });
    }
    file.flush()
        .await
        .map_err(|e| format!("Flush error: {e}"))?;
    drop(file);

    on_progress(UpdateProgress {
        stage: "launching".to_string(),
        downloaded_bytes: downloaded,
        total_bytes: total_bytes.max(downloaded),
        percent: 100.0,
        message: "Launching installer for seamless update...".to_string(),
    });

    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new(&dest_path);
        cmd.arg("--update");
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn()
            .map_err(|e| format!("Failed to launch downloaded installer: {e}"))?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dest_path)
            .spawn()
            .map_err(|e| format!("Failed to open macOS update package: {e}"))?;
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let lower = safe_name.to_ascii_lowercase();
        if lower.ends_with(".appimage") {
            let _ = std::process::Command::new("chmod")
                .args(["+x", &dest_path.to_string_lossy()])
                .status();
            std::process::Command::new(&dest_path)
                .spawn()
                .map_err(|e| format!("Failed to launch AppImage update: {e}"))?;
        } else {
            std::process::Command::new("xdg-open")
                .arg(&dest_path)
                .spawn()
                .map_err(|e| format!("Failed to open Linux update package: {e}"))?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions() {
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(!is_newer_version("0.1.0", "0.1.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
    }
}
