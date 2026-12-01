//! The HTTP client shared by sync and weather.

use std::time::Duration;

use ureq::tls::{TlsConfig, TlsProvider};

/// An HTTP client for `timeout` seconds at most.
///
/// It uses the TLS stack of the operating system (SChannel on Windows): no
/// crypto libraries to build, and certificates companies install on their
/// employees' machines are trusted. ureq otherwise defaults to Rustls, and
/// panics on the first `https` request when that feature is not enabled.
pub fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .build(),
        )
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into()
}
