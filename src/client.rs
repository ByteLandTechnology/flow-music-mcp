// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Typed access to the Google Flow Music internal API through the page runtime.
//!
//! Every request runs inside the headless page with the session of the page. When the
//! access token expired, the client reloads the page once so that the page client
//! refreshes the token, and then sends the request again.

use anyhow::{Context, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

use crate::engine::ChromeEngine;

/// Error text for requests without a Google Flow Music session.
const NOT_SIGNED_IN: &str =
    "Not signed in to Google Flow Music. Run music_login with action \"login\" first.";

/// Maximum number of characters of an error body in an error message.
const ERROR_EXCERPT_CHARS: usize = 600;

/// One server-sent event from a job stream.
#[derive(Debug, Clone)]
pub(crate) struct StreamEvent {
    /// Event name, for example "message", "part", "final", or "error".
    pub(crate) event: String,
    /// Parsed JSON data of the event.
    pub(crate) data: Value,
}

/// Result of one bounded read of a job stream.
#[derive(Debug, Clone)]
pub(crate) struct StreamChunk {
    /// Events received during this read.
    pub(crate) events: Vec<StreamEvent>,
    /// Identifier of the last received event, for the next read.
    pub(crate) last_id: String,
    /// True when the stream finished.
    pub(crate) done: bool,
}

/// Maximum number of bytes in one chunk that the page runtime returns.
///
/// One CDP reply above 16 MiB closes the connection, so the page returns a file in chunks.
const BINARY_CHUNK_BYTES: usize = 262_144;

/// Maximum size of one file that `fetch_binary_to` saves.
const BINARY_BYTE_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

/// Headers and size of a binary response that `fetch_binary_to` saved to a file.
#[derive(Debug, Clone)]
pub(crate) struct BinaryResponse {
    /// Value of the `Content-Type` header.
    pub(crate) content_type: Option<String>,
    /// Value of the `Content-Disposition` header.
    pub(crate) disposition: Option<String>,
    /// Number of bytes written.
    pub(crate) size: u64,
}

/// Client for the Google Flow Music internal API.
#[derive(Clone)]
pub(crate) struct MusicClient {
    /// Browser engine that runs the page runtime.
    engine: Arc<ChromeEngine>,
}

/// Rejects an API path that could leave its fixed route.
///
/// Tools put caller IDs into paths. The path part may hold only ASCII letters, digits,
/// `-`, `_`, and `/`, with no empty segment. The query part may hold only ASCII letters,
/// digits, `-`, `_`, `.`, `=`, and `&`. Thus `..`, `#`, `%`, and a second `?` never reach
/// the browser, and an ID cannot select another endpoint.
fn check_api_path(path: &str) -> Result<()> {
    let (route, query) = path.split_once('?').unwrap_or((path, ""));
    let route_ok = route.starts_with('/')
        && route[1..].split('/').all(|seg| {
            !seg.is_empty()
                && seg
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        });
    let query_ok = query
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'=' | b'&'));
    anyhow::ensure!(
        route_ok && query_ok,
        "Invalid ID or API path '{}'. IDs may hold only letters, digits, '-', and '_'.",
        path
    );
    Ok(())
}

/// Returns the non-empty string at JSON `pointer` in `value`.
pub(crate) fn str_at(value: &Value, pointer: &str) -> Option<String> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Returns the HTTP status that the page runtime reports in `res`, or 0.
fn http_status(res: &Value) -> u64 {
    res.get("status").and_then(Value::as_u64).unwrap_or(0)
}

/// Formats a short error text from an API error body.
fn error_excerpt(body: &Value) -> String {
    let text = body
        .get("message")
        .or_else(|| body.get("detail"))
        .map(|v| match v.as_str() {
            Some(s) => s.to_string(),
            None => v.to_string(),
        })
        .unwrap_or_else(|| match body.as_str() {
            Some(s) => s.to_string(),
            None => body.to_string(),
        });
    text.chars().take(ERROR_EXCERPT_CHARS).collect()
}

impl MusicClient {
    /// Creates a client that uses `engine`.
    pub(crate) fn new(engine: Arc<ChromeEngine>) -> Self {
        Self { engine }
    }

    /// Returns the browser engine of this client.
    pub(crate) fn engine(&self) -> &Arc<ChromeEngine> {
        &self.engine
    }

    /// Calls runtime `method` and retries once after a page reload when the token expired.
    async fn call(&self, method: &str, args: Value, timeout: Duration) -> Result<Value> {
        for attempt in 0..2 {
            self.engine.ensure_app_page().await?;
            let res = self
                .engine
                .call_runtime(method, args.clone(), timeout)
                .await?;
            let status = http_status(&res);
            let error = res.get("error").and_then(Value::as_str).unwrap_or("");
            if error == "signed_out" {
                anyhow::bail!(NOT_SIGNED_IN);
            }
            let expired = error == "token_expired" || status == 401;
            if expired && attempt == 0 {
                self.engine.reload_app_page().await?;
                continue;
            }
            if expired {
                anyhow::bail!(NOT_SIGNED_IN);
            }
            return Ok(res);
        }
        anyhow::bail!(NOT_SIGNED_IN)
    }

    /// Sends `method` to API `path` and returns the JSON body of a successful response.
    pub(crate) async fn api(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
        check_api_path(path)?;
        let args = json!([method, path, body.unwrap_or(Value::Null)]);
        let res = self.call("api", args, Duration::from_secs(60)).await?;
        let status = http_status(&res);
        let body = res.get("body").cloned().unwrap_or(Value::Null);
        if !(200..300).contains(&status) {
            anyhow::bail!(
                "Google Flow Music API {} {} returned HTTP {}: {}",
                method,
                path,
                status,
                error_excerpt(&body)
            );
        }
        Ok(body)
    }

    /// Sends a GET request to API `path`.
    pub(crate) async fn get(&self, path: &str) -> Result<Value> {
        self.api("GET", path, None).await
    }

    /// Sends a POST request with a JSON body to API `path`.
    pub(crate) async fn post(&self, path: &str, body: Value) -> Result<Value> {
        self.api("POST", path, Some(body)).await
    }

    /// Reads the stream of job `job_id` after `last_id` for at most `max_ms` milliseconds.
    pub(crate) async fn read_stream(
        &self,
        job_id: &str,
        last_id: &str,
        max_ms: u64,
        tool_progress: bool,
    ) -> Result<StreamChunk> {
        check_api_path(&format!("/messages/{job_id}/stream"))?;
        let args = json!([job_id, last_id, max_ms, tool_progress]);
        let timeout = Duration::from_millis(max_ms + 30_000);
        let res = self.call("readStream", args, timeout).await?;
        let status = http_status(&res);
        if status >= 400 {
            anyhow::bail!("Job stream {} returned HTTP {}", job_id, status);
        }
        let events = res
            .get("events")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .map(|e| StreamEvent {
                        event: str_at(e, "/event").unwrap_or_else(|| "message".to_string()),
                        data: e.get("data").cloned().unwrap_or(Value::Null),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(StreamChunk {
            events,
            last_id: str_at(&res, "/lastId").unwrap_or_else(|| last_id.to_string()),
            done: res.get("done").and_then(Value::as_bool).unwrap_or(false),
        })
    }

    /// Uploads `bytes` as multipart field `field` to API `path` with extra text `fields`.
    pub(crate) async fn upload(
        &self,
        path: &str,
        field: &str,
        file_name: &str,
        mime_type: &str,
        bytes: &[u8],
        fields: Value,
    ) -> Result<Value> {
        check_api_path(path)?;
        let args = json!([
            path,
            field,
            file_name,
            mime_type,
            BASE64.encode(bytes),
            fields
        ]);
        let res = self.call("upload", args, Duration::from_secs(300)).await?;
        let status = http_status(&res);
        let body = res.get("body").cloned().unwrap_or(Value::Null);
        if !(200..300).contains(&status) {
            anyhow::bail!(
                "Upload to {} returned HTTP {}: {}",
                path,
                status,
                error_excerpt(&body)
            );
        }
        Ok(body)
    }

    /// Downloads the API resource at `path` and writes it to `file` in chunks.
    pub(crate) async fn fetch_binary_to(
        &self,
        path: &str,
        file: &mut tokio::fs::File,
    ) -> Result<BinaryResponse> {
        check_api_path(path)?;
        // One lease for the whole transfer: the page keeps the transfer in the runtime that opened it.
        let _lease = self.engine.runtime_lease().await;
        let info = self
            .call(
                "beginBinaryRead",
                json!([path, BINARY_BYTE_LIMIT]),
                Duration::from_secs(330),
            )
            .await?;
        let status = http_status(&info);
        if !(200..300).contains(&status) {
            anyhow::bail!("Download from {} returned HTTP {}", path, status);
        }
        let id = str_at(&info, "/id").context("The runtime returned no transfer ID")?;
        let written = self.read_binary_chunks(&id, file).await;
        // The page closes a complete or failed transfer. This call releases the others.
        let closed = self
            .engine
            .call_runtime("closeBinaryRead", json!([id]), Duration::from_secs(10))
            .await;
        let size = written?;
        closed?;
        Ok(BinaryResponse {
            content_type: str_at(&info, "/contentType"),
            disposition: str_at(&info, "/contentDisposition"),
            size,
        })
    }

    /// Reads the transfer `id` to its end, writes each chunk to `file`, and returns the size.
    async fn read_binary_chunks(&self, id: &str, file: &mut tokio::fs::File) -> Result<u64> {
        let mut size = 0u64;
        loop {
            let chunk = self
                .engine
                .call_runtime("readBinaryChunk", json!([id]), Duration::from_secs(60))
                .await?;
            let b64 = chunk
                .get("b64")
                .and_then(Value::as_str)
                .context("The runtime returned no chunk")?;
            let bytes = BASE64.decode(b64).context("The chunk is not Base64")?;
            anyhow::ensure!(
                bytes.len() <= BINARY_CHUNK_BYTES,
                "The chunk exceeds the size limit"
            );
            let eof = chunk
                .get("eof")
                .and_then(Value::as_bool)
                .context("The chunk has no end flag")?;
            anyhow::ensure!(
                !bytes.is_empty() || eof,
                "The runtime returned an empty chunk before the end"
            );
            size += bytes.len() as u64;
            anyhow::ensure!(
                size <= BINARY_BYTE_LIMIT,
                "The file exceeds the {BINARY_BYTE_LIMIT} byte limit"
            );
            anyhow::ensure!(
                chunk.get("size").and_then(Value::as_u64) == Some(size),
                "The byte count of the runtime does not match the received data"
            );
            file.write_all(&bytes).await?;
            if eof {
                break;
            }
        }
        file.flush().await?;
        Ok(size)
    }

    /// Computes the UUID version 5 of `name` in `namespace` with the page runtime.
    pub(crate) async fn uuid_v5(&self, name: &str, namespace: &str) -> Result<String> {
        self.engine.ensure_app_page().await?;
        let res = self
            .engine
            .call_runtime("uuidV5", json!([name, namespace]), Duration::from_secs(10))
            .await?;
        res.as_str()
            .map(str::to_string)
            .ok_or_else(|| anyhow::anyhow!("The runtime did not return a UUID"))
    }
}
