use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use reqwest::blocking::Client;
use reqwest::redirect::Policy;
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};

pub const GITHUB_REPO_OWNER: &str = "Sylphia-Elvina";
pub const GITHUB_REPO_NAME: &str = "Paperkite";
pub const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/Sylphia-Elvina/Paperkite/releases/latest";
pub const GITHUB_RELEASES_PAGE: &str =
    "https://github.com/Sylphia-Elvina/Paperkite/releases";

const GITHUB_REPO_RELEASES_PREFIX: &str = "/Sylphia-Elvina/Paperkite/releases/";
const GITHUB_REPO_DOWNLOAD_PREFIX: &str = "/Sylphia-Elvina/Paperkite/releases/download/";
const SHA256SUMS_FILENAME: &str = "SHA256SUMS.txt";

const ALLOWED_REDIRECT_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

const MAX_UPDATE_REDIRECTS: usize = 5;
pub const MAX_API_BODY_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_CHECKSUM_BODY_BYTES: u64 = 64 * 1024;
pub const MAX_UPDATE_INSTALLER_BYTES: u64 = 256 * 1024 * 1024;
const STALE_UPDATE_DIR_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

static UPDATE_INSTALL_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

struct UpdateInstallGuard;

impl UpdateInstallGuard {
    fn try_acquire() -> PaperkiteResult<Self> {
        if UPDATE_INSTALL_IN_PROGRESS
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(PaperkiteError::InvalidInput(
                "更新正在下载中，请等待当前任务完成".into(),
            ));
        }
        Ok(Self)
    }
}

impl Drop for UpdateInstallGuard {
    fn drop(&mut self) {
        UPDATE_INSTALL_IN_PROGRESS.store(false, Ordering::Release);
    }
}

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
    let without_build = clean.split('+').next().unwrap_or(clean.as_str());
    let (core, pre) = match without_build.split_once('-') {
        Some((c, p)) => {
            if p.is_empty() {
                return None;
            }
            (c, Some(p.to_string()))
        }
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    if let Some(ref pre_str) = pre {
        if pre_str.split('.').any(|id| id.is_empty()) {
            return None;
        }
    }
    Some(ParsedSemver {
        major,
        minor,
        patch,
        pre,
    })
}

fn cmp_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut a_parts = a.split('.');
    let mut b_parts = b.split('.');
    loop {
        match (a_parts.next(), b_parts.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ai), Some(bi)) => {
                if ai == bi {
                    continue;
                }
                let a_num = if !ai.is_empty() && ai.bytes().all(|b| b.is_ascii_digit()) {
                    ai.parse::<u128>().ok()
                } else {
                    None
                };
                let b_num = if !bi.is_empty() && bi.bytes().all(|b| b.is_ascii_digit()) {
                    bi.parse::<u128>().ok()
                } else {
                    None
                };
                let ord = match (a_num, b_num) {
                    (Some(an), Some(bn)) => an.cmp(&bn),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => ai.cmp(bi),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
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
        (Some(lp), Some(cp)) => cmp_prerelease(&lp, &cp) == std::cmp::Ordering::Greater,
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

pub fn validate_redirect_target(url: &Url) -> Result<(), &'static str> {
    if url.scheme() != "https" {
        return Err("更新请求拒绝非 HTTPS 重定向");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("更新请求拒绝包含认证信息的重定向目标");
    }
    let host = url
        .host_str()
        .map(|h| h.to_ascii_lowercase())
        .unwrap_or_default();
    if !ALLOWED_REDIRECT_HOSTS.contains(&host.as_str()) {
        return Err("更新请求拒绝重定向至非 GitHub 官方域名");
    }
    if host == "github.com" && !url.path().starts_with(GITHUB_REPO_RELEASES_PREFIX) {
        return Err("更新请求拒绝重定向至非本仓库发布路径");
    }
    Ok(())
}

fn build_update_http_client(connect_timeout: Duration, timeout: Duration) -> PaperkiteResult<Client> {
    let current = env!("CARGO_PKG_VERSION");
    let policy = Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_UPDATE_REDIRECTS {
            return attempt.error("更新请求重定向次数超过安全限制");
        }
        match validate_redirect_target(attempt.url()) {
            Ok(()) => attempt.follow(),
            Err(reason) => attempt.error(reason),
        }
    });
    Client::builder()
        .connect_timeout(connect_timeout)
        .timeout(timeout)
        .redirect(policy)
        .user_agent(format!("Paperkite/{current}"))
        .build()
        .map_err(|e| PaperkiteError::Network(format!("无法初始化更新网络客户端：{e}")))
}

fn read_response_text_bounded(
    resp: reqwest::blocking::Response,
    max_bytes: u64,
    label: &str,
) -> PaperkiteResult<String> {
    if let Some(len) = resp.content_length() {
        if len > max_bytes {
            return Err(PaperkiteError::Network(format!(
                "{label} 体积超出安全上限（{len} 字节）"
            )));
        }
    }
    let mut limited = resp.take(max_bytes.saturating_add(1));
    let mut bytes = Vec::new();
    limited
        .read_to_end(&mut bytes)
        .map_err(|e| PaperkiteError::Network(format!("读取{label}失败：{e}")))?;
    if bytes.len() as u64 > max_bytes {
        return Err(PaperkiteError::Network(format!("{label} 体积超出安全上限")));
    }
    String::from_utf8(bytes)
        .map_err(|e| PaperkiteError::Network(format!("{label} 编码无效：{e}")))
}

pub fn validate_release_page_url(raw_url: &str) -> String {
    let trimmed = raw_url.trim();
    if let Ok(parsed) = Url::parse(trimmed) {
        let host = parsed
            .host_str()
            .map(|h| h.to_ascii_lowercase())
            .unwrap_or_default();
        if parsed.scheme() == "https"
            && parsed.username().is_empty()
            && parsed.password().is_none()
            && host == "github.com"
            && (parsed.path() == "/Sylphia-Elvina/Paperkite/releases"
                || parsed.path().starts_with(GITHUB_REPO_RELEASES_PREFIX))
        {
            return parsed.into();
        }
    }
    GITHUB_RELEASES_PAGE.to_string()
}

pub fn check_for_updates() -> PaperkiteResult<UpdateCheckResult> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let client = build_update_http_client(Duration::from_secs(10), Duration::from_secs(12))?;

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

    let body = read_response_text_bounded(resp, MAX_API_BODY_BYTES, "版本信息响应")?;
    let release: GitHubRelease = serde_json::from_str(&body)
        .map_err(|e| PaperkiteError::Network(format!("解析版本信息失败：{e}")))?;

    let latest = normalize_version_tag(&release.tag_name);
    let has_update = is_newer_version(&latest, &current);
    let matched_asset = select_platform_asset(&release.assets, std::env::consts::OS)
        .filter(|a| validate_update_download_url(&a.browser_download_url).is_ok());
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
        release_url: validate_release_page_url(&release.html_url),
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
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(PaperkiteError::InvalidInput(
            "更新下载地址不允许包含内嵌认证信息".into(),
        ));
    }
    let host = parsed
        .host_str()
        .map(|h| h.to_ascii_lowercase())
        .unwrap_or_default();
    if host != "github.com" {
        return Err(PaperkiteError::InvalidInput(format!(
            "仅允许从 Paperkite 官方 GitHub 发布源下载更新，已拒绝域名：{host}"
        )));
    }
    let path = parsed.path();
    let Some(rest) = path.strip_prefix(GITHUB_REPO_DOWNLOAD_PREFIX) else {
        return Err(PaperkiteError::InvalidInput(
            "更新下载地址必须指向本仓库官方发布路径".into(),
        ));
    };
    let segments: Vec<&str> = rest.split('/').collect();
    if segments.len() != 2
        || segments[0].is_empty()
        || segments[1].is_empty()
        || segments[0] == "."
        || segments[0] == ".."
        || segments[1] == "."
        || segments[1] == ".."
    {
        return Err(PaperkiteError::InvalidInput(
            "更新下载地址缺少有效的版本标签或安装包文件名".into(),
        ));
    }
    Ok(parsed)
}

pub fn derive_sha256sums_url(download_url: &Url) -> PaperkiteResult<(Url, String)> {
    let validated = validate_update_download_url(download_url.as_str())?;
    let rest = validated
        .path()
        .strip_prefix(GITHUB_REPO_DOWNLOAD_PREFIX)
        .ok_or_else(|| PaperkiteError::InvalidInput("更新下载地址缺少官方发布前缀".into()))?;
    let mut parts = rest.split('/');
    let tag = parts
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| PaperkiteError::InvalidInput("更新下载地址缺少版本标签".into()))?;
    let filename = parts
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| PaperkiteError::InvalidInput("更新下载地址缺少安装包文件名".into()))?;

    let checksum_url_str = format!(
        "https://github.com/{GITHUB_REPO_OWNER}/{GITHUB_REPO_NAME}/releases/download/{tag}/{SHA256SUMS_FILENAME}"
    );
    let checksum_url = validate_update_download_url(&checksum_url_str)?;
    Ok((checksum_url, filename.to_string()))
}

pub fn parse_sha256sums(content: &str, expected_filename: &str) -> PaperkiteResult<String> {
    let target = expected_filename.trim();
    if target.is_empty() {
        return Err(PaperkiteError::InvalidInput("缺少待校验的安装包文件名".into()));
    }

    let mut matched_hash: Option<String> = None;
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut iter = line.splitn(2, |c: char| c.is_ascii_whitespace());
        let Some(hash_token) = iter.next() else {
            continue;
        };
        let Some(rest) = iter.next() else {
            continue;
        };
        let hash = hash_token.trim();
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let file_token = rest
            .trim()
            .trim_start_matches('*')
            .trim_start_matches("./");
        if file_token == target {
            let normalized = hash.to_ascii_lowercase();
            if let Some(prev) = &matched_hash {
                if prev != &normalized {
                    return Err(PaperkiteError::InvalidInput(
                        "校验清单中存在冲突的 SHA-256 记录，已中止自动安装，请前往 GitHub 发布页手动下载"
                            .into(),
                    ));
                }
            } else {
                matched_hash = Some(normalized);
            }
        }
    }

    matched_hash.ok_or_else(|| {
        PaperkiteError::InvalidInput(format!(
            "校验清单（{SHA256SUMS_FILENAME}）中未找到 {target} 的 SHA-256 摘要，已中止自动安装，请前往 GitHub 发布页手动下载"
        ))
    })
}

pub fn verify_sha256_hex_eq(actual: &str, expected: &str) -> bool {
    let a = actual.as_bytes();
    let b = expected.as_bytes();
    if a.len() != 64 || b.len() != 64 {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x.to_ascii_lowercase() ^ y.to_ascii_lowercase();
    }
    diff == 0
}

pub fn cleanup_stale_update_dirs(updates_root: &Path, now: SystemTime, max_age: Duration) {
    let Ok(entries) = fs::read_dir(updates_root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with("upd_") || !path.is_dir() {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let expired = now
            .duration_since(modified)
            .map(|age| age >= max_age)
            .unwrap_or(false);
        if expired {
            let _ = fs::remove_dir_all(&path);
        }
    }
}

pub fn sanitize_installer_filename(asset_name: Option<&str>, url: &Url) -> String {
    let raw = asset_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            url.path_segments()
                .and_then(|mut segs| segs.rfind(|s| !s.is_empty()))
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
    use sha2::{Digest, Sha256};
    use std::fs::File;
    use std::io::Write;
    use std::process::Command;
    use tauri::{Emitter, Manager};

    let _guard = UpdateInstallGuard::try_acquire()?;
    let validated_url = validate_update_download_url(download_url)?;
    let (checksum_url, expected_asset_filename) = derive_sha256sums_url(&validated_url)?;
    if !expected_asset_filename.to_ascii_lowercase().ends_with(".exe") {
        return Err(PaperkiteError::InvalidInput(
            "仅支持自动安装 Windows .exe 安装包，请前往 GitHub 发布页手动下载".into(),
        ));
    }
    let _ = asset_name;
    let filename = sanitize_installer_filename(Some(&expected_asset_filename), &validated_url);

    // Step 1: Download & parse mandatory SHA256SUMS.txt from the exact same release tag
    let checksum_client =
        build_update_http_client(Duration::from_secs(15), Duration::from_secs(30))?;
    let checksum_resp = checksum_client
        .get(checksum_url)
        .send()
        .map_err(|e| {
            PaperkiteError::Network(format!(
                "无法获取版本校验清单（{SHA256SUMS_FILENAME}）：{e}。已中止自动安装，请前往 GitHub 发布页手动下载"
            ))
        })?;
    if checksum_resp.status() == StatusCode::NOT_FOUND {
        return Err(PaperkiteError::InvalidInput(format!(
            "当前版本缺少校验清单（{SHA256SUMS_FILENAME}），为保障安全已中止自动安装，请前往 GitHub 发布页手动下载"
        )));
    }
    if !checksum_resp.status().is_success() {
        return Err(PaperkiteError::Network(format!(
            "下载校验清单返回异常状态码：HTTP {}，已中止自动安装，请前往 GitHub 发布页手动下载",
            checksum_resp.status().as_u16()
        )));
    }
    let checksum_body =
        read_response_text_bounded(checksum_resp, MAX_CHECKSUM_BODY_BYTES, "版本校验清单")?;
    let expected_sha256 = parse_sha256sums(&checksum_body, &expected_asset_filename)?;

    // Step 2: Prepare private per-download directory under <appDataDir>/updates/
    let updates_root = app
        .path()
        .app_data_dir()
        .map_err(|e| PaperkiteError::Io(std::io::Error::other(format!("无法定位应用数据目录：{e}"))))?
        .join("updates");
    fs::create_dir_all(&updates_root)?;
    cleanup_stale_update_dirs(&updates_root, SystemTime::now(), STALE_UPDATE_DIR_MAX_AGE);

    let session_dir = updates_root.join(format!("upd_{}", ulid::Ulid::new()));
    fs::create_dir_all(&session_dir)?;
    let part_path = session_dir.join(format!("{filename}.part"));
    let final_path = session_dir.join(&filename);

    let download_and_verify = (|| -> PaperkiteResult<()> {
        let client = build_update_http_client(Duration::from_secs(15), Duration::from_secs(300))?;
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
        if let Some(len) = total_bytes {
            if len > MAX_UPDATE_INSTALLER_BYTES {
                return Err(PaperkiteError::Network(
                    "安装包体积超过安全上限，已中止下载".into(),
                ));
            }
        }

        let _ = app.emit(
            "update-download-progress",
            UpdateDownloadProgress {
                downloaded_bytes: 0,
                total_bytes,
                percent: Some(0),
                stage: "downloading".to_string(),
            },
        );

        let mut file = File::create(&part_path)?;
        let mut hasher = Sha256::new();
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
            downloaded = downloaded.saturating_add(n as u64);
            if downloaded > MAX_UPDATE_INSTALLER_BYTES {
                return Err(PaperkiteError::Network(
                    "安装包体积超过安全上限，已中止下载".into(),
                ));
            }
            file.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);

            if downloaded.saturating_sub(last_emitted) >= 128 * 1024 {
                last_emitted = downloaded;
                let percent = total_bytes.and_then(|total| {
                    downloaded
                        .saturating_mul(100)
                        .checked_div(total)
                        .map(|p| p.min(100) as u8)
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

        let actual_sha256 = hex::encode(hasher.finalize());
        if !verify_sha256_hex_eq(&actual_sha256, &expected_sha256) {
            return Err(PaperkiteError::InvalidInput(
                "安装包完整性校验失败（SHA-256 不匹配），已中止安装，请前往 GitHub 发布页手动下载"
                    .into(),
            ));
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

    if download_and_verify.is_err() {
        let _ = fs::remove_dir_all(&session_dir);
    }
    download_and_verify?;

    if let Err(err) = Command::new(&final_path)
        .args(["/P", "/UPDATE", "/R"])
        .spawn()
    {
        let _ = fs::remove_dir_all(&session_dir);
        return Err(PaperkiteError::Io(err));
    }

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

        // SemVer 2.0.0 §11.4 numeric vs non-numeric and identifier length rules
        assert!(is_newer_version("1.0.0-alpha.10", "1.0.0-alpha.2"));
        assert!(!is_newer_version("1.0.0-alpha.2", "1.0.0-alpha.10"));
        assert!(is_newer_version("1.0.0-alpha", "1.0.0-1"));
        assert!(!is_newer_version("1.0.0-1", "1.0.0-alpha"));
        assert!(is_newer_version("1.0.0-alpha.beta", "1.0.0-alpha.1"));
        assert!(is_newer_version("1.0.0-alpha.1", "1.0.0-alpha"));
        assert!(!is_newer_version("1.0.0-alpha", "1.0.0-alpha.1"));
        assert!(is_newer_version("1.0.0-rc.10", "1.0.0-rc.2"));

        // Build metadata ignored on both prerelease and stable versions
        assert!(!is_newer_version("1.0.0-alpha.1+build.42", "1.0.0-alpha.1+build.1"));
        assert!(!is_newer_version("1.0.0-alpha.1+build.1", "1.0.0-alpha.1"));
        assert!(is_newer_version("1.0.0-alpha.10+build.1", "1.0.0-alpha.2+build.99"));
        assert!(!is_newer_version("1.0.0+build.2", "1.0.0+build.1"));
        assert!(is_newer_version("1.0.0+build.1", "1.0.0-alpha.1+build.99"));

        assert!(!is_newer_version("v1.0.0", "1.0.0"));
        assert!(!is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("1.0.0-rc.1", "1.0.0"));

        // Invalid strings
        assert!(!is_newer_version("invalid", "1.0.0"));
        assert!(!is_newer_version("", "1.0.0"));
        assert!(!is_newer_version("1.0.0-", "1.0.0-alpha"));
        assert!(!is_newer_version("1.0.0-alpha..1", "1.0.0-alpha"));
        assert!(!is_newer_version("1.0.0.1", "1.0.0"));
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
    fn update_download_url_validation_locks_official_repo_release_path() {
        assert!(validate_update_download_url(
            "https://github.com/Sylphia-Elvina/Paperkite/releases/download/v1.0.2/Paperkite_1.0.2_x64-setup.exe"
        )
        .is_ok());

        // Reject arbitrary repositories, bare CDN URLs, downgrade, userinfo, traversal
        assert!(validate_update_download_url(
            "https://github.com/other-owner/other-repo/releases/download/v1.0.2/setup.exe"
        )
        .is_err());
        assert!(validate_update_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/foo.exe"
        )
        .is_err());
        assert!(validate_update_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/bar.exe"
        )
        .is_err());
        assert!(validate_update_download_url(
            "http://github.com/Sylphia-Elvina/Paperkite/releases/download/v1.0.2/setup.exe"
        )
        .is_err());
        assert!(validate_update_download_url(
            "https://user:pass@github.com/Sylphia-Elvina/Paperkite/releases/download/v1.0.2/setup.exe"
        )
        .is_err());
        assert!(validate_update_download_url(
            "https://github.com/Sylphia-Elvina/Paperkite/releases/download/v1.0.2/sub/setup.exe"
        )
        .is_err());
        assert!(validate_update_download_url("https://evil.example.com/setup.exe").is_err());
        assert!(validate_update_download_url("not-a-url").is_err());
    }

    #[test]
    fn redirect_validation_allows_official_cdn_and_blocks_downgrade_or_foreign_hosts() {
        assert!(validate_redirect_target(
            &Url::parse("https://objects.githubusercontent.com/github-production-release-asset/x").unwrap()
        )
        .is_ok());
        assert!(validate_redirect_target(
            &Url::parse("https://release-assets.githubusercontent.com/github-production-release-asset/y").unwrap()
        )
        .is_ok());
        assert!(validate_redirect_target(
            &Url::parse("https://github.com/Sylphia-Elvina/Paperkite/releases/download/v1.3.5/app.exe").unwrap()
        )
        .is_ok());

        assert!(validate_redirect_target(
            &Url::parse("http://objects.githubusercontent.com/x").unwrap()
        )
        .is_err());
        assert!(validate_redirect_target(
            &Url::parse("https://evil.example.com/payload.exe").unwrap()
        )
        .is_err());
        assert!(validate_redirect_target(
            &Url::parse("https://github.com/other/repo/releases/download/v1/x.exe").unwrap()
        )
        .is_err());
        assert!(validate_redirect_target(
            &Url::parse("https://u:p@objects.githubusercontent.com/x").unwrap()
        )
        .is_err());
    }

    #[test]
    fn sha256sums_derivation_parsing_and_constant_time_compare() {
        let dl = validate_update_download_url(
            "https://github.com/Sylphia-Elvina/Paperkite/releases/download/v1.3.6/Paperkite_1.3.6_x64-setup.exe",
        )
        .unwrap();
        let (sum_url, fname) = derive_sha256sums_url(&dl).unwrap();
        assert_eq!(
            sum_url.as_str(),
            "https://github.com/Sylphia-Elvina/Paperkite/releases/download/v1.3.6/SHA256SUMS.txt"
        );
        assert_eq!(fname, "Paperkite_1.3.6_x64-setup.exe");

        let valid_hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let other_hash = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
        let manifest = format!(
            "# comment\n{other_hash}  Paperkite_1.3.6_aarch64-release.apk\n{valid_hash}  Paperkite_1.3.6_x64-setup.exe\n"
        );
        assert_eq!(
            parse_sha256sums(&manifest, "Paperkite_1.3.6_x64-setup.exe").unwrap(),
            valid_hash
        );
        assert!(parse_sha256sums(&manifest, "missing.exe").is_err());
        assert!(parse_sha256sums("not-a-hash  Paperkite_1.3.6_x64-setup.exe\n", "Paperkite_1.3.6_x64-setup.exe").is_err());

        let conflicting = format!(
            "{valid_hash}  Paperkite_1.3.6_x64-setup.exe\n{other_hash}  Paperkite_1.3.6_x64-setup.exe\n"
        );
        assert!(parse_sha256sums(&conflicting, "Paperkite_1.3.6_x64-setup.exe").is_err());

        assert!(verify_sha256_hex_eq(valid_hash, &valid_hash.to_uppercase()));
        assert!(!verify_sha256_hex_eq(valid_hash, other_hash));
        assert!(!verify_sha256_hex_eq("short", valid_hash));
    }

    #[test]
    fn release_page_url_validation_falls_back_on_untrusted_url() {
        assert_eq!(
            validate_release_page_url("https://github.com/Sylphia-Elvina/Paperkite/releases/tag/v1.3.5"),
            "https://github.com/Sylphia-Elvina/Paperkite/releases/tag/v1.3.5"
        );
        assert_eq!(
            validate_release_page_url("https://evil.example.com/phish"),
            GITHUB_RELEASES_PAGE
        );
    }

    #[test]
    fn update_install_guard_prevents_concurrent_downloads() {
        let g1 = UpdateInstallGuard::try_acquire().unwrap();
        assert!(UpdateInstallGuard::try_acquire().is_err());
        drop(g1);
        let g2 = UpdateInstallGuard::try_acquire();
        assert!(g2.is_ok());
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
