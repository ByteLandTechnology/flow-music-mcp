// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Access to the browser runtime that sends the Google Flow Music internal API requests.
//!
//! Every request runs inside the headless page with the session of the page. The runtime knows
//! the API paths, tool names, and response fields. This module only calls the fixed runtime
//! methods. When the access token expired, it reloads the page once so that the page client
//! refreshes the token, and then calls the method again.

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

/// Maximum number of characters of a runtime error text in an error message.
const ERROR_TEXT_CHARS: usize = 1500;

/// Result shape version of the runtime methods of interface 1.1 that this program reads.
pub(crate) const RESULT_SCHEMA: u64 = 1;

/// Time limit of one immediate runtime action.
const QUERY_TIMEOUT: Duration = Duration::from_secs(90);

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

/// Rejects a download path from the runtime that could leave its fixed route.
///
/// The runtime puts caller IDs into download paths. The path part may hold only ASCII letters, digits,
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

/// Fails when a runtime result has a result shape that this program cannot read.
pub(crate) fn check_schema(res: &Value) -> Result<()> {
    let schema = res.get("schema").and_then(Value::as_u64);
    anyhow::ensure!(
        schema == Some(RESULT_SCHEMA),
        "The browser runtime returned result shape {:?}; this flow-music-mcp reads shape {}",
        schema,
        RESULT_SCHEMA
    );
    Ok(())
}

/// Formats the error of a failed runtime result as `code: message`.
pub(crate) fn runtime_error(res: &Value) -> String {
    let code = res
        .get("code")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
        .unwrap_or("runtime_error");
    let message = res
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("The browser runtime gave no message");
    let text: String = message.chars().take(ERROR_TEXT_CHARS).collect();
    format!("{code}: {text}")
}

/// Returns the HTTP status that the page runtime reports in `res`, or 0.
fn http_status(res: &Value) -> u64 {
    res.get("status").and_then(Value::as_u64).unwrap_or(0)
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
    ///
    /// A runtime reports a session problem either with `error` (older methods) or with `code`
    /// (methods of interface 1.1). In both cases the runtime sent no request.
    pub(crate) async fn call(&self, method: &str, args: Value, timeout: Duration) -> Result<Value> {
        for attempt in 0..2 {
            self.engine.ensure_app_page().await?;
            let res = self
                .engine
                .call_runtime(method, args.clone(), timeout)
                .await?;
            let status = http_status(&res);
            let error = res
                .get("error")
                .or_else(|| res.get("code"))
                .and_then(Value::as_str)
                .unwrap_or("");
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

    /// Runs one immediate tool action of the runtime and returns its result.
    ///
    /// `tool` is the tool name without the `music_` prefix. `input` holds the tool parameters.
    pub(crate) async fn query(&self, tool: &str, input: Value) -> Result<Value> {
        let args = json!([{ "schema": RESULT_SCHEMA, "tool": tool, "input": input }]);
        let res = self.call("musicQuery", args, QUERY_TIMEOUT).await?;
        check_schema(&res)?;
        if res.get("ok").and_then(Value::as_bool) == Some(true) {
            return Ok(res.get("result").cloned().unwrap_or(Value::Null));
        }
        anyhow::bail!("{}", runtime_error(&res))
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
}
