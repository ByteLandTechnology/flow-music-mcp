// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Uploads of local audio and image files to Google Flow Music.
//!
//! An uploaded audio file becomes a clip that the edit tools can use. An uploaded image gives an
//! image ID for the prompt image of `music_generate`. This module reads the local file. The
//! browser runtime checks the limits of the site, sends the file, and waits for the server check.

use anyhow::{Context, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::client::MusicClient;
use crate::jobs::run_job;
use crate::queue::ProgressCallback;

/// Largest local file that this program sends to the page. The site limits are lower.
const MAX_UPLOAD_BYTES: u64 = 64 * 1024 * 1024;

/// Time limit of one upload and its server check.
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(600);

/// Parameters for `music_upload`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct UploadParams {
    /// Absolute path of a local audio file (under 4 minutes and 40 MiB) or image file (under 5 MiB).
    pub(crate) path: String,
    /// File kind: "audio" or "image". Default: from the file type.
    pub(crate) kind: Option<String>,
}

/// Uploads a local audio or image file.
pub(crate) async fn upload(client: &MusicClient, req: UploadParams) -> Result<Value> {
    let path = Path::new(&req.path);
    let meta = tokio::fs::metadata(path)
        .await
        .with_context(|| format!("Cannot read {}", req.path))?;
    anyhow::ensure!(meta.is_file(), "{} is not a file", req.path);
    anyhow::ensure!(
        meta.len() <= MAX_UPLOAD_BYTES,
        "{} is {} bytes; the limit is {} bytes",
        req.path,
        meta.len(),
        MAX_UPLOAD_BYTES
    );
    let mime = mime_guess::from_path(path)
        .first_or_octet_stream()
        .essence_str()
        .to_string();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("upload")
        .to_string();
    let bytes = tokio::fs::read(path).await?;
    let input = json!({
        "file_name": file_name,
        "mime_type": mime,
        "kind": req.kind,
        "size": bytes.len(),
        "base64": BASE64.encode(&bytes),
    });
    let quiet: ProgressCallback = Arc::new(|_| {});
    let out = run_job(client, "upload", input, UPLOAD_TIMEOUT, &quiet).await?;
    Ok(out.result)
}
