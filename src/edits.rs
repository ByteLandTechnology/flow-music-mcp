// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Extend, replace, cover, and stem separation jobs.
//!
//! The browser runtime builds the edit (a recipe or a song plan, as the page does for the
//! selected model) and waits for the new clips. This module gives the tool parameters to the
//! runtime and downloads the finished files.

use anyhow::Result;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::client::MusicClient;
use crate::db::MusicDb;
use crate::jobs::{JOB_TIMEOUT, run_and_finish};
use crate::queue::{JobResult, ProgressCallback};

/// One time region of a clip in seconds.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Region {
    /// Start time in seconds.
    pub(crate) start_s: f64,
    /// End time in seconds.
    pub(crate) end_s: f64,
}

/// Operation of `music_edit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EditAction {
    /// Makes the song longer.
    Extend,
    /// Makes one or more regions of the song again.
    Replace,
    /// Makes a cover of the song.
    Cover,
}

impl EditAction {
    /// Returns the value of the action in the tool input.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Extend => "extend",
            Self::Replace => "replace",
            Self::Cover => "cover",
        }
    }
}

/// Parameters for `music_edit`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct EditParams {
    /// Edit operation.
    pub(crate) action: EditAction,
    /// Source clip ID.
    pub(crate) clip_id: String,
    /// Instruction for the edit, for example "add a guitar solo". Default: a generic instruction for the action.
    pub(crate) instruction: Option<String>,
    /// Seconds of new audio for "extend" (default 30).
    pub(crate) extend_s: Option<f64>,
    /// Start point in seconds for "extend". Default: the end of the clip.
    pub(crate) extend_from_s: Option<f64>,
    /// Regions to rewrite for "replace".
    pub(crate) regions: Option<Vec<Region>>,
    /// Similarity to the source for "cover", from 0 to 1 (default 0.5).
    pub(crate) strength: Option<f64>,
    /// Seed for repeatable results.
    pub(crate) seed: Option<i64>,
    /// Title of the new clip. Default: the source title followed by the action in parentheses.
    pub(crate) title: Option<String>,
    /// Session ID for the edit. Default: the session of the source clip.
    pub(crate) session_id: Option<String>,
    /// Download the finished audio (default true).
    pub(crate) download: Option<bool>,
    /// Download format: "m4a" (default), "wav", or "mp3".
    pub(crate) format: Option<String>,
    /// Model name from the model selector of the site, for example "Lyria 4". Default: the default model of the site.
    pub(crate) model: Option<String>,
}

/// Parameters for `music_stems`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct StemsParams {
    /// Source clip ID.
    pub(crate) clip_id: String,
    /// Session ID for the job. Default: the session of the source clip.
    pub(crate) session_id: Option<String>,
    /// Download the four stems: vocals, drums, bass, and other (default true).
    pub(crate) download: Option<bool>,
    /// Download format: "m4a" (default), "wav", or "mp3".
    pub(crate) format: Option<String>,
}

/// Runs a `music_edit` job.
pub(crate) async fn run_edit(
    client: &MusicClient,
    db: &MusicDb,
    req: EditParams,
    progress: ProgressCallback,
) -> Result<JobResult> {
    let input = serde_json::to_value(&req)?;
    run_and_finish(client, db, "edit", input, JOB_TIMEOUT, progress).await
}

/// Runs a `music_stems` job.
pub(crate) async fn run_stems(
    client: &MusicClient,
    db: &MusicDb,
    req: StemsParams,
    progress: ProgressCallback,
) -> Result<JobResult> {
    let input = serde_json::to_value(&req)?;
    run_and_finish(client, db, "stems", input, JOB_TIMEOUT, progress).await
}
