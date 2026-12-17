// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Song generation and lyrics jobs.
//!
//! The page builds the `audio__create_song` arguments from the compose form. This
//! module builds the same arguments: BPM goes into the sound prompt, the length goes
//! into the lyrics as an `[End - m:ss]` marker, and the lyrics identifier is the
//! UUID version 5 of the lyrics text. The model treats lyrics, BPM, and length as
//! guidance, thus the result can differ from the request.
//!
//! When the selected model uses song plans, the page sends the sound prompt, the BPM,
//! and the length as one user intent, and the lyrics as text. This module does the same
//! through [`crate::song_plan`].

use anyhow::Result;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use crate::client::MusicClient;
use crate::db::MusicDb;
use crate::download::{audio_format, download_clips};
use crate::producer::{
    ToolRequest, clip_ids_in, clip_summary, run_tool, selected_model, uses_song_plan,
    wait_clips_ready,
};
use crate::queue::{JobEvent, JobResult, ProgressCallback};
use crate::song_plan::{FULL_PROMPT_STRENGTH, PlanArgs, SongPlan, plan_summary, run_song_plan};

/// Namespace UUID that the page uses for lyrics identifiers.
const LYRICS_NAMESPACE: &str = "b8f9e3a1-7c2d-4f5e-9a8b-1c3d5e7f9a2b";

/// Lyrics text that marks an instrumental song.
const INSTRUMENTAL: &str = "[Instrumental]";

/// Maximum time for created clips to finish rendering.
pub(crate) const RENDER_TIMEOUT: Duration = Duration::from_secs(900);

/// Maximum number of lyrics texts in [`LYRICS_TEXTS`].
const LYRICS_TEXTS_LIMIT: usize = 200;

/// Lyrics texts from `music_lyrics` jobs of this process, keyed by lyrics ID.
///
/// A song plan needs the lyrics text. A `lyrics_id` from `music_lyrics` gives the text
/// through this map.
static LYRICS_TEXTS: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

/// Keeps the lyrics text of `lyrics_id` for later song plans.
fn remember_lyrics(lyrics_id: &str, text: &str) {
    if let Ok(mut texts) = LYRICS_TEXTS.lock() {
        if texts.len() >= LYRICS_TEXTS_LIMIT && !texts.contains_key(lyrics_id) {
            texts.pop_first();
        }
        texts.insert(lyrics_id.to_string(), text.to_string());
    }
}

/// Returns the lyrics text of `lyrics_id` from an earlier `music_lyrics` job of this process.
fn known_lyrics(lyrics_id: &str) -> Option<String> {
    LYRICS_TEXTS
        .lock()
        .ok()
        .and_then(|texts| texts.get(lyrics_id).cloned())
}

/// Parameters for `music_generate`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct GenerateParams {
    /// Sound description: genre, instruments, mood, and vocal style.
    pub(crate) prompt: String,
    /// Lyrics text. The model uses the lyrics as guidance and can change them. Omit for model-written lyrics.
    pub(crate) lyrics: Option<String>,
    /// Lyrics ID from `music_lyrics`. When set, the tool ignores `lyrics` and `length_s`.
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

/// Arguments for `audio__create_song` and the lyrics map for the client context.
struct CreateSongArgs {
    /// Tool arguments.
    args: Value,
    /// Lyrics text keyed by lyrics ID.
    lyrics_map: Map<String, Value>,
}

/// Formats `seconds` as `m:ss`.
fn format_length(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Builds the `audio__create_song` arguments in the same way as the compose form of the page.
async fn build_create_args(client: &MusicClient, req: &GenerateParams) -> Result<CreateSongArgs> {
    let instrumental = req.instrumental.unwrap_or(false);
    let user_lyrics = req.lyrics.as_deref().map(str::trim).unwrap_or("");
    let mut lyrics = if instrumental {
        INSTRUMENTAL.to_string()
    } else {
        user_lyrics.to_string()
    };
    if let Some(len) = req.length_s.filter(|l| *l > 0) {
        let marker = format!("[End - {}]", format_length(len));
        lyrics = if lyrics.is_empty() {
            marker
        } else {
            format!("{lyrics}\n{marker}")
        };
    }
    let mut sound = req.prompt.trim().to_string();
    if let Some(bpm) = req.bpm.filter(|b| *b > 0) {
        sound = if sound.is_empty() {
            format!("{bpm} bpm")
        } else {
            format!("{sound}, {bpm} bpm")
        };
    }
    anyhow::ensure!(
        !sound.is_empty() || !lyrics.is_empty(),
        "Give a sound prompt or lyrics"
    );
    let mut lyrics_map = Map::new();
    let given_id = req
        .lyrics_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !instrumental);
    let lyrics_id = if let Some(id) = given_id {
        id.to_string()
    } else if lyrics.is_empty() || lyrics == INSTRUMENTAL {
        String::new()
    } else {
        let id = client.uuid_v5(&lyrics, LYRICS_NAMESPACE).await?;
        lyrics_map.insert(id.clone(), json!(lyrics));
        id
    };
    Ok(CreateSongArgs {
        args: json!({
            "sound_prompt": sound,
            "lyrics_id": lyrics_id,
            "title": req.title.as_deref().filter(|t| !t.trim().is_empty()).unwrap_or("Untitled"),
            "seed": req.seed,
            "image_id": req.image_id,
        }),
        lyrics_map,
    })
}

/// Waits for `clip_ids`, downloads them when asked, and builds the job result.
pub(crate) async fn finish_clips(
    client: &MusicClient,
    db: &MusicDb,
    clip_ids: Vec<String>,
    download: bool,
    format: Option<&str>,
    extra: Value,
    progress: &ProgressCallback,
) -> Result<JobResult> {
    anyhow::ensure!(!clip_ids.is_empty(), "The tool returned no clip IDs");
    let clips = wait_clips_ready(client, &clip_ids, RENDER_TIMEOUT, progress).await?;
    let mut result = JobResult {
        created: clip_ids,
        ..JobResult::default()
    };
    let mut payload = json!({
        "clips": clips.iter().map(clip_summary).collect::<Vec<_>>(),
    });
    let mut download_errors = Vec::new();
    if download {
        match audio_format(format) {
            Ok(fmt) => {
                progress(JobEvent::Progress(format!("downloading {fmt}")));
                let batch = download_clips(client, db, &clips, fmt).await;
                download_errors = batch.errors;
                result.files = batch.files;
                result.resources = batch.resources;
            }
            Err(e) => download_errors.push(format!("{e:#}")),
        }
    }
    if !download_errors.is_empty() {
        progress(JobEvent::Progress(format!(
            "completed with download error(s): {}",
            download_errors.join(" | ")
        )));
    }
    if let (Some(dst), Some(src)) = (payload.as_object_mut(), extra.as_object()) {
        if !download_errors.is_empty() {
            dst.insert("download_errors".to_string(), json!(download_errors));
        }
        for (k, v) in src {
            dst.insert(k.clone(), v.clone());
        }
    }
    result.result = Some(payload);
    Ok(result)
}

/// Builds the song plan for a new song in the same way as the compose form of the page.
///
/// The sound prompt, the BPM, the length, and the instrumental mark go into one user intent.
/// The lyrics go into the plan as text. A `lyrics_id` needs a lyrics text from an earlier
/// `music_lyrics` job of this process.
fn build_create_plan(req: &GenerateParams) -> Result<SongPlan> {
    let instrumental = req.instrumental.unwrap_or(false);
    let given_id = req
        .lyrics_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty());
    let lyrics = match given_id {
        Some(_) if instrumental => String::new(),
        Some(id) => known_lyrics(id).ok_or_else(|| {
            anyhow::anyhow!(
                "The model writes a song plan from lyrics text, and this process has no text for lyrics ID {id}; give the lyrics text in 'lyrics'"
            )
        })?,
        None => req.lyrics.clone().unwrap_or_default(),
    };
    let has_lyrics = !instrumental && !lyrics.trim().is_empty();
    let parts = [
        req.prompt.trim().to_string(),
        req.bpm
            .filter(|b| *b > 0)
            .map(|b| format!("{b} bpm"))
            .unwrap_or_default(),
        req.length_s
            .filter(|l| *l > 0)
            .map(|l| format!("length {}", format_length(l)))
            .unwrap_or_default(),
        if instrumental {
            "instrumental, no vocals".to_string()
        } else {
            String::new()
        },
    ];
    let mut intent = parts
        .iter()
        .filter(|p| !p.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if intent.is_empty() {
        intent = if has_lyrics {
            "A song with these lyrics"
        } else {
            "A new song"
        }
        .to_string();
    }
    let plan_args = PlanArgs {
        user_intent: &intent,
        reference_clip_ids: &[],
        region_edits: Vec::new(),
        lyrics: has_lyrics.then_some(lyrics.as_str()),
        title: req.title.as_deref(),
    }
    .to_value();
    Ok(SongPlan {
        plan_args,
        prompt_strength: FULL_PROMPT_STRENGTH,
        seed: req.seed,
        instruction: None,
        image_id: req.image_id.clone(),
    })
}

/// Runs a `music_generate` job.
pub(crate) async fn run_generate(
    client: &MusicClient,
    db: &MusicDb,
    req: GenerateParams,
    progress: ProgressCallback,
) -> Result<JobResult> {
    let model = selected_model(client, req.model.as_deref()).await?;
    if uses_song_plan(&model) {
        let plan = build_create_plan(&req)?;
        let outcome =
            run_song_plan(client, plan, &model, req.session_id.as_deref(), &progress).await?;
        return finish_clips(
            client,
            db,
            clip_ids_in(&[&outcome.content]),
            req.download.unwrap_or(true),
            req.format.as_deref(),
            json!({
                "session_id": outcome.conversation_id,
                "model": model,
                "song_plan_id": outcome.song_plan_id,
                "song_plan": plan_summary(&outcome.plan),
            }),
            &progress,
        )
        .await;
    }
    let built = build_create_args(client, &req).await?;
    let outcome = run_tool(
        client,
        ToolRequest {
            lyrics_map: built.lyrics_map,
            model: Some(&model),
            ..ToolRequest::new("audio__create_song", built.args, req.session_id.as_deref())
        },
        &progress,
    )
    .await?;
    let ids = clip_ids_in(&[&outcome.content]);
    finish_clips(
        client,
        db,
        ids,
        req.download.unwrap_or(true),
        req.format.as_deref(),
        json!({ "session_id": outcome.conversation_id, "model": model }),
        &progress,
    )
    .await
}

/// Runs a `music_lyrics` job.
pub(crate) async fn run_lyrics(
    client: &MusicClient,
    req: LyricsParams,
    progress: ProgressCallback,
) -> Result<JobResult> {
    let mut conversation = req.session_id.clone();
    let content = match req.action {
        LyricsAction::Write => {
            let out = run_tool(
                client,
                ToolRequest::new(
                    "lyrics__create",
                    json!({ "prompt": req.prompt }),
                    conversation.as_deref(),
                ),
                &progress,
            )
            .await?;
            conversation = out.conversation_id.or(conversation);
            out.content
        }
        LyricsAction::Edit => {
            let lyrics_id = match (req.lyrics_id.clone(), req.lyrics.as_deref()) {
                (Some(id), _) => id,
                (None, Some(text)) => {
                    let reg = run_tool(
                        client,
                        ToolRequest::new(
                            "lyrics__register",
                            json!({ "lyrics": text }),
                            conversation.as_deref(),
                        ),
                        &progress,
                    )
                    .await?;
                    conversation = reg.conversation_id.or(conversation);
                    reg.content
                        .get("lyrics_id")
                        .and_then(Value::as_str)
                        .ok_or_else(|| anyhow::anyhow!("Lyrics registration returned no ID"))?
                        .to_string()
                }
                (None, None) => anyhow::bail!("Action \"edit\" needs 'lyrics' or 'lyrics_id'"),
            };
            let out = run_tool(
                client,
                ToolRequest::new(
                    "lyrics__edit",
                    json!({ "lyrics_id": lyrics_id, "prompt": req.prompt }),
                    conversation.as_deref(),
                ),
                &progress,
            )
            .await?;
            conversation = out.conversation_id.or(conversation);
            out.content
        }
    };
    let lyrics_id = content
        .get("lyrics_id")
        .and_then(Value::as_str)
        .map(str::to_string);
    if let (Some(id), Some(text)) = (
        lyrics_id.as_deref(),
        content.get("lyrics").and_then(Value::as_str),
    ) {
        remember_lyrics(id, text);
    }
    Ok(JobResult {
        created: lyrics_id.into_iter().collect(),
        result: Some(json!({
            "title": content.get("title"),
            "lyrics": content.get("lyrics"),
            "sound_prompt": content.get("sound_prompt"),
            "lyrics_id": content.get("lyrics_id"),
            "session_id": conversation,
        })),
        ..JobResult::default()
    })
}
