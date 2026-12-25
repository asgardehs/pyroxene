//! How Pyroxene goes online: Typst packages (`publish/packages.rs`) and the check for a new version
//! (`update.rs`) both use this. Git does its own.

use std::sync::Arc;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};

/// How long to wait for the server at each step. There's no limit on the whole download, because a
/// big package on a slow line is still arriving.
const PATIENCE: Duration = Duration::from_secs(15);

/// Fetches over HTTPS. It trusts the certificates the system trusts, and uses the system's proxy
/// on Windows, or the one in the environment (`HTTPS_PROXY`). It's sent on to another address at most
/// `redirects` times; with 0, the answer says where it would have been sent.
pub(crate) fn agent(redirects: u32) -> ureq::Agent {
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .max_redirects(redirects)
        .timeout_resolve(Some(PATIENCE))
        .timeout_connect(Some(PATIENCE))
        .timeout_recv_response(Some(PATIENCE))
        .timeout_per_read(Some(PATIENCE))
        .build()
        .into()
}
