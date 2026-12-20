// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Download of signed runtime packages and their activation when the browser is idle.
//!
//! The source is a GitHub repository `OWNER/NAME`, where the program reads the assets of the
//! latest release, or an HTTPS directory URL that holds the three package files. The program
//! reads `FLOW_MUSIC_MCP_COMPAT_TOKEN` as a GitHub token for a private repository.

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::cmp::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use crate::compat::{
    self, MANIFEST_FILE, MAX_MANIFEST_BYTES, MAX_RUNTIME_BYTES, PackageOrigin, RUNTIME_FILE,
    SIGNATURE_FILE,
};
use crate::config;
use crate::engine::ChromeEngine;

/// Time after the server starts before the first update check.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(20);

/// Time between two update checks.
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// Time between two tries to activate a pending package.
const ACTIVATE_RETRY: Duration = Duration::from_secs(30);

/// Environment variable with an optional GitHub token for a private release repository.
const TOKEN_ENV: &str = "FLOW_MUSIC_MCP_COMPAT_TOKEN";

/// One release asset from the GitHub REST API.
#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    /// File name of the asset.
    name: String,
    /// REST API URL of the asset.
    url: String,
}

/// The part of a GitHub release that the program reads.
#[derive(Debug, Deserialize)]
struct Release {
    /// Assets of the release.
    assets: Vec<ReleaseAsset>,
}

/// Location of the three package files of the newest release.
struct ReleaseFiles {
    /// URL of `manifest.json`.
    manifest: String,
    /// URL of `manifest.json.sig`.
    signature: String,
    /// URL of `runtime.js`.
    runtime: String,
    /// True when the URLs are GitHub REST API asset URLs.
    github_assets: bool,
}

/// Result of one update check.
#[derive(Debug)]
pub(crate) enum CheckOutcome {
    /// The program does not check, for the given reason.
    Skipped(String),
    /// The newest signed package is not newer than the active package.
    UpToDate(String),
    /// A newer signed package is in the cache and waits for activation.
    Staged(String),
}

/// Returns the shared HTTP client for package downloads.
fn http_client() -> &'static reqwest::Client {
    static HTTP: OnceLock<reqwest::Client> = OnceLock::new();
    HTTP.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(120))
            .user_agent(concat!("flow-music-mcp/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

/// Returns the GitHub token for a private release repository, if the environment has one.
fn github_token() -> Option<String> {
    std::env::var(TOKEN_ENV)
        .ok()
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty())
}

/// Sends a GET request and reads at most `limit` bytes of the response body.
async fn get_limited(url: &str, github_asset: bool, limit: usize) -> Result<Vec<u8>> {
    let mut request = http_client().get(url);
    if github_asset {
        request = request.header("Accept", "application/octet-stream");
        if let Some(token) = github_token() {
            request = request.bearer_auth(token);
        }
    }
    let mut response = request
        .send()
        .await
        .with_context(|| format!("cannot download {url}"))?;
    let status = response.status();
    if !status.is_success() {
        bail!("{url} returned HTTP {status}");
    }
    if response
        .content_length()
        .is_some_and(|len| len > limit as u64)
    {
        bail!("{url} is larger than {limit} bytes");
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > limit {
            bail!("{url} is larger than {limit} bytes");
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Finds the package files of the newest release of `source`.
async fn release_files(source: &str) -> Result<ReleaseFiles> {
    if let Some(base) = source.strip_prefix("https://") {
        let base = format!("https://{}", base.trim_end_matches('/'));
        return Ok(ReleaseFiles {
            manifest: format!("{base}/{MANIFEST_FILE}"),
            signature: format!("{base}/{SIGNATURE_FILE}"),
            runtime: format!("{base}/{RUNTIME_FILE}"),
            github_assets: false,
        });
    }
    let valid_repo = source.split('/').count() == 2
        && source
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'));
    if !valid_repo {
        bail!("the package source `{source}` is not OWNER/NAME or an HTTPS URL");
    }
    let url = format!("https://api.github.com/repos/{source}/releases/latest");
    let mut request = http_client()
        .get(&url)
        .header("Accept", "application/vnd.github+json");
    if let Some(token) = github_token() {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .with_context(|| format!("cannot read {url}"))?;
    let status = response.status();
    if !status.is_success() {
        if status == reqwest::StatusCode::NOT_FOUND {
            bail!(
                "{url} returned HTTP 404: no published release, or a private repository without {TOKEN_ENV}"
            );
        }
        bail!("{url} returned HTTP {status}");
    }
    let release: Release = response
        .json()
        .await
        .context("the GitHub release is not valid JSON")?;
    let asset = |name: &str| {
        release
            .assets
            .iter()
            .find(|asset| asset.name == name)
            .map(|asset| asset.url.clone())
            .with_context(|| format!("the latest release of {source} has no {name}"))
    };
    Ok(ReleaseFiles {
        manifest: asset(MANIFEST_FILE)?,
        signature: asset(SIGNATURE_FILE)?,
        runtime: asset(RUNTIME_FILE)?,
        github_assets: true,
    })
}

/// Downloads and checks the newest package. A newer package goes to the cache and waits for activation.
async fn check_source() -> Result<CheckOutcome> {
    let source = config::compat_source();
    let files = release_files(&source).await?;
    let manifest = get_limited(&files.manifest, files.github_assets, MAX_MANIFEST_BYTES).await?;
    let signature = get_limited(&files.signature, files.github_assets, MAX_MANIFEST_BYTES).await?;
    let parsed = compat::verify_manifest(&manifest, &signature)?;
    let active = compat::active();
    if compat::compare_versions(&parsed.version, active.version()) != Ordering::Greater {
        return Ok(CheckOutcome::UpToDate(parsed.version));
    }
    let runtime = get_limited(&files.runtime, files.github_assets, MAX_RUNTIME_BYTES).await?;
    let package = compat::verify_package(&manifest, &signature, &runtime, PackageOrigin::Download)?;
    compat::save_cache(&manifest, &signature, &runtime)
        .context("cannot write the package cache")?;
    let version = package.version().to_string();
    compat::set_pending(package);
    Ok(CheckOutcome::Staged(version))
}

/// Runs one update check and records its result for status output.
pub(crate) async fn check_now() -> CheckOutcome {
    if !config::compat_update_enabled() {
        return CheckOutcome::Skipped("updates are off".to_string());
    }
    if !compat::has_public_key() {
        return CheckOutcome::Skipped("this binary has no public key for packages".to_string());
    }
    match check_source().await {
        Ok(outcome) => {
            let latest = match &outcome {
                CheckOutcome::UpToDate(version) | CheckOutcome::Staged(version) => {
                    Some(version.clone())
                }
                CheckOutcome::Skipped(_) => None,
            };
            compat::record_check(latest, None);
            outcome
        }
        Err(error) => {
            let message = format!("{error:#}");
            compat::record_check(None, Some(message.clone()));
            CheckOutcome::Skipped(message)
        }
    }
}

/// Activates a pending package when no browser operation or job runs.
fn try_activate(engine: &ChromeEngine) {
    if !compat::has_pending() {
        return;
    }
    let Some(_idle) = engine.try_runtime_exclusive() else {
        return;
    };
    if let Some(version) = compat::activate_pending() {
        eprintln!("flow-music-mcp: browser runtime package {version} is active");
    }
}

/// Starts the update task of a server. The task checks for a new package at start and then each 6 hours.
pub(crate) fn start(engine: &Arc<ChromeEngine>) {
    if !config::compat_update_enabled() || !compat::has_public_key() {
        return;
    }
    let weak = Arc::downgrade(engine);
    tokio::spawn(async move {
        tokio::time::sleep(FIRST_CHECK_DELAY).await;
        loop {
            match check_now().await {
                CheckOutcome::Staged(version) => {
                    eprintln!(
                        "flow-music-mcp: browser runtime package {version} waits for an idle browser"
                    );
                }
                CheckOutcome::Skipped(reason) => {
                    eprintln!("flow-music-mcp: runtime package check failed: {reason}");
                }
                CheckOutcome::UpToDate(_) => {}
            }
            let mut waited = Duration::ZERO;
            while waited < CHECK_INTERVAL {
                let Some(engine) = weak.upgrade() else {
                    return;
                };
                try_activate(&engine);
                drop(engine);
                tokio::time::sleep(ACTIVATE_RETRY).await;
                waited += ACTIVATE_RETRY;
            }
        }
    });
}

/// Activates a pending package at once. Use this only before a command starts browser work.
pub(crate) fn activate_now() -> Option<String> {
    compat::activate_pending()
}
