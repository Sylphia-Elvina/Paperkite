use std::collections::HashSet;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::header::{ETAG, IF_MATCH, IF_NONE_MATCH, RETRY_AFTER};
use reqwest::{redirect, Method, StatusCode, Url};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::sync::SyncManifest;
use crate::storage::read_json_bytes;
use crate::sync::config::normalize_endpoint;
use crate::sync::SyncProvider;

const MANIFEST_FILENAME: &str = "sync-manifest.json";
const MAX_RETRIES: u32 = 3;

/// WebDAV implementation of `SyncProvider` tuned for Jianguoyun / Nextcloud / NAS.
/// Uses single-request `sync-manifest.json` diffing, session-level MKCOL caching,
/// and exponential backoff on 429/503 responses to prevent rate limiting.
pub struct WebDavProvider {
    client: Client,
    endpoint: String,
    remote_base_path: String,
    username: String,
    password: String,
    known_dirs: Mutex<HashSet<String>>,
}

impl WebDavProvider {
    pub fn new(
        endpoint: String,
        remote_base_path: String,
        username: String,
        password: String,
    ) -> PaperkiteResult<Self> {
        let cleaned_endpoint = normalize_endpoint(&endpoint)?;
        if cleaned_endpoint.is_empty() {
            return Err(PaperkiteError::InvalidInput("WebDAV 地址不能为空".into()));
        }
        if username.trim().is_empty() {
            return Err(PaperkiteError::InvalidInput("WebDAV 用户名不能为空".into()));
        }
        let redirect_policy = redirect::Policy::custom(|attempt| {
            if let Some(prev) = attempt.previous().last() {
                if let Err(msg) = validate_redirect_url(prev, attempt.url(), attempt.previous().len())
                {
                    return attempt.error(msg);
                }
            } else if attempt.previous().len() >= 5 {
                return attempt.error("WebDAV 重定向次数过多");
            }
            attempt.follow()
        });
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(12))
            .redirect(redirect_policy)
            .user_agent(format!("Paperkite/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| PaperkiteError::Sync(format!("初始化 HTTP 客户端失败: {e}")))?;

        Ok(Self {
            client,
            endpoint: cleaned_endpoint,
            remote_base_path: remote_base_path.trim().trim_matches('/').to_string(),
            username: username.trim().to_string(),
            password,
            known_dirs: Mutex::new(HashSet::new()),
        })
    }

    fn build_url(&self, rel_path: &str, trailing_slash: bool) -> String {
        let mut segments: Vec<String> = Vec::new();
        if !self.remote_base_path.is_empty() {
            for seg in self.remote_base_path.split('/').filter(|s| !s.is_empty()) {
                segments.push(encode_path_segment(seg));
            }
        }
        for seg in rel_path.split('/').filter(|s| !s.is_empty()) {
            segments.push(encode_path_segment(seg));
        }

        let mut url = self.endpoint.clone();
        if !segments.is_empty() {
            url.push('/');
            url.push_str(&segments.join("/"));
        }
        if trailing_slash && !url.ends_with('/') {
            url.push('/');
        }
        url
    }

    fn send_with_retry<F>(&self, mut make_req: F) -> PaperkiteResult<Response>
    where
        F: FnMut(&Client) -> RequestBuilder,
    {
        let mut attempt: u32 = 0;
        loop {
            let req = make_req(&self.client).basic_auth(&self.username, Some(&self.password));
            match req.send() {
                Ok(resp) => {
                    let status = resp.status();
                    if status == StatusCode::TOO_MANY_REQUESTS
                        || status == StatusCode::SERVICE_UNAVAILABLE
                    {
                        let retry_secs = parse_retry_after(&resp)
                            .unwrap_or_else(|| 1u64 << attempt.min(4));
                        if attempt < MAX_RETRIES {
                            attempt += 1;
                            thread::sleep(Duration::from_secs(retry_secs.min(16)));
                            continue;
                        }
                        return Err(PaperkiteError::RateLimited {
                            retry_after_secs: retry_secs.clamp(15, 3600),
                            message: format!(
                                "WebDAV 服务端限流 ({})，已自动退避，稍后将重试",
                                status.as_u16()
                            ),
                        });
                    }
                    return Ok(resp);
                }
                Err(err) => {
                    if attempt < MAX_RETRIES && (err.is_timeout() || err.is_connect()) {
                        attempt += 1;
                        thread::sleep(Duration::from_secs(1u64 << attempt.min(3)));
                        continue;
                    }
                    return Err(PaperkiteError::Sync(format!("网络请求失败: {err}")));
                }
            }
        }
    }

    fn ensure_dir_chain(&self, rel_dir: &str) -> PaperkiteResult<()> {
        let mut cumulative = String::new();
        // Always make sure remote_base_path itself exists when non-empty.
        if !self.remote_base_path.is_empty() {
            self.mkcol_cached("")?;
        }

        for seg in rel_dir.split('/').filter(|s| !s.is_empty()) {
            if !cumulative.is_empty() {
                cumulative.push('/');
            }
            cumulative.push_str(seg);
            self.mkcol_cached(&cumulative)?;
        }
        Ok(())
    }

    fn mkcol_cached(&self, rel_dir: &str) -> PaperkiteResult<()> {
        let cache_key = rel_dir.to_string();
        if let Ok(guard) = self.known_dirs.lock() {
            if guard.contains(&cache_key) {
                return Ok(());
            }
        }

        let url = self.build_url(rel_dir, true);
        let mkcol = Method::from_bytes(b"MKCOL")
            .map_err(|e| PaperkiteError::Sync(format!("构造 MKCOL 方法失败: {e}")))?;
        let resp = self.send_with_retry(|c| c.request(mkcol.clone(), &url))?;
        let status = resp.status();

        // 201 Created, 405 Method Not Allowed (already exists), 301/200/204 are all acceptable.
        if status.is_success()
            || status == StatusCode::METHOD_NOT_ALLOWED
            || status == StatusCode::MOVED_PERMANENTLY
        {
            if let Ok(mut guard) = self.known_dirs.lock() {
                guard.insert(cache_key);
            }
            return Ok(());
        }

        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err(PaperkiteError::Sync(format!(
                "WebDAV 认证或权限失败 ({})，请检查账号与应用密码",
                status.as_u16()
            )));
        }

        Err(PaperkiteError::Sync(format!(
            "创建远端目录失败 ({}): {url}",
            status.as_u16()
        )))
    }

    fn put_bytes_conditional(
        &self,
        rel_path: &str,
        bytes: &[u8],
        expected_etag: Option<&str>,
        create_only: bool,
    ) -> PaperkiteResult<Option<String>> {
        let url = self.build_url(rel_path, false);
        let parent_dir = rel_path
            .rsplit_once('/')
            .map(|(dir, _)| dir)
            .unwrap_or("");

        // First attempt: if base dir is known, PUT directly to minimize requests.
        let base_known = self
            .known_dirs
            .lock()
            .map(|g| g.contains(parent_dir))
            .unwrap_or(false);
        if !base_known {
            self.ensure_dir_chain(parent_dir)?;
        }

        let build_put = |c: &Client| {
            let mut req = c.put(&url).body(bytes.to_vec());
            if create_only {
                req = req.header(IF_NONE_MATCH, "*");
            } else if let Some(etag) = expected_etag {
                req = req.header(IF_MATCH, etag);
            }
            req
        };

        let resp = self.send_with_retry(build_put)?;
        let status = resp.status();

        if status == StatusCode::PRECONDITION_FAILED {
            return Err(PaperkiteError::SyncPreconditionFailed(format!(
                "远端文件版本已变化 ({}): {rel_path}",
                status.as_u16()
            )));
        }

        if status.is_success() {
            let etag = resp
                .headers()
                .get(ETAG)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            return Ok(etag);
        }

        // Some WebDAV servers return 409 Conflict or 404 when parent or ancestor directories disappeared.
        if status == StatusCode::CONFLICT || status == StatusCode::NOT_FOUND {
            if let Ok(mut guard) = self.known_dirs.lock() {
                guard.clear();
            }
            self.ensure_dir_chain(parent_dir)?;
            let retry_resp = self.send_with_retry(build_put)?;
            let retry_status = retry_resp.status();
            if retry_status == StatusCode::PRECONDITION_FAILED {
                return Err(PaperkiteError::SyncPreconditionFailed(format!(
                    "远端文件版本已变化 ({}): {rel_path}",
                    retry_status.as_u16()
                )));
            }
            if retry_status.is_success() {
                let etag = retry_resp
                    .headers()
                    .get(ETAG)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_string());
                return Ok(etag);
            }
            return Err(PaperkiteError::Sync(format!(
                "上传文件失败 ({}): {rel_path}",
                retry_status.as_u16()
            )));
        }

        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err(PaperkiteError::Sync(format!(
                "WebDAV 认证失败 ({})，请检查账号与应用密码",
                status.as_u16()
            )));
        }

        Err(PaperkiteError::Sync(format!(
            "上传文件失败 ({}): {rel_path}",
            status.as_u16()
        )))
    }

    fn put_bytes(&self, rel_path: &str, bytes: &[u8]) -> PaperkiteResult<()> {
        self.put_bytes_conditional(rel_path, bytes, None, false)
            .map(|_| ())
    }
}

impl SyncProvider for WebDavProvider {
    fn provider_id(&self) -> &'static str {
        "webdav"
    }

    fn test_connection(&self) -> PaperkiteResult<String> {
        // 1. Lightweight PROPFIND Depth: 0 against root endpoint to verify credentials.
        let propfind = Method::from_bytes(b"PROPFIND")
            .map_err(|e| PaperkiteError::Sync(format!("构造 PROPFIND 失败: {e}")))?;
        let root_url = format!("{}/", self.endpoint.trim_end_matches('/'));
        let resp = self.send_with_retry(|c| {
            c.request(propfind.clone(), &root_url).header("Depth", "0")
        })?;
        let status = resp.status();
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err(PaperkiteError::Sync(format!(
                "认证失败 ({})，请确认账号和第三方应用密码是否正确",
                status.as_u16()
            )));
        }
        if !(status.is_success() || status == StatusCode::MULTI_STATUS) {
            return Err(PaperkiteError::Sync(format!(
                "连接 WebDAV 失败，服务返回状态码 {}",
                status.as_u16()
            )));
        }

        // 2. Ensure target remote base directory exists / is writable.
        if !self.remote_base_path.is_empty() {
            self.ensure_dir_chain("")?;
        }

        Ok(format!(
            "连接成功（远程目录：/{}）",
            self.remote_base_path
        ))
    }

    fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
        let url = self.build_url(MANIFEST_FILENAME, false);
        let resp = self.send_with_retry(|c| c.get(&url))?;
        let status = resp.status();

        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err(PaperkiteError::Sync(format!(
                "WebDAV 认证失败 ({})，请重新检查账号与应用密码",
                status.as_u16()
            )));
        }
        if !status.is_success() {
            return Err(PaperkiteError::Sync(format!(
                "拉取远端同步清单失败 ({})",
                status.as_u16()
            )));
        }

        let etag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        let body = resp
            .bytes()
            .map_err(|e| PaperkiteError::Sync(format!("读取远端同步清单响应失败: {e}")))?;
        let manifest: SyncManifest = read_json_bytes(&body).map_err(|e| match e {
            PaperkiteError::UnsupportedSchemaVersion { .. } => e,
            other => PaperkiteError::Sync(format!("解析远端同步清单失败: {other}")),
        })?;
        Ok(Some((manifest, etag)))
    }

    fn put_manifest(
        &self,
        manifest: &SyncManifest,
        expected_etag: Option<&str>,
        create_only: bool,
    ) -> PaperkiteResult<Option<String>> {
        let bytes = serde_json::to_vec_pretty(manifest)?;
        self.put_bytes_conditional(MANIFEST_FILENAME, &bytes, expected_etag, create_only)
    }

    fn download_file(&self, remote_path: &str) -> PaperkiteResult<Vec<u8>> {
        let url = self.build_url(remote_path, false);
        let resp = self.send_with_retry(|c| c.get(&url))?;
        let status = resp.status();
        if status == StatusCode::NOT_FOUND {
            return Err(PaperkiteError::NotFound(format!("远端文件不存在: {remote_path}")));
        }
        if !status.is_success() {
            return Err(PaperkiteError::Sync(format!(
                "下载远端文件失败 ({}): {remote_path}",
                status.as_u16()
            )));
        }
        let bytes = resp
            .bytes()
            .map_err(|e| PaperkiteError::Sync(format!("读取远端文件内容失败: {e}")))?;
        Ok(bytes.to_vec())
    }

    fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> PaperkiteResult<()> {
        self.put_bytes(remote_path, bytes)
    }

    fn delete_file(&self, remote_path: &str) -> PaperkiteResult<()> {
        let url = self.build_url(remote_path, false);
        let resp = self.send_with_retry(|c| c.delete(&url))?;
        let status = resp.status();
        if status.is_success() || status == StatusCode::NOT_FOUND {
            return Ok(());
        }
        Err(PaperkiteError::Sync(format!(
            "删除远端文件失败 ({}): {remote_path}",
            status.as_u16()
        )))
    }
}

pub(crate) fn parse_retry_after_str(raw: &str) -> Option<u64> {
    raw.trim()
        .parse::<u64>()
        .ok()
        .map(|secs| secs.clamp(1, 3600))
}

pub(crate) fn validate_redirect_url(
    prev: &Url,
    next: &Url,
    hops: usize,
) -> Result<(), &'static str> {
    if hops >= 5 {
        return Err("WebDAV 重定向次数过多");
    }
    if prev.scheme() == "https" && next.scheme() != "https" {
        return Err("禁止从 HTTPS 降级重定向至明文 HTTP");
    }
    if prev.scheme() != next.scheme() {
        return Err("禁止 WebDAV 跨协议重定向");
    }
    let prev_host = prev.host_str().map(|h| h.to_ascii_lowercase());
    let next_host = next.host_str().map(|h| h.to_ascii_lowercase());
    if prev_host != next_host {
        return Err("禁止 WebDAV 跨主机重定向以防止凭证泄露");
    }
    if prev.port_or_known_default() != next.port_or_known_default() {
        return Err("禁止 WebDAV 跨端口重定向以防止凭证泄露");
    }
    Ok(())
}

fn parse_retry_after(resp: &Response) -> Option<u64> {
    resp.headers()
        .get(RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(parse_retry_after_str)
}

fn encode_path_segment(seg: &str) -> String {
    let mut out = String::with_capacity(seg.len());
    for byte in seg.bytes() {
        let is_unreserved = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_encoded_webdav_urls_cleanly() {
        let provider = WebDavProvider::new(
            "https://dav.jianguoyun.com/dav/".into(),
            "/Paperkite/我的书库/".into(),
            "user@example.com".into(),
            "secret".into(),
        )
        .unwrap();

        let url = provider.build_url("books/bk_01/book.json", false);
        assert_eq!(
            url,
            "https://dav.jianguoyun.com/dav/Paperkite/%E6%88%91%E7%9A%84%E4%B9%A6%E5%BA%93/books/bk_01/book.json"
        );
        assert_eq!(
            provider.build_url("", true),
            "https://dav.jianguoyun.com/dav/Paperkite/%E6%88%91%E7%9A%84%E4%B9%A6%E5%BA%93/"
        );
    }

    #[test]
    fn redirect_policy_enforces_same_origin_and_hop_limit() {
        let base = Url::parse("https://dav.example.com/dav/").unwrap();
        let same_origin = Url::parse("https://dav.example.com:443/dav/sub/").unwrap();
        let downgrade = Url::parse("http://dav.example.com/dav/").unwrap();
        let cross_host = Url::parse("https://evil.example.com/dav/").unwrap();
        let cross_port = Url::parse("https://dav.example.com:8443/dav/").unwrap();

        assert!(validate_redirect_url(&base, &same_origin, 1).is_ok());
        assert!(validate_redirect_url(&base, &same_origin, 5).is_err());
        assert!(validate_redirect_url(&base, &downgrade, 1).is_err());
        assert!(validate_redirect_url(&base, &cross_host, 1).is_err());
        assert!(validate_redirect_url(&base, &cross_port, 1).is_err());
    }
}
