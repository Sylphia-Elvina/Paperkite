use std::collections::HashSet;
use std::io::Read;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::header::{CONTENT_TYPE, DATE, ETAG, IF_MATCH, IF_NONE_MATCH, RETRY_AFTER};
use reqwest::{redirect, Method, StatusCode, Url};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::sync::SyncManifest;
use crate::storage::read_json_bytes;
use crate::sync::config::{normalize_endpoint, normalize_remote_base_path};
use crate::sync::path_filter::is_valid_blob_remote_key;
use crate::sync::{RemoteBlobEntry, SyncProvider};

const MANIFEST_FILENAME: &str = "sync-manifest.json";
const MAX_RETRIES: u32 = 3;
const MAX_PROPFIND_BODY_BYTES: usize = 16 * 1024 * 1024;
const MAX_MANIFEST_BYTES: usize = 16 * 1024 * 1024;
const MAX_REMOTE_FILE_BYTES: usize = 64 * 1024 * 1024;
const MAX_CLEAR_DEPTH: usize = 12;
const MAX_RECURSIVE_DELETE_ITEMS: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RemoteDirChild {
    pub rel_path: String,
    pub is_collection: bool,
}

fn read_reader_bounded<R: Read>(
    reader: R,
    max_bytes: usize,
    label: &str,
) -> PaperkiteResult<Vec<u8>> {
    let mut raw = Vec::new();
    reader
        .take((max_bytes as u64).saturating_add(1))
        .read_to_end(&mut raw)
        .map_err(|e| PaperkiteError::Sync(format!("读取{label}失败: {e}")))?;
    if raw.len() > max_bytes {
        return Err(PaperkiteError::Sync(format!(
            "{label}体积超出安全上限（最大 {} MB）",
            max_bytes / (1024 * 1024)
        )));
    }
    Ok(raw)
}

fn read_response_bytes_bounded(
    resp: reqwest::blocking::Response,
    max_bytes: usize,
    label: &str,
) -> PaperkiteResult<Vec<u8>> {
    if let Some(len) = resp.content_length() {
        if len > max_bytes as u64 {
            return Err(PaperkiteError::Sync(format!(
                "{label}体积超出安全上限（最大 {} MB）",
                max_bytes / (1024 * 1024)
            )));
        }
    }
    read_reader_bounded(resp, max_bytes, label)
}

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
    last_server_time: Mutex<Option<DateTime<Utc>>>,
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
        let cleaned_remote_base_path = normalize_remote_base_path(&remote_base_path)?;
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
            remote_base_path: cleaned_remote_base_path,
            username: username.trim().to_string(),
            password,
            known_dirs: Mutex::new(HashSet::new()),
            last_server_time: Mutex::new(None),
        })
    }

    fn record_server_date(&self, resp: &Response) {
        let status = resp.status();
        if !(status.is_success() || status == StatusCode::MULTI_STATUS) {
            return;
        }
        if let Some(raw) = resp.headers().get(DATE).and_then(|v| v.to_str().ok()) {
            if let Some(dt) = parse_dav_last_modified(raw) {
                if let Ok(mut guard) = self.last_server_time.lock() {
                    *guard = Some(dt);
                }
            }
        }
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
                    self.record_server_date(&resp);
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

    fn propfind_dir_children(&self, dir_rel: &str) -> PaperkiteResult<Option<Vec<RemoteDirChild>>> {
        let propfind = Method::from_bytes(b"PROPFIND")
            .map_err(|e| PaperkiteError::Sync(format!("构造 PROPFIND 失败: {e}")))?;
        let url = self.build_url(dir_rel, true);
        let body = r#"<?xml version="1.0" encoding="utf-8" ?><D:propfind xmlns:D="DAV:"><D:prop><D:resourcetype/></D:prop></D:propfind>"#;
        let resp = self.send_with_retry(|c| {
            c.request(propfind.clone(), &url)
                .header("Depth", "1")
                .header(CONTENT_TYPE, "application/xml; charset=utf-8")
                .body(body)
        })?;
        let status = resp.status();
        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err(PaperkiteError::Sync(format!(
                "WebDAV 认证或权限失败 ({})，无法读取云端目录内容，请检查账号与应用密码",
                status.as_u16()
            )));
        }
        if !(status.is_success() || status == StatusCode::MULTI_STATUS) {
            return Err(PaperkiteError::Sync(format!(
                "列举云端目录内容失败 ({}): {}",
                status.as_u16(),
                if dir_rel.is_empty() {
                    &self.remote_base_path
                } else {
                    dir_rel
                }
            )));
        }

        let raw = read_response_bytes_bounded(resp, MAX_PROPFIND_BODY_BYTES, "云端目录列表响应")?;
        let xml = String::from_utf8(raw)
            .map_err(|_| PaperkiteError::Sync("云端目录列表响应不是有效的 UTF-8 XML".into()))?;
        let dir_url_path = Url::parse(&url)
            .map(|u| u.path().to_string())
            .unwrap_or_default();
        let base_url_str = self.build_url("", true);
        let base_url_path = Url::parse(&base_url_str)
            .map(|u| u.path().to_string())
            .unwrap_or_default();
        Ok(Some(parse_webdav_dir_children_propfind(
            &xml,
            &dir_url_path,
            &base_url_path,
        )))
    }

    fn delete_remote_entry(&self, rel_path: &str, trailing_slash: bool) -> PaperkiteResult<StatusCode> {
        let url = self.build_url(rel_path, trailing_slash);
        let resp = self.send_with_retry(|c| c.delete(&url))?;
        Ok(resp.status())
    }

    fn clear_dir_contents_recursive(
        &self,
        dir_rel: &str,
        depth: usize,
        recursive_delete_budget: &mut usize,
    ) -> PaperkiteResult<()> {
        if depth > MAX_CLEAR_DEPTH {
            return Err(PaperkiteError::Sync(
                "云端同步目录嵌套层级过深，已中止清空；请前往网盘网页端手动清空同步目录后再点击「重置同步基线」"
                    .into(),
            ));
        }

        let Some(mut children) = self.propfind_dir_children(dir_rel)? else {
            return Ok(());
        };

        if depth == 0 {
            if children.len() > MAX_RECURSIVE_DELETE_ITEMS {
                return Err(PaperkiteError::Sync(format!(
                    "云端同步根目录直接子项过多（超过 {MAX_RECURSIVE_DELETE_ITEMS} 项），为避免误清普通目录或触发网盘限流已中止；请确认同步目录设置正确，或前往网盘网页端手动清空后再点击「重置同步基线」"
                )));
            }
            // Always delete `sync-manifest.json` last so partial failures leave the manifest intact.
            children.sort_by(|a, b| {
                let a_is_manifest = !a.is_collection && a.rel_path == MANIFEST_FILENAME;
                let b_is_manifest = !b.is_collection && b.rel_path == MANIFEST_FILENAME;
                a_is_manifest
                    .cmp(&b_is_manifest)
                    .then_with(|| a.rel_path.cmp(&b.rel_path))
            });
        } else {
            let projected = recursive_delete_budget.saturating_add(children.len());
            if projected > MAX_RECURSIVE_DELETE_ITEMS {
                return Err(PaperkiteError::Sync(format!(
                    "当前网盘不支持整目录删除，需逐项删除的子文件过多（超过 {MAX_RECURSIVE_DELETE_ITEMS} 项），为避免触发网盘限流已中止；请前往网盘网页端手动清空同步目录后，再回到此处点击「重置同步基线」"
                )));
            }
            *recursive_delete_budget = projected;
        }

        for child in children {
            if !child.is_collection {
                let status = self.delete_remote_entry(&child.rel_path, false)?;
                if status.is_success() || status == StatusCode::NOT_FOUND {
                    continue;
                }
                if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
                    return Err(PaperkiteError::Sync(format!(
                        "WebDAV 认证或权限失败 ({})，无法删除云端文件: {}",
                        status.as_u16(),
                        child.rel_path
                    )));
                }
                return Err(PaperkiteError::Sync(format!(
                    "删除云端文件失败 ({}): {}",
                    status.as_u16(),
                    child.rel_path
                )));
            }

            // Try single-request collection DELETE first (works on Jianguoyun/Nextcloud for subdirectories).
            let status = self.delete_remote_entry(&child.rel_path, true)?;
            if status.is_success() || status == StatusCode::NOT_FOUND {
                continue;
            }
            if matches!(
                status,
                StatusCode::FORBIDDEN
                    | StatusCode::METHOD_NOT_ALLOWED
                    | StatusCode::CONFLICT
                    | StatusCode::LOCKED
            ) {
                self.clear_dir_contents_recursive(&child.rel_path, depth + 1, recursive_delete_budget)?;
                let retry_status = self.delete_remote_entry(&child.rel_path, true)?;
                if retry_status.is_success() || retry_status == StatusCode::NOT_FOUND {
                    continue;
                }
                return Err(PaperkiteError::Sync(format!(
                    "清空并删除云端目录失败 ({}): {}",
                    retry_status.as_u16(),
                    child.rel_path
                )));
            }
            if status == StatusCode::UNAUTHORIZED {
                return Err(PaperkiteError::Sync(format!(
                    "WebDAV 认证失败 ({})，无法删除云端目录: {}",
                    status.as_u16(),
                    child.rel_path
                )));
            }
            return Err(PaperkiteError::Sync(format!(
                "删除云端目录失败 ({}): {}",
                status.as_u16(),
                child.rel_path
            )));
        }

        Ok(())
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
        let body = read_response_bytes_bounded(resp, MAX_MANIFEST_BYTES, "远端同步清单响应")?;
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
        let mut cas_etag_owned = validate_etag_for_cas(expected_etag)?.map(|s| s.to_string());
        if !create_only && cas_etag_owned.is_none() {
            // M4: Server omitted ETag -> re-fetch manifest right before PUT, refuse blind write
            // if manifest disappeared or rev diverged/regressed, and adopt strong ETag if now returned.
            let Some((remote_latest, remote_etag)) = self.fetch_manifest()? else {
                return Err(PaperkiteError::SyncPreconditionFailed(
                    "远端同步清单在无 ETag 复检时已不存在，已中止写入以防覆盖清空状态".into(),
                ));
            };
            if let Some(strong_etag) = validate_etag_for_cas(remote_etag.as_deref())? {
                cas_etag_owned = Some(strong_etag.to_string());
            }
            if remote_latest.rev.saturating_add(1) != manifest.rev {
                return Err(PaperkiteError::SyncPreconditionFailed(format!(
                    "远端同步清单版本已变化（无 ETag 复检：remote rev={}，目标 rev={}）",
                    remote_latest.rev, manifest.rev
                )));
            }
        }
        let bytes = serde_json::to_vec_pretty(manifest)?;
        self.put_bytes_conditional(
            MANIFEST_FILENAME,
            &bytes,
            cas_etag_owned.as_deref(),
            create_only,
        )
    }

    fn last_server_time(&self) -> Option<DateTime<Utc>> {
        self.last_server_time.lock().ok().and_then(|g| *g)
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
        read_response_bytes_bounded(resp, MAX_REMOTE_FILE_BYTES, "远端文件内容")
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

    fn delete_remote_root(&self) -> PaperkiteResult<()> {
        if self.remote_base_path.trim().is_empty() {
            return Err(PaperkiteError::InvalidInput(
                "云端同步目录为空，已拒绝执行清空操作以防误删网盘根目录".into(),
            ));
        }
        // Keep the sync root directory shell (compatible with Jianguoyun, which rejects DELETE on top-level sync roots)
        // and remove all direct children inside it, deleting `sync-manifest.json` last.
        let mut recursive_delete_budget = 0usize;
        self.clear_dir_contents_recursive("", 0, &mut recursive_delete_budget)?;
        if let Ok(mut guard) = self.known_dirs.lock() {
            guard.clear();
        }
        Ok(())
    }

    fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>> {
        let propfind = Method::from_bytes(b"PROPFIND")
            .map_err(|e| PaperkiteError::Sync(format!("构造 PROPFIND 失败: {e}")))?;
        let url = self.build_url("blobs", true);
        let body = r#"<?xml version="1.0" encoding="utf-8" ?><D:propfind xmlns:D="DAV:"><D:prop><D:getlastmodified/><D:getcontentlength/></D:prop></D:propfind>"#;
        let resp = self.send_with_retry(|c| {
            c.request(propfind.clone(), &url)
                .header("Depth", "1")
                .header(CONTENT_TYPE, "application/xml; charset=utf-8")
                .body(body)
        })?;
        let status = resp.status();
        if status == StatusCode::NOT_FOUND {
            return Ok(Vec::new());
        }
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err(PaperkiteError::Sync(format!(
                "WebDAV 认证失败 ({})，请重新检查账号与应用密码",
                status.as_u16()
            )));
        }
        if !(status.is_success() || status == StatusCode::MULTI_STATUS) {
            return Err(PaperkiteError::Sync(format!(
                "列举远端历史对象失败 ({})",
                status.as_u16()
            )));
        }

        let raw = read_response_bytes_bounded(resp, MAX_PROPFIND_BODY_BYTES, "远端对象列表响应")?;
        let xml = String::from_utf8(raw)
            .map_err(|_| PaperkiteError::Sync("远端对象列表响应不是有效的 UTF-8 XML".into()))?;
        let base_url_str = self.build_url("", true);
        let base_url_path = Url::parse(&base_url_str)
            .map(|u| u.path().to_string())
            .unwrap_or_default();
        Ok(parse_webdav_blobs_propfind(&xml, &base_url_path))
    }
}

/// Parses a WebDAV PROPFIND Depth: 1 XML body and returns direct children strictly under
/// `dir_url_path` (which must itself lie within `base_url_path`), rejecting self/parent/traversal hrefs.
pub(crate) fn parse_webdav_dir_children_propfind(
    xml: &str,
    dir_url_path: &str,
    base_url_path: &str,
) -> Vec<RemoteDirChild> {
    let base_prefix = normalize_decoded_dav_path(base_url_path);
    let dir_prefix = normalize_decoded_dav_path(dir_url_path);
    if base_prefix.is_empty() || dir_prefix.is_empty() {
        return Vec::new();
    }
    if dir_prefix != base_prefix && !dir_prefix.starts_with(&base_prefix) {
        return Vec::new();
    }

    let mut children = Vec::new();
    let mut seen = HashSet::new();
    let mut pos = 0usize;
    let bytes = xml.as_bytes();
    while let Some(rel_start) = find_next_open_tag(xml, pos, "response") {
        let Some(content_start) = skip_tag_end(bytes, rel_start) else {
            break;
        };
        if is_self_closing_before(bytes, content_start) {
            pos = content_start;
            continue;
        }
        let Some((content_end, after_close)) =
            find_matching_close_tag(xml, content_start, "response")
        else {
            break;
        };
        let resp_body = &xml[content_start..content_end];
        pos = after_close;

        let Some(raw_href) = extract_first_element_text(resp_body, "href") else {
            continue;
        };
        let unescaped_href = xml_unescape(raw_href.trim());
        let Some((rel_path, href_trailing_slash)) =
            extract_direct_child_rel_path_from_href(&unescaped_href, &dir_prefix, &base_prefix)
        else {
            continue;
        };
        if !seen.insert(rel_path.clone()) {
            continue;
        }

        let is_collection = href_trailing_slash || response_is_collection(resp_body);
        children.push(RemoteDirChild {
            rel_path,
            is_collection,
        });
    }

    children
}

fn response_is_collection(resp_body: &str) -> bool {
    let bytes = resp_body.as_bytes();
    let mut pos = 0usize;
    let mut saw_propstat = false;
    while let Some(open) = find_next_open_tag(resp_body, pos, "propstat") {
        saw_propstat = true;
        let Some(content_start) = skip_tag_end(bytes, open) else {
            break;
        };
        if is_self_closing_before(bytes, content_start) {
            pos = content_start;
            continue;
        }
        let Some((content_end, after_close)) =
            find_matching_close_tag(resp_body, content_start, "propstat")
        else {
            break;
        };
        let propstat_body = &resp_body[content_start..content_end];
        pos = after_close;

        let is_ok = match extract_first_element_text(propstat_body, "status") {
            Some(status_text) => status_text.split_whitespace().any(|tok| tok == "200"),
            None => true,
        };
        if !is_ok {
            continue;
        }
        let prop_scope = extract_first_element_text(propstat_body, "prop").unwrap_or(propstat_body);
        if let Some(rt) = extract_first_element_text(prop_scope, "resourcetype") {
            if find_next_open_tag(rt, 0, "collection").is_some() {
                return true;
            }
        }
    }

    if !saw_propstat {
        let prop_scope = extract_first_element_text(resp_body, "prop").unwrap_or(resp_body);
        if let Some(rt) = extract_first_element_text(prop_scope, "resourcetype") {
            if find_next_open_tag(rt, 0, "collection").is_some() {
                return true;
            }
        }
    }
    false
}

fn extract_direct_child_rel_path_from_href(
    href: &str,
    dir_prefix: &str,
    base_prefix: &str,
) -> Option<(String, bool)> {
    if href.is_empty() || href.contains('\\') {
        return None;
    }
    let path_part = if href.starts_with("http://") || href.starts_with("https://") {
        let parsed = Url::parse(href).ok()?;
        if parsed.query().is_some() || parsed.fragment().is_some() {
            return None;
        }
        parsed.path().to_string()
    } else {
        if href.contains('?') || href.contains('#') {
            return None;
        }
        href.to_string()
    };
    let decoded = percent_decode(&path_part)?;
    if decoded.contains('\\') || decoded.chars().any(|c| c.is_control()) {
        return None;
    }
    if decoded.split('/').any(|seg| seg == ".." || seg == ".") {
        return None;
    }
    let trailing_slash = decoded.ends_with('/');
    let trimmed = decoded.trim_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let normalized = format!("/{trimmed}");
    let rel_under_dir = normalized.strip_prefix(dir_prefix)?;
    if rel_under_dir.is_empty() || rel_under_dir.contains('/') {
        return None;
    }
    let rel_from_base = normalized.strip_prefix(base_prefix)?;
    if rel_from_base.is_empty()
        || rel_from_base
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return None;
    }
    Some((rel_from_base.to_string(), trailing_slash))
}

/// Parses a WebDAV PROPFIND XML multistatus body and returns validated `blobs/<64hex>` entries.
pub(crate) fn parse_webdav_blobs_propfind(xml: &str, base_url_path: &str) -> Vec<RemoteBlobEntry> {
    let base_prefix = normalize_decoded_dav_path(base_url_path);
    let mut entries = Vec::new();
    let mut seen = HashSet::new();

    let mut pos = 0usize;
    let bytes = xml.as_bytes();
    while let Some(rel_start) = find_next_open_tag(xml, pos, "response") {
        let Some(content_start) = skip_tag_end(bytes, rel_start) else {
            break;
        };
        let is_self_closing = is_self_closing_before(bytes, content_start);
        if is_self_closing {
            pos = content_start;
            continue;
        }
        let Some((content_end, after_close)) = find_matching_close_tag(xml, content_start, "response")
        else {
            break;
        };
        let resp_body = &xml[content_start..content_end];
        pos = after_close;

        let Some(raw_href) = extract_first_element_text(resp_body, "href") else {
            continue;
        };
        let unescaped_href = xml_unescape(raw_href.trim());
        let Some(remote_key) = extract_valid_blob_key_from_href(&unescaped_href, &base_prefix) else {
            continue;
        };
        if !seen.insert(remote_key.clone()) {
            continue;
        }

        let (size_bytes, last_modified) = extract_blob_props_from_response(resp_body);
        entries.push(RemoteBlobEntry {
            remote_key,
            size_bytes,
            last_modified,
        });
    }

    entries
}

fn xml_local_name(tag_name: &str) -> String {
    let local = match tag_name.rsplit_once(':') {
        Some((_, name)) => name,
        None => tag_name,
    };
    local.trim().to_ascii_lowercase()
}

fn skip_xml_special(xml: &str, start: usize) -> Option<usize> {
    let rest = &xml[start..];
    if rest.starts_with("<!--") {
        return rest.find("-->").map(|i| start + i + 3);
    }
    if rest.starts_with("<![CDATA[") {
        return rest.find("]]>").map(|i| start + i + 3);
    }
    if rest.starts_with("<?") {
        return rest.find("?>").map(|i| start + i + 2);
    }
    if rest.starts_with("<!") {
        return rest.find('>').map(|i| start + i + 1);
    }
    None
}

fn parse_tag_name(bytes: &[u8], name_start: usize) -> (usize, &str) {
    let mut i = name_start;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() || b == b'>' || b == b'/' {
            break;
        }
        i += 1;
    }
    let name = std::str::from_utf8(&bytes[name_start..i]).unwrap_or("");
    (i, name)
}

fn skip_tag_end(bytes: &[u8], tag_start: usize) -> Option<usize> {
    let mut i = tag_start;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'>' {
            return Some(i + 1);
        }
        i += 1;
    }
    None
}

fn is_self_closing_before(bytes: &[u8], after_gt: usize) -> bool {
    if after_gt < 2 || bytes.get(after_gt - 1) != Some(&b'>') {
        return false;
    }
    let mut i = after_gt - 2;
    while i > 0 && bytes[i].is_ascii_whitespace() {
        i -= 1;
    }
    bytes[i] == b'/'
}

fn find_next_open_tag(xml: &str, mut pos: usize, local_target: &str) -> Option<usize> {
    let bytes = xml.as_bytes();
    while pos < bytes.len() {
        let rel = xml[pos..].find('<')?;
        let lt = pos + rel;
        if let Some(next) = skip_xml_special(xml, lt) {
            pos = next;
            continue;
        }
        if bytes.get(lt + 1) == Some(&b'/') {
            pos = skip_tag_end(bytes, lt + 2)?;
            continue;
        }
        let (_, name) = parse_tag_name(bytes, lt + 1);
        if xml_local_name(name) == local_target {
            return Some(lt);
        }
        pos = skip_tag_end(bytes, lt + 1)?;
    }
    None
}

fn find_matching_close_tag(xml: &str, content_start: usize, local_target: &str) -> Option<(usize, usize)> {
    let bytes = xml.as_bytes();
    let mut pos = content_start;
    let mut depth = 1usize;
    while pos < bytes.len() {
        let rel = xml[pos..].find('<')?;
        let lt = pos + rel;
        if let Some(next) = skip_xml_special(xml, lt) {
            pos = next;
            continue;
        }
        if bytes.get(lt + 1) == Some(&b'/') {
            let (_, name) = parse_tag_name(bytes, lt + 2);
            let after_gt = skip_tag_end(bytes, lt + 2)?;
            if xml_local_name(name) == local_target {
                depth -= 1;
                if depth == 0 {
                    return Some((lt, after_gt));
                }
            }
            pos = after_gt;
            continue;
        }
        let (_, name) = parse_tag_name(bytes, lt + 1);
        let after_gt = skip_tag_end(bytes, lt + 1)?;
        if !is_self_closing_before(bytes, after_gt) && xml_local_name(name) == local_target {
            depth += 1;
        }
        pos = after_gt;
    }
    None
}

fn extract_first_element_text<'a>(xml: &'a str, local_target: &str) -> Option<&'a str> {
    let bytes = xml.as_bytes();
    let open = find_next_open_tag(xml, 0, local_target)?;
    let content_start = skip_tag_end(bytes, open)?;
    if is_self_closing_before(bytes, content_start) {
        return Some("");
    }
    let (content_end, _) = find_matching_close_tag(xml, content_start, local_target)?;
    Some(&xml[content_start..content_end])
}

fn extract_blob_props_from_response(resp_body: &str) -> (Option<u64>, Option<DateTime<Utc>>) {
    let mut size_bytes = None;
    let mut last_modified = None;
    let bytes = resp_body.as_bytes();
    let mut pos = 0usize;
    let mut saw_propstat = false;

    while let Some(open) = find_next_open_tag(resp_body, pos, "propstat") {
        saw_propstat = true;
        let Some(content_start) = skip_tag_end(bytes, open) else {
            break;
        };
        if is_self_closing_before(bytes, content_start) {
            pos = content_start;
            continue;
        }
        let Some((content_end, after_close)) =
            find_matching_close_tag(resp_body, content_start, "propstat")
        else {
            break;
        };
        let propstat_body = &resp_body[content_start..content_end];
        pos = after_close;

        let is_ok = match extract_first_element_text(propstat_body, "status") {
            Some(status_text) => status_text.split_whitespace().any(|tok| tok == "200"),
            None => true,
        };
        if !is_ok {
            continue;
        }
        let prop_scope = extract_first_element_text(propstat_body, "prop").unwrap_or(propstat_body);
        if size_bytes.is_none() {
            size_bytes = extract_first_element_text(prop_scope, "getcontentlength")
                .and_then(|raw| xml_unescape(raw.trim()).parse::<u64>().ok());
        }
        if last_modified.is_none() {
            last_modified = extract_first_element_text(prop_scope, "getlastmodified")
                .and_then(|raw| parse_dav_last_modified(&xml_unescape(raw.trim())));
        }
    }

    if !saw_propstat {
        let prop_scope = extract_first_element_text(resp_body, "prop").unwrap_or(resp_body);
        size_bytes = extract_first_element_text(prop_scope, "getcontentlength")
            .and_then(|raw| xml_unescape(raw.trim()).parse::<u64>().ok());
        last_modified = extract_first_element_text(prop_scope, "getlastmodified")
            .and_then(|raw| parse_dav_last_modified(&xml_unescape(raw.trim())));
    }

    (size_bytes, last_modified)
}

fn is_weak_etag(etag: &str) -> bool {
    let trimmed = etag.trim();
    trimmed.starts_with("W/") || trimmed.starts_with("w/")
}

pub(crate) fn validate_etag_for_cas(etag: Option<&str>) -> PaperkiteResult<Option<&str>> {
    let Some(raw) = etag.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if is_weak_etag(raw) {
        return Err(PaperkiteError::Sync(
            "WebDAV 服务器返回了弱 ETag (W/...)，无法进行安全并发锁校验。请在反向代理或网盘配置中关闭 sync-manifest.json 的自动压缩（gzip/br）后重试".into(),
        ));
    }
    Ok(Some(raw))
}

fn parse_dav_last_modified(raw: &str) -> Option<DateTime<Utc>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    DateTime::parse_from_rfc2822(trimmed)
        .or_else(|_| DateTime::parse_from_rfc3339(trimmed))
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

fn xml_unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        if let Some(semi) = after.find(';') {
            let entity = &after[1..semi];
            let replaced = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => entity[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = replaced {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &after[1..];
    }
    out.push_str(rest);
    out
}

fn percent_decode(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hi = *bytes.get(i + 1)?;
            let lo = *bytes.get(i + 2)?;
            let hex_val = |b: u8| -> Option<u8> {
                match b {
                    b'0'..=b'9' => Some(b - b'0'),
                    b'a'..=b'f' => Some(b - b'a' + 10),
                    b'A'..=b'F' => Some(b - b'A' + 10),
                    _ => None,
                }
            };
            let byte = (hex_val(hi)? << 4) | hex_val(lo)?;
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn normalize_decoded_dav_path(raw: &str) -> String {
    let decoded = percent_decode(raw).unwrap_or_else(|| raw.to_string());
    let trimmed = decoded.trim().trim_matches('/');
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("/{trimmed}/")
    }
}

fn extract_valid_blob_key_from_href(href: &str, base_prefix: &str) -> Option<String> {
    if href.is_empty() || href.contains('\\') {
        return None;
    }
    let path_part = if href.starts_with("http://") || href.starts_with("https://") {
        let parsed = Url::parse(href).ok()?;
        if parsed.query().is_some() || parsed.fragment().is_some() {
            return None;
        }
        parsed.path().to_string()
    } else {
        if href.contains('?') || href.contains('#') {
            return None;
        }
        href.to_string()
    };
    let decoded = percent_decode(&path_part)?;
    if decoded.contains('\\') || decoded.split('/').any(|seg| seg == "..") {
        return None;
    }
    let normalized = format!("/{}", decoded.trim_matches('/'));
    let rel = if base_prefix.is_empty() {
        normalized.trim_start_matches('/')
    } else {
        let base_no_trailing = base_prefix.trim_end_matches('/');
        if normalized == base_no_trailing {
            return None;
        }
        let with_slash = format!("{base_no_trailing}/");
        normalized.strip_prefix(&with_slash)?
    };
    if is_valid_blob_remote_key(rel) {
        Some(rel.to_string())
    } else {
        None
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

        // Empty or slash-only remote_base_path must be rejected so we never target WebDAV root.
        assert!(WebDavProvider::new(
            "https://dav.jianguoyun.com/dav/".into(),
            "".into(),
            "user@example.com".into(),
            "secret".into(),
        )
        .is_err());
        assert!(WebDavProvider::new(
            "https://dav.jianguoyun.com/dav/".into(),
            " / / ".into(),
            "user@example.com".into(),
            "secret".into(),
        )
        .is_err());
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

    #[test]
    fn parse_webdav_blobs_propfind_handles_namespaces_malicious_paths_and_dates() {
        let hex1 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let hex2 = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
        let hex3 = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let xml = format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response>
    <D:href>/dav/Paperkite/%E6%88%91%E7%9A%84%E4%B9%A6%E5%BA%93/blobs/</D:href>
    <D:propstat><D:status>HTTP/1.1 200 OK</D:status></D:propstat>
  </D:response>
  <d:response xmlns:d="DAV:">
    <d:href>/dav/Paperkite/%E6%88%91%E7%9A%84%E4%B9%A6%E5%BA%93/blobs/{hex1}</d:href>
    <d:propstat>
      <d:prop>
        <d:getlastmodified>Mon, 28 Dec 2026 07:00:00 GMT</d:getlastmodified>
        <d:getcontentlength>1234</d:getcontentlength>
      </d:prop>
      <d:status>HTTP/1.1 200 OK</d:status>
    </d:propstat>
    <d:propstat>
      <d:prop><d:getcontentlength>99999</d:getcontentlength></d:prop>
      <d:status>HTTP/1.1 404 Not Found</d:status>
    </d:propstat>
  </d:response>
  <response>
    <href>https://dav.example.com/dav/Paperkite/我的书库/blobs/{hex2}</href>
    <propstat>
      <prop>
        <getlastmodified>2026-12-28T07:05:00Z</getlastmodified>
        <getcontentlength>42</getcontentlength>
      </prop>
      <status>HTTP/1.1 200 OK</status>
    </propstat>
  </response>
  <DAV:response>
    <DAV:href>/dav/Paperkite/我的书库/blobs/{hex3}</DAV:href>
    <DAV:propstat>
      <DAV:prop><DAV:getlastmodified/></DAV:prop>
      <DAV:status>HTTP/1.1 200 OK</DAV:status>
    </DAV:propstat>
  </DAV:response>
  <D:response>
    <D:href>/dav/Paperkite/我的书库/blobs/../sync-manifest.json</D:href>
  </D:response>
  <D:response>
    <D:href>/dav/Paperkite/我的书库/blobs/not-a-sha256</D:href>
  </D:response>
  <D:response>
    <D:href>/other/Paperkite/我的书库/blobs/{hex1}</D:href>
  </D:response>
  <D:response>
    <D:href>/dav/Paperkite/我的书库/blobs/{hex1}</D:href>
  </D:response>
</D:multistatus>"#
        );

        let entries = parse_webdav_blobs_propfind(
            &xml,
            "/dav/Paperkite/%E6%88%91%E7%9A%84%E4%B9%A6%E5%BA%93/",
        );
        assert_eq!(entries.len(), 3);

        assert_eq!(entries[0].remote_key, format!("blobs/{hex1}"));
        assert_eq!(entries[0].size_bytes, Some(1234));
        assert_eq!(
            entries[0].last_modified.map(|t| t.to_rfc3339()),
            Some("2026-12-28T07:00:00+00:00".into())
        );

        assert_eq!(entries[1].remote_key, format!("blobs/{hex2}"));
        assert_eq!(entries[1].size_bytes, Some(42));
        assert_eq!(
            entries[1].last_modified.map(|t| t.to_rfc3339()),
            Some("2026-12-28T07:05:00+00:00".into())
        );

        assert_eq!(entries[2].remote_key, format!("blobs/{hex3}"));
        assert_eq!(entries[2].size_bytes, None);
        assert_eq!(entries[2].last_modified, None);
    }

    #[test]
    fn bounded_reader_rejects_oversized_remote_payloads() {
        let ok = read_reader_bounded(&b"hello"[..], 5, "测试响应").unwrap();
        assert_eq!(ok, b"hello");

        let err = read_reader_bounded(&b"hello!"[..], 5, "测试响应").unwrap_err();
        assert!(err.to_string().contains("超出安全上限"));
    }

    #[test]
    fn parse_webdav_dir_children_propfind_filters_self_parent_and_traversal() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response>
    <D:href>/dav/Paperkite/</D:href>
    <D:propstat>
      <D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>/dav/Paperkite/sync-manifest.json</D:href>
    <D:propstat>
      <D:prop><D:resourcetype/></D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>/dav/Paperkite/blobs</D:href>
    <D:propstat>
      <D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>/dav/Paperkite/%E6%97%A7%E7%89%88%E7%9B%AE%E5%BD%95/</D:href>
    <D:propstat>
      <D:prop><D:resourcetype/></D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>/dav/Paperkite/../other.txt</D:href>
  </D:response>
  <D:response>
    <D:href>/dav/Paperkite2/escape.txt</D:href>
  </D:response>
  <D:response>
    <D:href>/dav/Paperkite/blobs/nested-file</D:href>
  </D:response>
</D:multistatus>"#;

        let children =
            parse_webdav_dir_children_propfind(xml, "/dav/Paperkite/", "/dav/Paperkite/");
        assert_eq!(
            children,
            vec![
                RemoteDirChild {
                    rel_path: "sync-manifest.json".into(),
                    is_collection: false,
                },
                RemoteDirChild {
                    rel_path: "blobs".into(),
                    is_collection: true,
                },
                RemoteDirChild {
                    rel_path: "旧版目录".into(),
                    is_collection: true,
                },
            ]
        );
    }

    fn spawn_mock_webdav_server<F>(
        handler: F,
    ) -> (String, std::sync::Arc<Mutex<Vec<(String, String)>>>, std::thread::JoinHandle<()>)
    where
        F: Fn(&str, &str) -> (u16, String) + Send + 'static,
    {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        use std::sync::Arc;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let log: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let log_clone = Arc::clone(&log);

        let handle = std::thread::spawn(move || {
            listener.set_nonblocking(false).unwrap();
            while let Ok((mut stream, _)) = listener.accept() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first_line = String::new();
                if reader.read_line(&mut first_line).unwrap_or(0) == 0 {
                    break;
                }
                let parts: Vec<&str> = first_line.split_whitespace().collect();
                if parts.len() < 2 {
                    break;
                }
                let method = parts[0].to_string();
                let path = parts[1].to_string();
                if method == "QUIT" {
                    break;
                }
                let mut content_len = 0usize;
                loop {
                    let mut line = String::new();
                    let n = reader.read_line(&mut line).unwrap_or(0);
                    if n == 0 || line == "\r\n" || line == "\n" {
                        break;
                    }
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            content_len = v.trim().parse::<usize>().unwrap_or(0);
                        }
                    }
                }
                if content_len > 0 {
                    let mut sink = vec![0u8; content_len];
                    let _ = std::io::Read::read_exact(&mut reader, &mut sink);
                }
                log_clone.lock().unwrap().push((method.clone(), path.clone()));
                let (status, body) = handler(&method, &path);
                let reason = match status {
                    200 => "OK",
                    204 => "No Content",
                    207 => "Multi-Status",
                    403 => "Forbidden",
                    404 => "Not Found",
                    405 => "Method Not Allowed",
                    _ => "Error",
                };
                let resp = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });

        (format!("http://127.0.0.1:{}", addr.port()), log, handle)
    }

    fn stop_mock_server(endpoint: &str, handle: std::thread::JoinHandle<()>) {
        use std::io::Write;
        use std::net::TcpStream;
        if let Some(addr) = endpoint.strip_prefix("http://") {
            if let Ok(mut s) = TcpStream::connect(addr) {
                let _ = s.write_all(b"QUIT / HTTP/1.1\r\n\r\n");
            }
        }
        let _ = handle.join();
    }

    #[test]
    fn delete_remote_root_keeps_root_shell_and_deletes_manifest_last() {
        let (endpoint, log, handle) = spawn_mock_webdav_server(|method, path| match (method, path) {
            ("PROPFIND", "/dav/Paperkite/") => (
                207,
                r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response><D:href>/dav/Paperkite/</D:href><D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>
  <D:response><D:href>/dav/Paperkite/sync-manifest.json</D:href><D:propstat><D:prop><D:resourcetype/></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>
  <D:response><D:href>/dav/Paperkite/blobs/</D:href><D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>
  <D:response><D:href>/dav/Paperkite/legacy.txt</D:href><D:propstat><D:prop><D:resourcetype/></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>
</D:multistatus>"#
                    .into(),
            ),
            ("DELETE", "/dav/Paperkite/blobs/") => (204, String::new()),
            ("DELETE", "/dav/Paperkite/legacy.txt") => (204, String::new()),
            ("DELETE", "/dav/Paperkite/sync-manifest.json") => (204, String::new()),
            ("DELETE", "/dav/Paperkite/") => (403, "Forbidden".into()),
            _ => (404, String::new()),
        });

        let provider = WebDavProvider::new(
            format!("{endpoint}/dav"),
            "/Paperkite".into(),
            "user".into(),
            "pass".into(),
        )
        .unwrap();
        provider.delete_remote_root().unwrap();

        let requests = log.lock().unwrap().clone();
        stop_mock_server(&endpoint, handle);

        assert!(!requests.iter().any(|(m, p)| m == "DELETE" && p == "/dav/Paperkite/"));
        assert_eq!(
            requests,
            vec![
                ("PROPFIND".into(), "/dav/Paperkite/".into()),
                ("DELETE".into(), "/dav/Paperkite/blobs/".into()),
                ("DELETE".into(), "/dav/Paperkite/legacy.txt".into()),
                ("DELETE".into(), "/dav/Paperkite/sync-manifest.json".into()),
            ]
        );
    }

    #[test]
    fn delete_remote_root_falls_back_to_recursive_clear_when_subdir_delete_rejected() {
        let deleted_nested = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let deleted_nested_srv = std::sync::Arc::clone(&deleted_nested);
        let (endpoint, log, handle) = spawn_mock_webdav_server(move |method, path| match (method, path) {
            ("PROPFIND", "/dav/Paperkite/") => (
                207,
                r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response><D:href>/dav/Paperkite/blobs/</D:href><D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>
  <D:response><D:href>/dav/Paperkite/sync-manifest.json</D:href><D:propstat><D:prop><D:resourcetype/></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>
</D:multistatus>"#
                    .into(),
            ),
            ("DELETE", "/dav/Paperkite/blobs/") => {
                if deleted_nested_srv.load(std::sync::atomic::Ordering::SeqCst) {
                    (204, String::new())
                } else {
                    (405, String::new())
                }
            }
            ("PROPFIND", "/dav/Paperkite/blobs/") => (
                207,
                r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response><D:href>/dav/Paperkite/blobs/obj1</D:href><D:propstat><D:prop><D:resourcetype/></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>
</D:multistatus>"#
                    .into(),
            ),
            ("DELETE", "/dav/Paperkite/blobs/obj1") => {
                deleted_nested_srv.store(true, std::sync::atomic::Ordering::SeqCst);
                (204, String::new())
            }
            ("DELETE", "/dav/Paperkite/sync-manifest.json") => (204, String::new()),
            _ => (404, String::new()),
        });

        let provider = WebDavProvider::new(
            format!("{endpoint}/dav"),
            "/Paperkite".into(),
            "user".into(),
            "pass".into(),
        )
        .unwrap();
        provider.delete_remote_root().unwrap();

        let requests = log.lock().unwrap().clone();
        stop_mock_server(&endpoint, handle);

        assert_eq!(
            requests,
            vec![
                ("PROPFIND".into(), "/dav/Paperkite/".into()),
                ("DELETE".into(), "/dav/Paperkite/blobs/".into()),
                ("PROPFIND".into(), "/dav/Paperkite/blobs/".into()),
                ("DELETE".into(), "/dav/Paperkite/blobs/obj1".into()),
                ("DELETE".into(), "/dav/Paperkite/blobs/".into()),
                ("DELETE".into(), "/dav/Paperkite/sync-manifest.json".into()),
            ]
        );
    }

    #[test]
    fn delete_remote_root_aborts_before_deleting_when_recursive_count_exceeds_limit() {
        let mut blobs_xml = String::from(
            r#"<?xml version="1.0" encoding="utf-8"?><D:multistatus xmlns:D="DAV:">"#,
        );
        for i in 0..=MAX_RECURSIVE_DELETE_ITEMS {
            blobs_xml.push_str(&format!(
                "<D:response><D:href>/dav/Paperkite/blobs/f_{i}</D:href><D:propstat><D:prop><D:resourcetype/></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>"
            ));
        }
        blobs_xml.push_str("</D:multistatus>");

        let (endpoint, log, handle) = spawn_mock_webdav_server(move |method, path| match (method, path) {
            ("PROPFIND", "/dav/Paperkite/") => (
                207,
                r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response><D:href>/dav/Paperkite/blobs/</D:href><D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>
  <D:response><D:href>/dav/Paperkite/sync-manifest.json</D:href><D:propstat><D:prop><D:resourcetype/></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>
</D:multistatus>"#
                    .into(),
            ),
            ("DELETE", "/dav/Paperkite/blobs/") => (403, String::new()),
            ("PROPFIND", "/dav/Paperkite/blobs/") => (207, blobs_xml.clone()),
            _ => (204, String::new()),
        });

        let provider = WebDavProvider::new(
            format!("{endpoint}/dav"),
            "/Paperkite".into(),
            "user".into(),
            "pass".into(),
        )
        .unwrap();
        let err = provider.delete_remote_root().unwrap_err();
        let requests = log.lock().unwrap().clone();
        stop_mock_server(&endpoint, handle);

        assert!(err.to_string().contains("超过"));
        assert!(!requests
            .iter()
            .any(|(m, p)| m == "DELETE" && p == "/dav/Paperkite/sync-manifest.json"));
        assert!(!requests
            .iter()
            .any(|(m, p)| m == "DELETE" && p.starts_with("/dav/Paperkite/blobs/f_")));
    }

    #[test]
    fn delete_remote_root_handles_missing_root_and_surfaces_propfind_forbidden() {
        let (ep404, _, h404) = spawn_mock_webdav_server(|_, _| (404, String::new()));
        let p404 = WebDavProvider::new(
            format!("{ep404}/dav"),
            "/Paperkite".into(),
            "user".into(),
            "pass".into(),
        )
        .unwrap();
        assert!(p404.delete_remote_root().is_ok());
        stop_mock_server(&ep404, h404);

        let (ep403, _, h403) = spawn_mock_webdav_server(|_, _| (403, String::new()));
        let p403 = WebDavProvider::new(
            format!("{ep403}/dav"),
            "/Paperkite".into(),
            "user".into(),
            "pass".into(),
        )
        .unwrap();
        let err = p403.delete_remote_root().unwrap_err();
        stop_mock_server(&ep403, h403);
        assert!(err.to_string().contains("403"));
    }

    #[test]
    fn delete_remote_root_aborts_before_deleting_when_root_has_too_many_children() {
        let mut root_xml = String::from(
            r#"<?xml version="1.0" encoding="utf-8"?><D:multistatus xmlns:D="DAV:">"#,
        );
        root_xml.push_str(
            "<D:response><D:href>/dav/Paperkite/sync-manifest.json</D:href><D:propstat><D:prop><D:resourcetype/></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>",
        );
        for i in 0..MAX_RECURSIVE_DELETE_ITEMS {
            root_xml.push_str(&format!(
                "<D:response><D:href>/dav/Paperkite/extra_{i}.txt</D:href><D:propstat><D:prop><D:resourcetype/></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>"
            ));
        }
        root_xml.push_str("</D:multistatus>");

        let (endpoint, log, handle) = spawn_mock_webdav_server(move |method, path| match (method, path) {
            ("PROPFIND", "/dav/Paperkite/") => (207, root_xml.clone()),
            _ => (204, String::new()),
        });

        let provider = WebDavProvider::new(
            format!("{endpoint}/dav"),
            "/Paperkite".into(),
            "user".into(),
            "pass".into(),
        )
        .unwrap();
        let err = provider.delete_remote_root().unwrap_err();
        let requests = log.lock().unwrap().clone();
        stop_mock_server(&endpoint, handle);

        assert!(err.to_string().contains("超过"));
        assert!(!requests.iter().any(|(m, _)| m == "DELETE"));
    }
}
