// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Browser runtime packages: the built-in runtime and signed packages from the `flow-music-mcp-runtime` releases.
//!
//! A package holds the browser runtime that the engine injects as `window.__flowMusicMcp`.
//! A downloaded package replaces the built-in package only
//! when its Ed25519 signature agrees with a public key in this binary, its interface version
//! agrees with this binary, and its version is higher than the version of the active package.

use anyhow::{Context, Result, bail};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use ring::digest::{SHA256, digest};
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::Deserialize;
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use crate::config;
use crate::platform::write_private_file_atomic;

/// Name of the package that this binary accepts. The manifest must give this name.
pub(crate) const PACKAGE_NAME: &str = "flow-music-mcp-runtime";

/// Interface version `(MAJOR, MINOR)` of `window.__flowMusicMcp` that this binary calls.
///
/// A package must have the same major version and the same or a higher minor version.
const HOST_API: (u32, u32) = (1, 1);

/// Base64 Ed25519 public keys (32 raw bytes each) that can sign a package.
const PUBLIC_KEYS: &[&str] = &["eF34XCTuIjTfWCFG9GcUp1JUBoBYtcM49kXLctHzmBw="];

/// Optional public key for a local test build, from the `FLOW_MUSIC_MCP_COMPAT_TEST_KEY` variable at compile time.
const TEST_PUBLIC_KEY: Option<&str> = option_env!("FLOW_MUSIC_MCP_COMPAT_TEST_KEY");

/// Compiled browser runtime bundle of this binary. `build.rs` writes it.
const BUILTIN_RUNTIME_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/music_runtime.js"));

/// Package version of the built-in runtime, from `ts/compat_version.ts`.
const BUILTIN_VERSION: &str = env!("FLOW_MUSIC_MCP_COMPAT_VERSION");

/// Interface version of the built-in runtime, from `ts/compat_version.ts`.
const BUILTIN_API: &str = env!("FLOW_MUSIC_MCP_COMPAT_API");

/// File name of the package manifest in a release and in the cache.
pub(crate) const MANIFEST_FILE: &str = "manifest.json";

/// File name of the Base64 manifest signature in a release and in the cache.
pub(crate) const SIGNATURE_FILE: &str = "manifest.json.sig";

/// File name of the runtime bundle in a release and in the cache.
pub(crate) const RUNTIME_FILE: &str = "runtime.js";

/// Largest manifest or signature file that the program accepts.
pub(crate) const MAX_MANIFEST_BYTES: usize = 256 * 1024;

/// Largest runtime bundle that the program accepts.
pub(crate) const MAX_RUNTIME_BYTES: usize = 16 * 1024 * 1024;

/// Manifest format version that this binary reads.
const MANIFEST_FORMAT: u32 = 1;

/// Package manifest. The signature covers the exact bytes of this file.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Manifest {
    /// Manifest format version.
    format: u32,
    /// Package name; must be `PACKAGE_NAME`.
    package: String,
    /// Package version `MAJOR.MINOR.PATCH`.
    pub(crate) version: String,
    /// Interface version `MAJOR.MINOR` of the runtime.
    api: String,
    /// Lower-case hexadecimal SHA-256 digest of the runtime bundle.
    runtime_sha256: String,
    /// Size of the runtime bundle in bytes.
    runtime_size: usize,
}

/// Origin of a package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackageOrigin {
    /// Runtime compiled into this binary.
    BuiltIn,
    /// Signed package from `<home>/compat`.
    Cache,
    /// Signed package that this process downloaded.
    Download,
}

impl PackageOrigin {
    /// Returns the name of the origin for status output.
    fn as_str(self) -> &'static str {
        match self {
            Self::BuiltIn => "built-in",
            Self::Cache => "cache",
            Self::Download => "download",
        }
    }
}

/// One browser runtime package that the engine can inject.
#[derive(Debug)]
pub(crate) struct Package {
    /// Package version.
    version: String,
    /// Interface version `MAJOR.MINOR`.
    api: String,
    /// Origin of the package.
    origin: PackageOrigin,
    /// Runtime bundle source.
    runtime: Arc<str>,
    /// Short identifier of the runtime bundle (first 16 hexadecimal digits of its SHA-256 digest).
    id: String,
}

impl Package {
    /// Returns the short identifier that marks the injected runtime in a page.
    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    /// Returns the script that installs the runtime as `window.__flowMusicMcp` and marks it with the package identifier.
    ///
    /// The script first drops a runtime of another package from the page, because the runtime
    /// installs itself only when `window.__flowMusicMcp` does not exist.
    pub(crate) fn install_script(&self) -> String {
        let id = &self.id;
        format!(
            "if (window.__flowMusicMcp && window.__flowMusicMcp.__compatId !== \"{id}\") delete window.__flowMusicMcp;\n{}\n;if (window.__flowMusicMcp) window.__flowMusicMcp.__compatId = \"{id}\";",
            self.runtime
        )
    }

    /// Returns the package version.
    pub(crate) fn version(&self) -> &str {
        &self.version
    }

    /// Returns the package description for status output.
    fn status(&self) -> Value {
        json!({
            "version": self.version,
            "api": self.api,
            "origin": self.origin.as_str(),
            "runtime_id": self.id,
        })
    }
}

/// Update state for status output.
#[derive(Debug, Default)]
struct UpdateState {
    /// Time of the last completed update check, in milliseconds since the Unix epoch.
    last_check_ms: Option<i64>,
    /// Version of the newest signed package that the last check found.
    latest_version: Option<String>,
    /// Error of the last check or of the cache load.
    last_error: Option<String>,
    /// Verified package that waits for an idle browser before it becomes active.
    pending: Option<Arc<Package>>,
}

/// Active package. `init` sets it; `activate` replaces it.
static ACTIVE: OnceLock<RwLock<Arc<Package>>> = OnceLock::new();

/// Update state shared by the update task and status output.
static UPDATE: Mutex<Option<UpdateState>> = Mutex::new(None);

/// Returns the lower-case hexadecimal SHA-256 digest of `bytes`.
fn sha256_hex(bytes: &[u8]) -> String {
    digest(&SHA256, bytes)
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Parses a dotted version such as `1.2.3` into its numbers.
fn parse_version(raw: &str) -> Option<Vec<u32>> {
    raw.split('.')
        .map(|part| part.parse::<u32>().ok())
        .collect::<Option<Vec<u32>>>()
        .filter(|parts| !parts.is_empty())
}

/// Compares two dotted versions. A version that cannot be parsed is lower than all others.
pub(crate) fn compare_versions(left: &str, right: &str) -> Ordering {
    parse_version(left).cmp(&parse_version(right))
}

/// Returns true when the interface version `api` agrees with the interface that this binary calls.
fn api_supported(api: &str) -> bool {
    matches!(parse_version(api).as_deref(), Some([major, minor]) if *major == HOST_API.0 && (*major, *minor) >= HOST_API)
}

/// Returns the public keys that can sign a package.
fn public_keys() -> Vec<Vec<u8>> {
    PUBLIC_KEYS
        .iter()
        .copied()
        .chain(TEST_PUBLIC_KEY)
        .filter_map(|key| BASE64.decode(key.trim()).ok())
        .filter(|key| key.len() == 32)
        .collect()
}

/// Returns true when this binary has at least one public key, so that it can accept a package.
pub(crate) fn has_public_key() -> bool {
    !public_keys().is_empty()
}

/// Checks the signature and contents of a manifest, and returns the manifest.
///
/// This check does not read the runtime bundle. `verify_package` checks the bundle.
pub(crate) fn verify_manifest(manifest: &[u8], signature: &[u8]) -> Result<Manifest> {
    if manifest.len() > MAX_MANIFEST_BYTES || signature.len() > MAX_MANIFEST_BYTES {
        bail!("the package manifest or signature is too large");
    }
    let signature = std::str::from_utf8(signature)
        .ok()
        .and_then(|text| BASE64.decode(text.trim()).ok())
        .context("the package signature is not Base64 text")?;
    let keys = public_keys();
    if keys.is_empty() {
        bail!("this binary has no public key for packages");
    }
    let signed = keys.iter().any(|key| {
        UnparsedPublicKey::new(&ED25519, key)
            .verify(manifest, &signature)
            .is_ok()
    });
    if !signed {
        bail!("the package signature does not agree with a public key of this binary");
    }
    let parsed: Manifest =
        serde_json::from_slice(manifest).context("the package manifest is not valid")?;
    if parsed.format != MANIFEST_FORMAT {
        bail!(
            "the package manifest format {} is not supported",
            parsed.format
        );
    }
    if parsed.package != PACKAGE_NAME {
        bail!(
            "the package name `{}` is not `{PACKAGE_NAME}`",
            parsed.package
        );
    }
    if parse_version(&parsed.version).is_none() {
        bail!("the package version `{}` is not valid", parsed.version);
    }
    if !api_supported(&parsed.api) {
        bail!(
            "the package interface {} does not agree with interface {}.{} of this binary",
            parsed.api,
            HOST_API.0,
            HOST_API.1
        );
    }
    if parsed.runtime_size > MAX_RUNTIME_BYTES {
        bail!("the package runtime is too large");
    }
    Ok(parsed)
}

/// Checks a signed manifest and its runtime bundle, and returns the package.
pub(crate) fn verify_package(
    manifest: &[u8],
    signature: &[u8],
    runtime: &[u8],
    origin: PackageOrigin,
) -> Result<Package> {
    let parsed = verify_manifest(manifest, signature)?;
    if runtime.len() != parsed.runtime_size {
        bail!("the package runtime size does not agree with the manifest");
    }
    let hash = sha256_hex(runtime);
    if hash != parsed.runtime_sha256.to_ascii_lowercase() {
        bail!("the package runtime digest does not agree with the manifest");
    }
    let runtime = std::str::from_utf8(runtime).context("the package runtime is not UTF-8 text")?;
    Ok(Package {
        version: parsed.version,
        api: parsed.api,
        origin,
        runtime: Arc::from(runtime),
        id: hash[..16].to_string(),
    })
}

/// Returns the package that is compiled into this binary.
fn builtin_package() -> Package {
    let hash = sha256_hex(BUILTIN_RUNTIME_JS.as_bytes());
    Package {
        version: BUILTIN_VERSION.to_string(),
        api: BUILTIN_API.to_string(),
        origin: PackageOrigin::BuiltIn,
        runtime: Arc::from(BUILTIN_RUNTIME_JS),
        id: hash[..16].to_string(),
    }
}

/// Returns `<home>/compat`, the cache directory of the newest downloaded package.
pub(crate) fn cache_dir() -> PathBuf {
    config::home_dir().join("compat")
}

/// Reads and checks the package in `<home>/compat`. Returns `None` when the cache is empty.
fn load_cache() -> Result<Option<Package>> {
    let dir = cache_dir();
    let manifest_path = dir.join(MANIFEST_FILE);
    if !manifest_path.exists() {
        return Ok(None);
    }
    let manifest = std::fs::read(&manifest_path)?;
    let signature = std::fs::read(dir.join(SIGNATURE_FILE))?;
    let runtime = std::fs::read(dir.join(RUNTIME_FILE))?;
    verify_package(&manifest, &signature, &runtime, PackageOrigin::Cache).map(Some)
}

/// Writes a verified package to `<home>/compat`. The manifest is written last.
pub(crate) fn save_cache(manifest: &[u8], signature: &[u8], runtime: &[u8]) -> Result<()> {
    let dir = cache_dir();
    let _ = std::fs::remove_file(dir.join(MANIFEST_FILE));
    write_private_file_atomic(&dir.join(RUNTIME_FILE), runtime)?;
    write_private_file_atomic(&dir.join(SIGNATURE_FILE), signature)?;
    write_private_file_atomic(&dir.join(MANIFEST_FILE), manifest)
}

/// Runs `edit` on the update state.
fn with_update<T>(edit: impl FnOnce(&mut UpdateState) -> T) -> T {
    let mut guard = match UPDATE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    edit(guard.get_or_insert_with(UpdateState::default))
}

/// Selects the active package: the built-in package, or a newer signed package from the cache.
///
/// When updates are off, the program uses only the built-in package.
pub(crate) fn init() {
    let builtin = builtin_package();
    let mut chosen = builtin;
    if config::compat_update_enabled() && has_public_key() {
        match load_cache() {
            Ok(Some(cached))
                if compare_versions(cached.version(), chosen.version()) == Ordering::Greater =>
            {
                chosen = cached;
            }
            Ok(_) => {}
            Err(error) => with_update(|state| {
                state.last_error = Some(format!("cached package: {error:#}"));
            }),
        }
    }
    let lock = ACTIVE.get_or_init(|| RwLock::new(Arc::new(builtin_package())));
    match lock.write() {
        Ok(mut active) => *active = Arc::new(chosen),
        Err(poisoned) => *poisoned.into_inner() = Arc::new(chosen),
    }
}

/// Returns the active package.
pub(crate) fn active() -> Arc<Package> {
    let lock = ACTIVE.get_or_init(|| RwLock::new(Arc::new(builtin_package())));
    match lock.read() {
        Ok(active) => Arc::clone(&active),
        Err(poisoned) => Arc::clone(&poisoned.into_inner()),
    }
}

/// Records the result of one update check.
pub(crate) fn record_check(latest_version: Option<String>, error: Option<String>) {
    with_update(|state| {
        state.last_check_ms = Some(crate::db::now_epoch_ms());
        if latest_version.is_some() {
            state.latest_version = latest_version;
        }
        state.last_error = error;
    });
}

/// Keeps a verified package until the browser is idle. A newer package replaces an older pending package.
pub(crate) fn set_pending(package: Package) {
    with_update(|state| {
        let newer = state.pending.as_ref().is_none_or(|pending| {
            compare_versions(package.version(), pending.version()) == Ordering::Greater
        });
        if newer {
            state.pending = Some(Arc::new(package));
        }
    });
}

/// Returns true when a verified package waits for activation.
pub(crate) fn has_pending() -> bool {
    with_update(|state| state.pending.is_some())
}

/// Makes the pending package active. The caller must make sure that no browser operation runs.
///
/// Returns the version of the new active package, or `None` when no newer package waits.
pub(crate) fn activate_pending() -> Option<String> {
    let pending = with_update(|state| state.pending.take())?;
    if compare_versions(pending.version(), active().version()) != Ordering::Greater {
        return None;
    }
    let version = pending.version().to_string();
    let lock = ACTIVE.get_or_init(|| RwLock::new(Arc::new(builtin_package())));
    match lock.write() {
        Ok(mut active) => *active = pending,
        Err(poisoned) => *poisoned.into_inner() = pending,
    }
    Some(version)
}

/// Returns the package state for `music_status` and `flow-music-mcp doctor`.
pub(crate) fn status() -> Value {
    let (last_check_ms, latest_version, last_error, pending) = with_update(|state| {
        (
            state.last_check_ms,
            state.latest_version.clone(),
            state.last_error.clone(),
            state.pending.as_ref().map(|p| p.version().to_string()),
        )
    });
    json!({
        "updates_enabled": config::compat_update_enabled(),
        "public_key": has_public_key(),
        "source": config::compat_source(),
        "interface": format!("{}.{}", HOST_API.0, HOST_API.1),
        "built_in_version": BUILTIN_VERSION,
        "active": active().status(),
        "pending_version": pending,
        "latest_version": latest_version,
        "last_check_ms": last_check_ms,
        "last_error": last_error,
    })
}
