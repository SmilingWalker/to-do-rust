//! Looking for a newer release.
//!
//! A release is announced by a small JSON file published next to the download
//! (any static hosting works), with the version and where to get it:
//!
//! ```json
//! { "version": "0.2.0", "url": "https://example.com/todo-app-0.2.0.zip", "notes": "…" }
//! ```
//!
//! The address of that file is a setting; with no address nothing is checked.

use std::time::Duration;

use serde::Deserialize;

use crate::http;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Release {
    pub version: String,
    /// Where the new version can be downloaded.
    pub url: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("连不上更新服务器，请检查网络或接口地址：{0}")]
    Network(String),
    #[error("更新信息文件无法识别")]
    Unreadable,
    #[error("更新服务暂时不可用（HTTP {0}）")]
    Unavailable(u16),
}

/// Read a manifest. Anything without a version and an address is not a release.
pub fn parse_manifest(text: &str) -> Result<Release, UpdateError> {
    // Windows tools often write a byte-order mark in front of JSON files.
    let text = text.trim().trim_start_matches('\u{feff}');
    let release: Release = serde_json::from_str(text).map_err(|_| UpdateError::Unreadable)?;
    let ready = !release.version.trim().is_empty() && !release.url.trim().is_empty();
    ready.then_some(release).ok_or(UpdateError::Unreadable)
}

/// A version as numbers: "1.2.10" is `[1, 2, 10]`. A suffix such as "-beta.2"
/// makes it a pre-release, which comes before the release of the same number.
fn version_parts(version: &str) -> (Vec<u64>, Option<Vec<u64>>) {
    let (number, pre) = match version.trim().split_once('-') {
        Some((number, suffix)) if !suffix.trim().is_empty() => (number, Some(numbers(suffix))),
        Some((number, _)) => (number, None),
        None => (version.trim(), None),
    };
    (numbers(number), pre)
}

/// Dot-separated parts as numbers; anything that is not a number counts as 0.
fn numbers(text: &str) -> Vec<u64> {
    text.split('.')
        .map(|part| part.trim().parse::<u64>().unwrap_or(0))
        .collect()
}

/// Whether `candidate` is a newer version than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let (candidate_number, candidate_pre) = version_parts(candidate);
    let (current_number, current_pre) = version_parts(current);
    let length = candidate_number.len().max(current_number.len());
    let pad = |parts: &[u64]| -> Vec<u64> {
        (0..length)
            .map(|index| parts.get(index).copied().unwrap_or(0))
            .collect()
    };
    match pad(&candidate_number).cmp(&pad(&current_number)) {
        std::cmp::Ordering::Greater => return true,
        std::cmp::Ordering::Less => return false,
        std::cmp::Ordering::Equal => {}
    }
    match (candidate_pre, current_pre) {
        // Same number: the release is newer than its pre-releases.
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (Some(candidate), Some(current)) => candidate > current,
        (None, None) => false,
    }
}

/// Fetch the manifest at `url` and say whether it announces something newer
/// than `current`. `Ok(None)` means this is the latest version.
pub fn check(url: &str, current: &str) -> Result<Option<Release>, UpdateError> {
    let mut response = http::agent(Duration::from_secs(15))
        .get(url.trim())
        .header("Accept", "application/json")
        .call()
        .map_err(|error| match error {
            ureq::Error::StatusCode(status) => UpdateError::Unavailable(status),
            other => UpdateError::Network(other.to_string()),
        })?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|error| UpdateError::Network(error.to_string()))?;
    if status >= 400 {
        return Err(UpdateError::Unavailable(status));
    }
    let release = parse_manifest(&text)?;
    Ok(is_newer(&release.version, current).then_some(release))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_gives_the_version_and_where_to_get_it() {
        let release = parse_manifest(
            r#"{"version":"0.2.0","url":"https://example.com/todo-app-0.2.0.zip","notes":"周回顾"}"#,
        )
        .unwrap();
        assert_eq!(release.version, "0.2.0");
        assert_eq!(release.notes, "周回顾");
        assert_eq!(
            parse_manifest(r#"{"version":"0.2.0","url":"https://x"}"#)
                .unwrap()
                .notes,
            "",
            "notes are optional"
        );
        assert!(matches!(parse_manifest("{}"), Err(UpdateError::Unreadable)));
        assert!(matches!(
            parse_manifest(r#"{"version":"1","url":" "}"#),
            Err(UpdateError::Unreadable)
        ));
        assert!(matches!(
            parse_manifest("<html>"),
            Err(UpdateError::Unreadable)
        ));
        assert_eq!(
            parse_manifest("\u{feff}{\"version\":\"0.2.0\",\"url\":\"https://x\"}")
                .unwrap()
                .version,
            "0.2.0",
            "a byte-order mark is tolerated"
        );
    }

    #[test]
    fn versions_compare_by_number_not_by_text() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(is_newer("0.1.0.1", "0.1.0"), "a longer number wins");
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.9", "0.1.10"));
        assert!(!is_newer("1.0.0", "1.0.1"));
    }

    #[test]
    fn pre_releases_come_before_the_release() {
        assert!(is_newer("0.2.0", "0.2.0-beta"));
        assert!(!is_newer("0.2.0-beta", "0.2.0"));
        assert!(is_newer("0.2.0-beta.2", "0.2.0-beta.1"));
        assert!(!is_newer("0.2.0-beta", "0.2.0-beta"));
    }
}
