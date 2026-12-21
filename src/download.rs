// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Media downloads into `<home>/downloads` and SQLite indexing.
//!
//! The browser runtime finds the files of a clip or a video. Files with a public HTTPS URL
//! stream directly to the server. Files that need the session (for example MP3
//! conversions) come through the page runtime in chunks.

use anyhow::{Context, Result};
use std::path::Path;
use std::sync::OnceLock;
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::time::Duration;

use crate::client::{MusicClient, str_at};
use crate::config::downloads_dir;
use crate::db::{DownloadRecord, MusicDb, NewDownloadRecord};
use crate::media_files::{
    MediaKind, disambiguate_dest, natural_filename, resolve_stored_path, validate_downloaded_file,
};
use crate::platform::{create_private_dir_all, open_private_file};

/// Location of the bytes of one download.
#[derive(Debug, Clone)]
pub(crate) enum DownloadSource {
    /// Public HTTPS URL that needs no session.
    PublicUrl(String),
    /// Internal API path that needs the session of the page.
    Api(String),
}

/// One file to download and index.
#[derive(Debug, Clone)]
pub(crate) struct DownloadTarget {
    /// Google Flow Music clip or video ID.
    pub(crate) id: String,
    /// Display name, for example the song title.
    pub(crate) name: String,
    /// Index kind: `"audio"`, `"stem"`, `"video"`, or `"image"`.
    pub(crate) kind: String,
    /// Media family that the file must contain.
    pub(crate) media: MediaKind,
    /// Sound prompt or other prompt text, if known.
    pub(crate) prompt: Option<String>,
    /// Session (conversation) ID, if known.
    pub(crate) session_id: Option<String>,
    /// Session title, if known.
    pub(crate) session_title: Option<String>,
    /// Creation time of the clip, if known.
    pub(crate) created_at: Option<String>,
    /// Location of the bytes.
    pub(crate) source: DownloadSource,
}

/// Header values and size of a staged download.
struct Staged {
    /// Value of the `Content-Type` header.
    content_type: Option<String>,
    /// Value of the `Content-Disposition` header.
    disposition: Option<String>,
    /// Number of bytes written.
    size: u64,
}

/// Returns the shared HTTP client for public media downloads.
fn download_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(30))
            // A limit on the full transfer stops a large file on a slow link. Thus the limit
            // applies to each read: the download fails only when no data arrives.
            .read_timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

/// Returns a header value as an owned string.
fn header_value(resp: &reqwest::Response, name: reqwest::header::HeaderName) -> Option<String> {
    resp.headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
}

/// Streams a public URL to `temp_path`.
async fn stream_public(client: &MusicClient, url: &str, temp_path: &Path) -> Result<Staged> {
    let ua = client.engine().user_agent().await;
    let mut resp = download_client()
        .get(url)
        .header(reqwest::header::USER_AGENT, ua)
        .send()
        .await
        .with_context(|| format!("Request to {url} failed"))?;
    if !resp.status().is_success() {
        anyhow::bail!("{} returned HTTP {}", url, resp.status());
    }
    let content_type = header_value(&resp, reqwest::header::CONTENT_TYPE);
    let disposition = header_value(&resp, reqwest::header::CONTENT_DISPOSITION);
    let file = tokio::fs::File::from_std(open_private_file(temp_path)?);
    let mut writer = BufWriter::new(file);
    let mut size = 0u64;
    while let Some(chunk) = resp.chunk().await? {
        size += chunk.len() as u64;
        writer.write_all(&chunk).await?;
    }
    writer.flush().await?;
    Ok(Staged {
        content_type,
        disposition,
        size,
    })
}

/// Fetches an API resource through the page runtime and writes it to `temp_path`.
async fn fetch_api(client: &MusicClient, path: &str, temp_path: &Path) -> Result<Staged> {
    let mut file = tokio::fs::File::from_std(open_private_file(temp_path)?);
    let res = client.fetch_binary_to(path, &mut file).await?;
    Ok(Staged {
        content_type: res.content_type,
        disposition: res.disposition,
        size: res.size,
    })
}

/// Downloads `target` into `<home>/downloads` and indexes it in SQLite.
pub(crate) async fn download_target(
    client: &MusicClient,
    db: &MusicDb,
    target: DownloadTarget,
) -> Result<DownloadRecord> {
    let raw_dir = downloads_dir();
    create_private_dir_all(&raw_dir)?;
    let stage_dir = std::fs::canonicalize(&raw_dir).unwrap_or(raw_dir);
    let temp_name = format!(
        ".flow-music-mcp-{}.part",
        &uuid::Uuid::new_v4().to_string()[..8]
    );
    let temp_path = stage_dir.join(temp_name);
    let (staged, source_url) = match &target.source {
        DownloadSource::PublicUrl(url) => {
            (stream_public(client, url, &temp_path).await, url.clone())
        }
        DownloadSource::Api(path) => (
            fetch_api(client, path, &temp_path).await,
            format!("{}/__api{}", crate::config::APP_ORIGIN, path),
        ),
    };
    let staged = match staged {
        Ok(s) => s,
        Err(e) => {
            let _ = tokio::fs::remove_file(&temp_path).await;
            return Err(e.context(format!("Failed to download '{}'", target.name)));
        }
    };
    let mime =
        match validate_downloaded_file(&temp_path, staged.content_type.as_deref(), target.media)
            .await
        {
            Ok(m) => m,
            Err(e) => {
                let _ = tokio::fs::remove_file(&temp_path).await;
                return Err(e);
            }
        };
    let filename = natural_filename(
        &target.id,
        target.media,
        &source_url,
        Some(mime.as_str()),
        staged.disposition.as_deref(),
    );
    let dest = disambiguate_dest(db, &stage_dir, &filename, &target.id).await;
    if let Err(e) = tokio::fs::rename(&temp_path, &dest).await {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(e).with_context(|| format!("Failed to save download to {}", dest.display()));
    }
    let file_name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&filename)
        .to_string();
    db.record_download(NewDownloadRecord {
        asset_id: target.id,
        session_id: target.session_id,
        session_title: target.session_title,
        name: target.name,
        kind: target.kind,
        prompt: target.prompt,
        source_url: Some(source_url),
        file_path: resolve_stored_path(&dest),
        file_name,
        mime_type: Some(mime),
        size_bytes: staged.size,
        asset_created_at: target.created_at,
    })
    .await
}

/// Returns the text of the string field `key` of a runtime download item.
fn item_str(item: &serde_json::Value, key: &str) -> Option<String> {
    str_at(item, &format!("/{key}"))
}

/// Builds a download target from one download item of the browser runtime.
///
/// The runtime gives either a public `url` or an internal `api_path`. A public URL must use
/// HTTPS. An API path goes through the page runtime and the path check of [`MusicClient`].
pub(crate) fn item_target(item: &serde_json::Value) -> Result<DownloadTarget> {
    let id = item_str(item, "id").ok_or_else(|| anyhow::anyhow!("A download item has no id"))?;
    let media = match item_str(item, "media").as_deref() {
        Some("audio") => MediaKind::Audio,
        Some("video") => MediaKind::Video,
        Some("image") => MediaKind::Image,
        other => anyhow::bail!("Download item {} has the unknown media {:?}", id, other),
    };
    let kind = match item_str(item, "kind").as_deref() {
        Some(k @ ("audio" | "stem" | "video" | "image")) => k.to_string(),
        other => anyhow::bail!("Download item {} has the unknown kind {:?}", id, other),
    };
    let source = match (item_str(item, "url"), item_str(item, "api_path")) {
        (Some(url), _) => {
            anyhow::ensure!(
                url.starts_with("https://"),
                "Download item {} has a URL that does not use HTTPS",
                id
            );
            DownloadSource::PublicUrl(url)
        }
        (None, Some(path)) => DownloadSource::Api(path),
        (None, None) => anyhow::bail!("Download item {} has no URL", id),
    };
    Ok(DownloadTarget {
        name: item_str(item, "name").unwrap_or_else(|| id.clone()),
        id,
        kind,
        media,
        prompt: item_str(item, "prompt"),
        session_id: item_str(item, "session_id"),
        session_title: None,
        created_at: item_str(item, "created_at"),
        source,
    })
}

/// Returns "1 file" or "N files".
pub(crate) fn item_count(count: usize) -> String {
    if count == 1 {
        "1 file".to_string()
    } else {
        format!("{count} files")
    }
}

/// Files, resource URIs, and error texts of a batch of downloads.
#[derive(Debug, Default)]
pub(crate) struct BatchDownload {
    /// Local file paths of the saved files.
    pub(crate) files: Vec<String>,
    /// MCP resource URIs of the saved files.
    pub(crate) resources: Vec<String>,
    /// Error texts of failed downloads.
    pub(crate) errors: Vec<String>,
}

/// Downloads every runtime download item in `items` and continues after failures.
pub(crate) async fn download_items(
    client: &MusicClient,
    db: &MusicDb,
    items: &[serde_json::Value],
) -> BatchDownload {
    let mut out = BatchDownload::default();
    for item in items {
        let res = match item_target(item) {
            Ok(target) => download_target(client, db, target).await,
            Err(e) => Err(e),
        };
        match res {
            Ok(rec) => {
                out.files.push(rec.file_path);
                out.resources.push(rec.resource_uri);
            }
            Err(e) => out.errors.push(format!("{e:#}")),
        }
    }
    out
}
