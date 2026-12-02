//! WebDAV sync: a small client and a last-write-wins merge of two stores.

use crate::store::{MergeReport, Store};

/// Name of the store file on the remote server.
pub const STORE_FILE: &str = "store.json";

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("服务器地址无效：{0}")]
    InvalidUrl(String),
    #[error("连接失败：{0}")]
    Network(String),
    #[error("登录失败，请检查账号和应用密码")]
    Unauthorized,
    #[error("服务器返回了意外的状态码 {0}")]
    Status(u16),
    #[error("远端的数据文件无法解析")]
    CorruptRemote,
}

/// A place the store can be uploaded to and downloaded from.
/// Implemented by [`WebDavClient`] and by an in-memory fake in tests.
pub trait Remote {
    /// Fetch a file; `Ok(None)` when it does not exist.
    fn get(&self, path: &str) -> Result<Option<Vec<u8>>, SyncError>;
    /// Upload a file, creating parent folders as needed.
    fn put(&self, path: &str, bytes: &[u8]) -> Result<(), SyncError>;
}

/// Turn an HTTP error status into `SyncError`. The agent is configured not to
/// treat them as errors itself (the weather code wants to see every status).
fn checked(
    response: ureq::http::Response<ureq::Body>,
) -> Result<ureq::http::Response<ureq::Body>, SyncError> {
    let status = response.status().as_u16();
    if status >= 400 {
        Err(map_err(ureq::Error::StatusCode(status)))
    } else {
        Ok(response)
    }
}

fn map_err(error: ureq::Error) -> SyncError {
    match error {
        ureq::Error::StatusCode(401 | 403) => SyncError::Unauthorized,
        ureq::Error::StatusCode(status) => SyncError::Status(status),
        other => SyncError::Network(other.to_string()),
    }
}

/// Standard base64 with padding; used for HTTP basic authentication.
fn base64(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Escape one path segment (`percent-encoding` for non-ASCII and reserved characters).
fn segment(raw: &str) -> String {
    let mut out = String::new();
    for byte in raw.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// A WebDAV client bound to one server, account and folder.
pub struct WebDavClient {
    agent: ureq::Agent,
    base: url::Url,
    authorization: String,
}

impl WebDavClient {
    /// `server_url` is the server address; `remote_dir` (e.g. `kite`) is appended
    /// to it as path segments.
    pub fn new(
        server_url: &str,
        username: &str,
        password: &str,
        remote_dir: &str,
    ) -> Result<Self, SyncError> {
        let mut base = url::Url::parse(server_url.trim())
            .map_err(|_| SyncError::InvalidUrl(server_url.to_string()))?;
        if !matches!(base.scheme(), "http" | "https") {
            return Err(SyncError::InvalidUrl(server_url.to_string()));
        }
        let mut path = base.path().trim_end_matches('/').to_string();
        for part in remote_dir.trim().trim_matches('/').split('/') {
            if !part.is_empty() {
                path.push('/');
                path.push_str(&segment(part));
            }
        }
        path.push('/');
        base.set_path(&path);
        let agent = crate::http::agent(std::time::Duration::from_secs(30));
        Ok(WebDavClient {
            agent,
            base,
            authorization: format!(
                "Basic {}",
                base64(format!("{username}:{password}").as_bytes())
            ),
        })
    }

    fn url(&self, path: &str) -> String {
        self.base
            .join(path)
            .map(|u| u.to_string())
            .unwrap_or_else(|_| self.base.to_string())
    }

    /// Send a request with the stored credentials. `url` must be absolute.
    fn call(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Vec<u8>,
    ) -> Result<ureq::http::Response<ureq::Body>, SyncError> {
        let mut request = ureq::http::Request::builder()
            .method(method)
            .uri(url)
            .header("Authorization", &self.authorization);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request
            .body(body)
            .map_err(|e| SyncError::Network(e.to_string()))?;
        self.agent.run(request).map_err(map_err).and_then(checked)
    }

    /// Check address, account and folder by listing the folder itself.
    pub fn test_connection(&self) -> Result<(), SyncError> {
        self.call(
            "PROPFIND",
            self.base.as_str(),
            &[("Depth", "0")],
            Vec::new(),
        )
        .map(|_| ())
    }

    /// Create the folder (and its parents) on the server; existing folders are fine.
    pub fn ensure_folder(&self) -> Result<(), SyncError> {
        let mut path = String::new();
        for part in self.base.path().trim_matches('/').split('/') {
            if part.is_empty() {
                continue;
            }
            path.push('/');
            path.push_str(part);
            match self.call("MKCOL", &self.url(&path), &[], Vec::new()) {
                Ok(_) | Err(SyncError::Status(405)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn upload(&self, path: &str, bytes: &[u8]) -> Result<(), SyncError> {
        let headers = [("Content-Type", "application/json; charset=utf-8")];
        self.call("PUT", &self.url(path), &headers, bytes.to_vec())
            .map(|_| ())
    }
}

impl Remote for WebDavClient {
    fn get(&self, path: &str) -> Result<Option<Vec<u8>>, SyncError> {
        match self.call("GET", &self.url(path), &[], Vec::new()) {
            Ok(mut response) => response.body_mut().read_to_vec().map(Some).map_err(map_err),
            Err(SyncError::Status(404)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn put(&self, path: &str, bytes: &[u8]) -> Result<(), SyncError> {
        self.upload(path, bytes).or_else(|error| match error {
            // The folder is missing: create it and try once more.
            SyncError::Status(404) => self.ensure_folder().and_then(|()| self.upload(path, bytes)),
            other => Err(other),
        })
    }
}

/// What one sync did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncReport {
    pub merged: MergeReport,
    /// The merged store differed from the remote copy and was uploaded.
    pub uploaded: bool,
}

/// Bring `local` and the remote copy in line: download the remote store, merge
/// it into the local one (most recent change wins per item, deletions included)
/// and upload the result if the remote copy is behind.
pub fn sync(local: &mut Store, remote: &dyn Remote) -> Result<SyncReport, SyncError> {
    let Some(bytes) = remote.get(STORE_FILE)? else {
        remote.put(STORE_FILE, local.to_json().as_bytes())?;
        return Ok(SyncReport {
            merged: MergeReport::default(),
            uploaded: true,
        });
    };
    let theirs = Store::parse(&bytes).map_err(|_| SyncError::CorruptRemote)?;
    let merged = local.merge(&theirs);
    let uploaded = *local != theirs;
    if uploaded {
        remote.put(STORE_FILE, local.to_json().as_bytes())?;
    }
    Ok(SyncReport { merged, uploaded })
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, collections::HashMap};

    use chrono::{NaiveDate, Utc};

    use super::*;
    use crate::{
        model::{Color, Freq},
        store::{DailyOptions, TodoInput},
        Id,
    };

    /// A remote folder that lives in memory.
    struct MemoryRemote(RefCell<HashMap<String, Vec<u8>>>);

    impl MemoryRemote {
        fn new() -> Self {
            MemoryRemote(RefCell::new(HashMap::new()))
        }
    }

    impl Remote for MemoryRemote {
        fn get(&self, path: &str) -> Result<Option<Vec<u8>>, SyncError> {
            Ok(self.0.borrow().get(path).cloned())
        }

        fn put(&self, path: &str, bytes: &[u8]) -> Result<(), SyncError> {
            self.0.borrow_mut().insert(path.to_string(), bytes.to_vec());
            Ok(())
        }
    }

    fn day(n: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, n).unwrap()
    }

    fn at(minutes: u32) -> chrono::DateTime<Utc> {
        "2026-11-30T08:00:00Z"
            .parse::<chrono::DateTime<Utc>>()
            .unwrap()
            + chrono::Duration::minutes(minutes as i64)
    }

    fn add(store: &mut Store, title: &str, minutes: u32) -> Id {
        store.add_todo(
            TodoInput {
                title: title.into(),
                date: Some(day(30)),
                ..Default::default()
            },
            at(minutes),
        )
    }

    #[test]
    fn first_sync_uploads_and_second_device_downloads() {
        let remote = MemoryRemote::new();
        let mut laptop = Store::new();
        let id = add(&mut laptop, "写周报", 0);
        assert!(sync(&mut laptop, &remote).unwrap().uploaded);

        let mut desktop = Store::new();
        let report = sync(&mut desktop, &remote).unwrap();
        assert_eq!(report.merged.added, 1);
        assert!(!report.uploaded, "nothing new to upload");
        assert_eq!(desktop.get(id).unwrap().title, "写周报");
    }

    #[test]
    fn newest_change_wins_per_item() {
        let remote = MemoryRemote::new();
        let mut a = Store::new();
        let mut b = Store::new();
        let a_only = add(&mut a, "只在 A", 0);
        let b_only = add(&mut b, "只在 B", 1);
        let shared = add(&mut a, "原始标题", 0);
        sync(&mut a, &remote).unwrap();

        // B downloads A's copy, then both edit the shared todo; B edits later.
        sync(&mut b, &remote).unwrap();
        a.update_todo(shared, at(5), |t| t.title = "A 的修改".into())
            .unwrap();
        sync(&mut a, &remote).unwrap();
        b.update_todo(shared, at(9), |t| t.title = "B 的修改".into())
            .unwrap();
        sync(&mut b, &remote).unwrap();
        sync(&mut a, &remote).unwrap();

        assert_eq!(a.get(shared).unwrap().title, "B 的修改", "later write wins");
        assert_eq!(b.get(shared).unwrap().title, "B 的修改");
        assert!(a.get(a_only).is_some_and(|t| t.is_alive()));
        assert!(b.get(b_only).is_some_and(|t| t.is_alive()));
        assert!(
            a.get(b_only).is_some_and(|t| t.is_alive()),
            "A picks up B's todo"
        );
    }

    #[test]
    fn deletion_propagates_through_tombstones() {
        let remote = MemoryRemote::new();
        let mut a = Store::new();
        let mut b = Store::new();
        let doomed = add(&mut a, "要删除", 0);
        sync(&mut a, &remote).unwrap();
        sync(&mut b, &remote).unwrap();

        a.delete_todo(doomed, at(10));
        sync(&mut a, &remote).unwrap();
        let report = sync(&mut b, &remote).unwrap();
        assert_eq!(report.merged.removed, 1);
        assert!(
            !b.get(doomed).is_some_and(|t| t.is_alive()),
            "deleted on B as well"
        );
    }

    #[test]
    fn deleted_repeating_occurrences_are_not_resurrected() {
        let remote = MemoryRemote::new();
        let dec = |n: u32| NaiveDate::from_ymd_opt(2026, 12, n).unwrap();
        let mut a = Store::new();
        let seed = add(&mut a, "每日站会", 0);
        a.set_repeat(seed, crate::model::RepeatRule::new(Freq::Daily), at(0))
            .unwrap();
        assert_eq!(a.generate_repeats(day(30), 3, at(0)), 3, "Dec 1..3");
        let occurrence = a.top_level_on(Some(dec(1)))[0].id;
        a.delete_todo(occurrence, at(5));
        sync(&mut a, &remote).unwrap();

        let mut b = Store::new();
        sync(&mut b, &remote).unwrap();
        assert_eq!(
            b.generate_repeats(day(30), 3, at(20)),
            0,
            "the tombstone keeps the occurrence deleted"
        );
        assert_eq!(b.top_level_on(Some(day(30))).len(), 1);
        assert!(b.top_level_on(Some(dec(1))).is_empty());
        assert_eq!(b.top_level_on(Some(dec(2)))[0].title, "每日站会");
    }

    #[test]
    fn corrupt_remote_is_reported_not_crashing() {
        let remote = MemoryRemote::new();
        remote
            .0
            .borrow_mut()
            .insert(STORE_FILE.to_string(), b"{not json".to_vec());
        let mut local = Store::new();
        assert!(matches!(
            sync(&mut local, &remote),
            Err(SyncError::CorruptRemote)
        ));
    }

    #[test]
    fn base64_and_segments() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"a"), "YQ==");
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"abc"), "YWJj");
        assert_eq!(base64("user:pass".as_bytes()), "dXNlcjpwYXNz");
        assert_eq!(segment("kite"), "kite");
        assert_eq!(
            segment("我的 目录"),
            "%E6%88%91%E7%9A%84%20%E7%9B%AE%E5%BD%95"
        );
    }

    #[test]
    fn client_url_building() {
        let client =
            WebDavClient::new("https://dav.jianguoyun.com/dav", "u", "p", "kite/").unwrap();
        assert_eq!(
            client.url(STORE_FILE),
            "https://dav.jianguoyun.com/dav/kite/store.json"
        );
        let client = WebDavClient::new("https://example.com/dav/", "u", "p", "我的").unwrap();
        assert_eq!(
            client.url(STORE_FILE),
            "https://example.com/dav/%E6%88%91%E7%9A%84/store.json"
        );
        assert!(matches!(
            WebDavClient::new("ftp://x", "u", "p", ""),
            Err(SyncError::InvalidUrl(_))
        ));
        assert!(matches!(
            WebDavClient::new("not a url", "u", "p", ""),
            Err(SyncError::InvalidUrl(_))
        ));
    }

    #[test]
    fn round_trip_through_json_keeps_everything() {
        let mut store = Store::new();
        let id = add(&mut store, "[工作] 带颜色", 0);
        store
            .update_todo(id, at(1), |t| t.color = Some(Color::Blue))
            .unwrap();
        store.add_countdown(
            "下班",
            crate::model::CountdownRepeat::Daily,
            chrono::NaiveTime::from_hms_opt(18, 0, 0).unwrap(),
            at(2),
        );
        let list = store.add_note_list("便签", at(3));
        store.add_note(list, "[灵感] 一个想法", at(4));
        store.daily_pass(
            day(30),
            &DailyOptions {
                auto_carry: true,
                ahead_days: 60,
                keep_days: 30,
            },
            at(5),
        );

        let bytes = store.to_json();
        let back = Store::parse(bytes.as_bytes()).unwrap();
        assert_eq!(back, store);
    }

    /// Talks to a real WebDAV server over HTTPS without credentials: the TLS
    /// handshake must work and the server's refusal must come back as an error.
    /// Run with `cargo test -p todo-core -- --ignored live`.
    #[test]
    #[ignore = "needs network access"]
    fn live_https_is_refused_cleanly() {
        let client =
            WebDavClient::new("https://dav.jianguoyun.com/dav", "nobody", "wrong", "kite").unwrap();
        let error = client.get(STORE_FILE).unwrap_err();
        assert!(matches!(error, SyncError::Unauthorized), "got {error}");
    }
}
