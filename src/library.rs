// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Songs (clips) and sessions (conversations) in the Google Flow Music library.
//!
//! The browser runtime sends the requests and gives compact records. This module only gives the
//! tool parameters to the runtime.

use anyhow::Result;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::client::MusicClient;

/// Operation of `music_songs`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SongsAction {
    /// Lists the songs of the account.
    #[default]
    List,
    /// Lists the favorite songs.
    Favorites,
    /// Reads songs by ID.
    Get,
    /// Changes the title of a song.
    Rename,
    /// Changes the privacy of a song.
    Privacy,
    /// Deletes songs.
    Delete,
}

/// Parameters for `music_songs`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SongsParams {
    /// Song operation. The default is `list`.
    #[serde(default, deserialize_with = "crate::mcp::null_as_default")]
    pub(crate) action: SongsAction,
    /// Clip IDs for "get" and "delete", or one clip ID for "rename" and "privacy".
    pub(crate) ids: Option<Vec<String>>,
    /// New title for "rename".
    pub(crate) title: Option<String>,
    /// New privacy for "privacy": "public", "unlisted", or "private".
    pub(crate) privacy: Option<String>,
    /// Include disliked songs for "list" (default false).
    pub(crate) include_disliked: Option<bool>,
    /// Maximum number of songs for "list" and "favorites" (default 20, max 100).
    pub(crate) limit: Option<u32>,
    /// Number of songs to skip for "list" and "favorites" (default 0).
    pub(crate) offset: Option<u32>,
}

/// Operation of `music_sessions`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SessionsAction {
    /// Lists the sessions of the account.
    #[default]
    List,
    /// Reads one session and its messages.
    Get,
    /// Creates a session.
    Create,
    /// Changes the title of a session.
    Rename,
    /// Stops the active reply of a session.
    Stop,
    /// Deletes a session.
    Delete,
}

/// Parameters for `music_sessions`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SessionsParams {
    /// Session operation. The default is `list`.
    #[serde(default, deserialize_with = "crate::mcp::null_as_default")]
    pub(crate) action: SessionsAction,
    /// Session ID for "get", "rename", "stop", and "delete".
    pub(crate) id: Option<String>,
    /// New title for "rename".
    pub(crate) title: Option<String>,
    /// Maximum number of sessions for "list" (default 30, max 100).
    pub(crate) limit: Option<u32>,
    /// Number of sessions to skip for "list" (default 0).
    pub(crate) offset: Option<u32>,
    /// Also delete the songs of the session for "delete" (default false).
    pub(crate) delete_songs: Option<bool>,
    /// Also delete the Spaces of the session for "delete" (default false).
    pub(crate) delete_spaces: Option<bool>,
    /// Also delete the music videos of the session for "delete" (default false).
    pub(crate) delete_videos: Option<bool>,
}

/// Runs a `music_songs` action.
pub(crate) async fn songs(client: &MusicClient, req: SongsParams) -> Result<Value> {
    client.query("songs", serde_json::to_value(&req)?).await
}

/// Runs a `music_sessions` action.
pub(crate) async fn sessions(client: &MusicClient, req: SessionsParams) -> Result<Value> {
    client.query("sessions", serde_json::to_value(&req)?).await
}
