// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Song generation and lyrics jobs.
//!
//! The browser runtime builds the Producer requests in the same way as the compose form of the
//! page, selects the model, and waits for the clips. This module gives the tool parameters to
//! the runtime and downloads the finished files.

use anyhow::Result;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::client::MusicClient;
use crate::db::MusicDb;
use crate::jobs::{JOB_TIMEOUT, run_and_finish};
use crate::queue::{JobResult, ProgressCallback};

/// Parameters for `music_generate`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct GenerateParams {
    /// Sound description: genre, instruments, mood, and vocal style.
    pub(crate) prompt: String,
    /// Lyrics text. The model uses the lyrics as guidance and can change them. Omit for model-written lyrics.
    pub(crate) lyrics: Option<String>,
    /// Lyrics ID from `music_lyrics`. When set, the tool ignores `lyrics`. Models other than
    /// "Lyria 4" also ignore `length_s`.
    pub(crate) lyrics_id: Option<String>,
    /// Make an instrumental song without vocals (default false).
    pub(crate) instrumental: Option<bool>,
    /// Tempo hint in beats per minute. The value goes into the sound prompt.
    pub(crate) bpm: Option<u32>,
    /// Length hint in seconds. The model can make a different length.
    pub(crate) length_s: Option<u32>,
    /// Song title (default "Untitled").
    pub(crate) title: Option<String>,
    /// Seed for repeatable results.
    pub(crate) seed: Option<i64>,
    /// Image ID from `music_upload` to use as the prompt image.
    pub(crate) image_id: Option<String>,
    /// Existing session ID. Omit to create a new session.
    pub(crate) session_id: Option<String>,
    /// Download the finished audio (default true).
    pub(crate) download: Option<bool>,
    /// Download format: "m4a" (default), "wav", or "mp3".
    pub(crate) format: Option<String>,
    /// Model name from the model selector of the site, for example "Lyria 4". Default: the default model of the site.
    pub(crate) model: Option<String>,
}

/// Operation of `music_lyrics`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LyricsAction {
    /// Makes new lyrics from `prompt`.
    #[default]
    #[serde(alias = "create")]
    Write,
    /// Changes `lyrics` or `lyrics_id` with `prompt`.
    Edit,
}

/// Parameters for `music_lyrics`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct LyricsParams {
    /// Lyrics operation. The default is `write`.
    #[serde(default, deserialize_with = "crate::mcp::null_as_default")]
    pub(crate) action: LyricsAction,
    /// Instruction for the lyrics writer.
    pub(crate) prompt: String,
    /// Existing lyrics text to edit for "edit".
    pub(crate) lyrics: Option<String>,
    /// Existing lyrics ID to edit for "edit".
    pub(crate) lyrics_id: Option<String>,
    /// Existing session ID. Omit to create a new session.
    pub(crate) session_id: Option<String>,
}

/// Runs a `music_generate` job.
pub(crate) async fn run_generate(
    client: &MusicClient,
    db: &MusicDb,
    req: GenerateParams,
    progress: ProgressCallback,
) -> Result<JobResult> {
    let input = serde_json::to_value(&req)?;
    run_and_finish(client, db, "generate", input, JOB_TIMEOUT, progress).await
}

/// Runs a `music_lyrics` job.
pub(crate) async fn run_lyrics(
    client: &MusicClient,
    db: &MusicDb,
    req: LyricsParams,
    progress: ProgressCallback,
) -> Result<JobResult> {
    let input = serde_json::to_value(&req)?;
    run_and_finish(client, db, "lyrics", input, JOB_TIMEOUT, progress).await
}
