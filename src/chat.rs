// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Chat messages to the Producer agent and music video jobs.
//!
//! The Producer agent selects and runs tools by itself, thus a chat message can spend credits.
//! The browser runtime sends the requests and waits for the reply, the clips, and the videos.
//! This module gives the tool parameters to the runtime and downloads the finished files.

use anyhow::Result;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

use crate::client::MusicClient;
use crate::db::MusicDb;
use crate::jobs::{JOB_TIMEOUT, run_and_finish};
use crate::queue::{JobResult, ProgressCallback};

/// Default maximum time for one Producer reply in seconds.
const DEFAULT_CHAT_TIMEOUT_S: u64 = 900;

/// Time after the Producer reply for the clips of the reply to render.
const CHAT_RENDER_TIME: Duration = Duration::from_secs(15 * 60);

/// Parameters for `music_chat`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct ChatParams {
    /// Message to the Producer agent.
    pub(crate) message: String,
    /// Existing session ID. Omit to create a new session.
    pub(crate) session_id: Option<String>,
    /// Maximum wait for the reply in seconds (default 900, range 30 to 3600).
    pub(crate) timeout_secs: Option<u64>,
    /// Download the audio of new clips that the reply creates (default true).
    pub(crate) download: Option<bool>,
    /// Download format: "m4a" (default), "wav", or "mp3".
    pub(crate) format: Option<String>,
}

/// Operation of `music_video`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum VideoAction {
    /// Lists the music videos of the account.
    #[default]
    List,
    /// Reads one music video.
    Get,
    /// Reads the render status of one music video.
    Status,
    /// Deletes one music video.
    Delete,
    /// Queues a job that makes a music video. This spends credits.
    Create,
}

/// Parameters for `music_video`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct VideoParams {
    /// Video operation. The default is `list`. `create` is queued and spends credits.
    #[serde(default, deserialize_with = "crate::mcp::null_as_default")]
    pub(crate) action: VideoAction,
    /// Music video ID for "get", "status", and "delete".
    pub(crate) id: Option<String>,
    /// Song clip ID for "create".
    pub(crate) clip_id: Option<String>,
    /// Video type for "create": "music" (default, a custom music video that spends credits) or "social" (a short vertical clip).
    pub(crate) kind: Option<String>,
    /// Video length in seconds (default 15 for "social", 30 for "music"). A "music" video costs about 12.5 credits per second.
    pub(crate) length_s: Option<u32>,
    /// Start point in the song in seconds for a "music" video (default 0).
    pub(crate) start_s: Option<f64>,
    /// Aspect ratio of a "music" video: "9:16" (default) or "16:9".
    pub(crate) aspect_ratio: Option<String>,
    /// Show the lyrics on screen in a "music" video (default false).
    pub(crate) show_lyrics: Option<bool>,
    /// Visual direction for a "music" video, for example the scene and the style.
    pub(crate) instructions: Option<String>,
    /// Style reference image URL for a "music" video, for example the image_url from music_upload.
    pub(crate) style_image_url: Option<String>,
    /// Existing session ID for "create". Omit to create a new session.
    pub(crate) session_id: Option<String>,
    /// Wait for the video to render and download it (default true).
    pub(crate) download: Option<bool>,
    /// Maximum number of videos for "list" (default 20).
    pub(crate) limit: Option<u32>,
    /// Number of videos to skip for "list" (default 0).
    pub(crate) offset: Option<u32>,
}

/// Runs a `music_chat` job.
///
/// `timeout_secs` limits the wait for the reply. The clips of the reply can then render for
/// [`CHAT_RENDER_TIME`].
pub(crate) async fn run_chat_job(
    client: &MusicClient,
    db: &MusicDb,
    req: ChatParams,
    progress: ProgressCallback,
) -> Result<JobResult> {
    let reply = Duration::from_secs(
        req.timeout_secs
            .unwrap_or(DEFAULT_CHAT_TIMEOUT_S)
            .clamp(30, 3600),
    );
    let input = serde_json::to_value(&req)?;
    run_and_finish(
        client,
        db,
        "chat",
        input,
        reply + CHAT_RENDER_TIME,
        progress,
    )
    .await
}

/// Runs a `music_video` "create" job.
pub(crate) async fn run_video_job(
    client: &MusicClient,
    db: &MusicDb,
    req: VideoParams,
    progress: ProgressCallback,
) -> Result<JobResult> {
    let input = serde_json::to_value(&req)?;
    run_and_finish(client, db, "video_create", input, JOB_TIMEOUT, progress).await
}

/// Runs the immediate `music_video` actions: "list", "get", "status", and "delete".
pub(crate) async fn video_library(client: &MusicClient, req: &VideoParams) -> Result<Value> {
    anyhow::ensure!(
        req.action != VideoAction::Create,
        "Action \"create\" operates as a queued job"
    );
    client.query("videos", serde_json::to_value(req)?).await
}
