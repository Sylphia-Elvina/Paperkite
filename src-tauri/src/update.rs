use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};

pub const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/Sylphia-Elvina/Paperkite/releases/latest";
pub const GITHUB_RELEASES_PAGE: &str =
    "https://github.com/Sylphia-Elvina/Paperkite/releases";

const ALLOWED_UPDATE_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDownloadProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<u8>,
    pub stage: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub has_update: bool,
    pub status: String,
    pub release_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub published_at: Option<String>,
    pub release_notes: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedSemver {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Option<String>,
}

fn normalize_version_tag(raw: &str) -> String {
    raw.trim()
        .trim_start_matches(['v', 'V'])
        .trim()
        .to_string()
}

fn parse_semver(raw: &str) -> Option<ParsedSemver> {
    let clean = normalize_version_tag(raw);
    let (core, pre) = match clean.split_once('-') {
        Some((c, p)) => (c, Some(p.to_string())),
        None => (clean.as_str(), None),
    };
    let core = core.split('+').next().unwrap_or(core);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some(ParsedSemver {
        major,
        minor,
        patch,
        pre,
    })
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let Some(l) = parse_semver(latest) else {
        return false;
    };
    let Some(c) = parse_semver(current) else {
        return false;
    };

    let l_core = (l.major, l.minor, l.patch);
    let c_core = (c.major, c.minor, c.patch);
    if l_core != c_core {
        return l_core > c_core;
    }

    // Same core numbers: stable release (None) is newer than a pre-release (Some)
    match (l.pre, c.pre) {
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (Some(lp), Some(cp)) => lp > cp,
        (None, None) => false,
    }
}

fn select_platform_asset<'a>(assets: &'a [GitHubAsset], platform: &str) -> Option<&'a GitHubAsset> {
    match platform {
        "windows" => assets
            .iter()
            .find(|a| {
                let lower = a.name.to_lowercase();
                lower.ends_with(".exe") && lower.contains("setup")
            })
            .or_else(|| assets.iter().find(|a| a.name.to_lowercase().ends_with(".exe")))
            .or_else(|| assets.iter().find(|a| a.name.to_lowercase().ends_with(".msi"))),
        "android" => assets
            .iter()
            .find(|a| {
                let lower = a.name.to_lowercase();
                lower.ends_with(".apk") && (lower.contains("arm64") || lower.contains("aarch64"))
            })
            .or_else(|| assets.iter().find(|a| a.name.to_lowercase().ends_with(".apk"))),
        "macos" => assets
            .iter()
            .find(|a| a.name.to_lowercase().ends_with(".dmg")),
        "linux" => assets
            .iter()
            .find(|a| a.name.to_lowercase().ends_with(".appimage"))
            .or_else(|| assets.iter().find(|a| a.name.to_lowercase().ends_with(".deb"))),
        _ => None,
    }
}

pub fn check_for_updates() -> PaperkiteResult<UpdateCheckResult> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let client = Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(format!("Paperkite/{current}"))
        .build()
        .map_err(|e| PaperkiteError::Network(format!("无法初始化网络客户端：{e}")))?;

    let resp = client
        .get(GITHUB_RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| PaperkiteError::Network(format!("连接 GitHub 更新服务失败：{e}")))?;

    if resp.status() == StatusCode::NOT_FOUND {
        return Ok(UpdateCheckResult {
            current_version: current,
            latest_version: None,
            has_update: false,
            status: "no_release".to_string(),
            release_url: GITHUB_RELEASES_PAGE.to_string(),
            download_url: None,
            asset_name: None,
            published_at: None,
            release_notes: None,
        });
    }

    if resp.status() == StatusCode::FORBIDDEN || resp.status() == StatusCode::TOO_MANY_REQUESTS {
        return Err(PaperkiteError::Network(
            "GitHub 接口请求次数暂时受限，请稍后再试或直接前往发布页查看".into(),
        ));
    }

    if !resp.status().is_success() {
        return Err(PaperkiteError::Network(format!(
            "更新服务返回异常状态码：HTTP {}",
            resp.status().as_u16()
        )));
    }

    let body = resp
        .text()
        .map_err(|e| PaperkiteError::Network(format!("读取版本信息响应失败：{e}")))?;
    let release: GitHubRelease = serde_json::from_str(&body)
        .map_err(|e| PaperkiteError::Network(format!("解析版本信息失败：{e}")))?;

    let latest = normalize_version_tag(&release.tag_name);
    let has_update = is_newer_version(&latest, &current);
    let matched_asset = select_platform_asset(&release.assets, std::env::consts::OS);
    let trimmed_notes = release
        .body
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    Ok(UpdateCheckResult {
        current_version: current,
        latest_version: Some(latest),
        has_update,
        status: if has_update {
            "update_available".to_string()
        } else {
            "up_to_date".to_string()
        },
        release_url: release.html_url,
        download_url: matched_asset.map(|a| a.browser_download_url.clone()),
        asset_name: matched_asset.map(|a| a.name.clone()),
        published_at: release.published_at,
        release_notes: trimmed_notes,
    })
}

pub fn validate_update_download_url(raw_url: &str) -> PaperkiteResult<Url> {
    let trimmed = raw_url.trim();
    let parsed = Url::parse(trimmed)
        .map_err(|_| PaperkiteError::InvalidInput("更新下载地址格式无效".into()))?;
    if parsed.scheme() != "https" {
        return Err(PaperkiteError::InvalidInput(
            "更新下载地址必须使用 HTTPS 协议".into(),
        ));
    }
    let host = parsed
        .host_str()
        .map(|h| h.to_ascii_lowercase())
        .unwrap_or_default();
    if !ALLOWED_UPDATE_HOSTS.contains(&host.as_str()) {
        return Err(PaperkiteError::InvalidInput(format!(
            "仅允许从 GitHub 官方发布源下载更新，已拒绝域名：{host}"
        )));
    }
    Ok(parsed)
}

pub fn sanitize_installer_filename(asset_name: Option<&str>, url: &Url) -> String {
    let raw = asset_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            url.path_segments()
                .and_then(|segs| segs.filter(|s| !s.is_empty()).next_back())
        })
        .unwrap_or("Paperkite-setup.exe");

    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("Paperkite-setup.exe");

    let cleaned: String = base
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .collect();

    if cleaned.is_empty()
        || cleaned == "."
        || cleaned == ".."
        || !cleaned.to_ascii_lowercase().ends_with(".exe")
    {
        "Paperkite-setup.exe".to_string()
    } else {
        cleaned
    }
}

#[cfg(target_os = "windows")]
pub fn download_and_launch_windows_update(
    app: &tauri::AppHandle,
    download_url: &str,
    asset_name: Option<&str>,
) -> PaperkiteResult<()> {
    use std::fs::{self, File};
    use std::io::{Read, Write};
    use std::process::Command;
    use tauri::Emitter;

    let validated_url = validate_update_download_url(download_url)?;
    let filename = sanitize_installer_filename(asset_name, &validated_url);

    let update_dir = std::env::temp_dir().join("PaperkiteUpdate");
    fs::create_dir_all(&update_dir)?;
    let part_path = update_dir.join(format!("{filename}.part"));
    let final_path = update_dir.join(&filename);

    let current = env!("CARGO_PKG_VERSION");
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .user_agent(format!("Paperkite/{current}"))
        .build()
        .map_err(|e| PaperkiteError::Network(format!("无法初始化更新下载客户端：{e}")))?;

    let mut resp = client
        .get(validated_url.clone())
        .send()
        .map_err(|e| PaperkiteError::Network(format!("下载安装包失败：{e}")))?;

    if !resp.status().is_success() {
        return Err(PaperkiteError::Network(format!(
            "下载安装包返回异常状态码：HTTP {}",
            resp.status().as_u16()
        )));
    }

    let total_bytes = resp.content_length();
    let _ = app.emit(
        "update-download-progress",
        UpdateDownloadProgress {
            downloaded_bytes: 0,
            total_bytes,
            percent: Some(0),
            stage: "downloading".to_string(),
        },
    );

    let download_res = (|| -> PaperkiteResult<()> {
        let mut file = File::create(&part_path)?;
        let mut buf = [0u8; 32 * 1024];
        let mut downloaded: u64 = 0;
        let mut last_emitted: u64 = 0;

        loop {
            let n = resp
                .read(&mut buf)
                .map_err(|e| PaperkiteError::Network(format!("读取安装包数据流中断：{e}")))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            downloaded += n as u64;

            if downloaded.saturating_sub(last_emitted) >= 128 * 1024 {
                last_emitted = downloaded;
                let percent = total_bytes.and_then(|total| {
                    if total > 0 {
                        Some(((downloaded.saturating_mul(100)) / total).min(100) as u8)
                    } else {
                        None
                    }
                });
                let _ = app.emit(
                    "update-download-progress",
                    UpdateDownloadProgress {
                        downloaded_bytes: downloaded,
                        total_bytes,
                        percent,
                        stage: "downloading".to_string(),
                    },
                );
            }
        }

        file.sync_all()?;
        drop(file);

        if final_path.exists() {
            let _ = fs::remove_file(&final_path);
        }
        fs::rename(&part_path, &final_path)?;

        let _ = app.emit(
            "update-download-progress",
            UpdateDownloadProgress {
                downloaded_bytes: downloaded,
                total_bytes: total_bytes.or(Some(downloaded)),
                percent: Some(100),
                stage: "launching".to_string(),
            },
        );
        Ok(())
    })();

    if download_res.is_err() {
        let _ = fs::remove_file(&part_path);
    }
    download_res?;

    Command::new(&final_path)
        .args(["/P", "/UPDATE", "/R"])
        .spawn()
        .map_err(|e| PaperkiteError::Io(e))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_tags_and_prereleases() {
        assert!(is_newer_version("v1.0.1", "1.0.0"));
        assert!(is_newer_version("1.1.0", "1.0.9"));
        assert!(is_newer_version("2.0.0", "1.9.9"));
        assert!(is_newer_version("1.0.0", "1.0.0-rc.1"));

        assert!(!is_newer_version("v1.0.0", "1.0.0"));
        assert!(!is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("1.0.0-rc.1", "1.0.0"));
        assert!(!is_newer_version("invalid", "1.0.0"));
    }

    #[test]
    fn platform_asset_selection_prefers_expected_installers() {
        let assets = vec![
            GitHubAsset {
                name: "Paperkite_1.1.0_x64_zh-CN.msi".into(),
                browser_download_url: "https://example.com/app.msi".into(),
            },
            GitHubAsset {
                name: "Paperkite_1.1.0_x64-setup.exe".into(),
                browser_download_url: "https://example.com/setup.exe".into(),
            },
            GitHubAsset {
                name: "Paperkite-universal-release.apk".into(),
                browser_download_url: "https://example.com/universal.apk".into(),
            },
            GitHubAsset {
                name: "Paperkite-aarch64-release.apk".into(),
                browser_download_url: "https://example.com/arm64.apk".into(),
            },
        ];

        let win = select_platform_asset(&assets, "windows").unwrap();
        assert_eq!(win.name, "Paperkite_1.1.0_x64-setup.exe");

        let android = select_platform_asset(&assets, "android").unwrap();
        assert_eq!(android.name, "Paperkite-aarch64-release.apk");
    }

    #[test]
    fn update_download_url_validation_allows_only_official_github_https() {
        assert!(validate_update_download_url(
            "https://github.com/Sylphia-Elvina/Paperkite/releases/download/v1.0.2/Paperkite_1.0.2_x64-setup.exe"
        )
        .is_ok());
        assert!(validate_update_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/foo.exe"
        )
        .is_ok());
        assert!(validate_update_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/bar.exe"
        )
        .is_ok());

        assert!(validate_update_download_url("http://github.com/foo.exe").is_err());
        assert!(validate_update_download_url("https://evil.example.com/setup.exe").is_err());
        assert!(validate_update_download_url("not-a-url").is_err());
    }

    #[test]
    fn installer_filename_sanitization_blocks_path_traversal() {
        let url = validate_update_download_url(
            "https://github.com/Sylphia-Elvina/Paperkite/releases/download/v1.0.2/Paperkite_1.0.2_x64-setup.exe",
        )
        .unwrap();
        assert_eq!(
            sanitize_installer_filename(Some("Paperkite_1.0.2_x64-setup.exe"), &url),
            "Paperkite_1.0.2_x64-setup.exe"
        );
        assert_eq!(
            sanitize_installer_filename(Some("../../evil.exe"), &url),
            "evil.exe"
        );
        assert_eq!(
            sanitize_installer_filename(Some("bad.bat"), &url),
            "Paperkite-setup.exe"
        );
        assert_eq!(
            sanitize_installer_filename(None, &url),
            "Paperkite_1.0.2_x64-setup.exe"
        );
    }
}
