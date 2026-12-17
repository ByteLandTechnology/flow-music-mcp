// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Song generation and edits through a song plan.
//!
//! When the selected model is `SONG_PLAN_MODEL`, the page makes and edits songs in two
//! Producer tool calls. `lyria__write_song_plan` writes a song plan from the user intent,
//! the lyrics, the reference clips, and the time regions to change. Then
//! `lyria__generate_song` renders the plan. This module sends the same two tool calls.

use anyhow::Result;
use serde_json::{Map, Value, json};

use crate::client::MusicClient;
use crate::producer::{ToolRequest, run_tool};
use crate::queue::ProgressCallback;

/// Prompt strength that the page sends for a new song, an extend, and a replace.
pub(crate) const FULL_PROMPT_STRENGTH: f64 = 1.0;

/// Arguments of one song plan generation.
pub(crate) struct SongPlan {
    /// Arguments of `lyria__write_song_plan`.
    pub(crate) plan_args: Value,
    /// Prompt strength for `lyria__generate_song`.
    pub(crate) prompt_strength: f64,
    /// Seed for repeatable results.
    pub(crate) seed: Option<i64>,
    /// Edit instruction for `lyria__generate_song`, if any.
    pub(crate) instruction: Option<String>,
    /// Image ID of the prompt image, if any.
    pub(crate) image_id: Option<String>,
}

/// Result of a finished song plan generation.
pub(crate) struct SongPlanOutcome {
    /// Conversation (session) ID that the server used.
    pub(crate) conversation_id: Option<String>,
    /// ID of the song plan.
    pub(crate) song_plan_id: String,
    /// Content of the `lyria__write_song_plan` tool return.
    pub(crate) plan: Value,
    /// Content of the `lyria__generate_song` tool return.
    pub(crate) content: Value,
}

/// Arguments of `lyria__write_song_plan`.
pub(crate) struct PlanArgs<'a> {
    /// Text that tells the planner what the user wants.
    pub(crate) user_intent: &'a str,
    /// Clip IDs of the source songs for an edit. Empty for a new song.
    pub(crate) reference_clip_ids: &'a [&'a str],
    /// Time regions to change, as objects with `start_s` and `end_s`.
    pub(crate) region_edits: Vec<Value>,
    /// Lyrics text, if any.
    pub(crate) lyrics: Option<&'a str>,
    /// Song title, if any.
    pub(crate) title: Option<&'a str>,
}

impl PlanArgs<'_> {
    /// Builds the tool arguments in the same way as the page.
    ///
    /// The page omits `lyrics` and `title` when they are empty.
    pub(crate) fn to_value(&self) -> Value {
        let mut args = Map::new();
        args.insert("user_intent".to_string(), json!(self.user_intent));
        args.insert(
            "reference_clip_ids".to_string(),
            json!(self.reference_clip_ids),
        );
        if let Some(lyrics) = self.lyrics.filter(|l| !l.trim().is_empty()) {
            args.insert("lyrics".to_string(), json!(lyrics));
        }
        args.insert("region_edits".to_string(), json!(self.region_edits));
        if let Some(title) = self.title.map(str::trim).filter(|t| !t.is_empty()) {
            args.insert("title".to_string(), json!(title));
        }
        Value::Object(args)
    }
}

/// Builds the `lyria__generate_song` arguments in the same way as the page.
///
/// The page omits `seed`, `instruction`, and `image_id` when they are empty.
fn generate_args(plan: &SongPlan, song_plan_id: &str) -> Value {
    let mut args = Map::new();
    args.insert("song_plan_id".to_string(), json!(song_plan_id));
    args.insert("prompt_strength".to_string(), json!(plan.prompt_strength));
    if let Some(seed) = plan.seed {
        args.insert("seed".to_string(), json!(seed));
    }
    if let Some(instruction) = plan.instruction.as_deref().filter(|i| !i.is_empty()) {
        args.insert("instruction".to_string(), json!(instruction));
    }
    if let Some(image_id) = plan.image_id.as_deref().filter(|i| !i.is_empty()) {
        args.insert("image_id".to_string(), json!(image_id));
    }
    Value::Object(args)
}

/// Writes a song plan and renders it.
///
/// The second tool call uses the conversation of the first tool call. Both calls name `model`
/// in the client context.
pub(crate) async fn run_song_plan(
    client: &MusicClient,
    plan: SongPlan,
    model: &str,
    conversation_id: Option<&str>,
    progress: &ProgressCallback,
) -> Result<SongPlanOutcome> {
    let written = run_tool(
        client,
        ToolRequest {
            model: Some(model),
            ..ToolRequest::new(
                "lyria__write_song_plan",
                plan.plan_args.clone(),
                conversation_id,
            )
        },
        progress,
    )
    .await?;
    let song_plan_id = written
        .content
        .get("song_plan_id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| {
            anyhow::anyhow!(
                "The song planner returned no song_plan_id: {}",
                written.content
            )
        })?
        .to_string();
    let conversation = written
        .conversation_id
        .clone()
        .or_else(|| conversation_id.map(str::to_string));
    let generated = run_tool(
        client,
        ToolRequest {
            model: Some(model),
            ..ToolRequest::new(
                "lyria__generate_song",
                generate_args(&plan, &song_plan_id),
                conversation.as_deref(),
            )
        },
        progress,
    )
    .await?;
    Ok(SongPlanOutcome {
        conversation_id: generated.conversation_id.or(conversation),
        song_plan_id,
        plan: written.content,
        content: generated.content,
    })
}

/// Returns the parts of a song plan that a user can read: title, lyrics, and sound prompt.
pub(crate) fn plan_summary(plan: &Value) -> Value {
    let mut out = Map::new();
    for key in ["title", "lyrics", "sound_prompt"] {
        if let Some(value) = plan.get(key).filter(|v| !v.is_null()) {
            out.insert(key.to_string(), value.clone());
        }
    }
    Value::Object(out)
}
