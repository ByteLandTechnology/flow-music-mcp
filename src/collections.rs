// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Playlists and Spaces in the Google Flow Music library.
//!
//! The browser runtime sends the requests. This module only gives the tool parameters to the
//! runtime.

use anyhow::Result;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::client::MusicClient;

/// Operation of `music_playlists`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlaylistsAction {
    /// Lists the playlists of the account.
    #[default]
    List,
    /// Lists the favorite playlists.
    Favorites,
    /// Reads one playlist and its songs.
    Get,
    /// Creates a playlist.
    Create,
    /// Changes the name or the description of a playlist.
    #[serde(alias = "rename")]
    Update,
    /// Deletes a playlist.
    Delete,
    /// Adds songs to a playlist.
    Add,
    /// Removes songs from a playlist.
    Remove,
    /// Sets the full order of the songs of a playlist.
    Reorder,
}

/// Parameters for `music_playlists`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct PlaylistsParams {
    /// Playlist operation. The default is `list`.
    #[serde(default, deserialize_with = "crate::mcp::null_as_default")]
    pub(crate) action: PlaylistsAction,
    /// Playlist ID for every action except "list", "favorites", and "create".
    pub(crate) id: Option<String>,
    /// Playlist name for "create" and "update".
    pub(crate) name: Option<String>,
    /// Playlist description for "create" and "update".
    pub(crate) description: Option<String>,
    /// Clip IDs for "add" and "remove", or the full new order for "reorder".
    pub(crate) clip_ids: Option<Vec<String>>,
    /// Maximum number of playlists for "list" (default 20, max 100).
    pub(crate) limit: Option<u32>,
    /// Number of playlists to skip for "list" (default 0).
    pub(crate) offset: Option<u32>,
}

/// Operation of `music_spaces`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SpacesAction {
    /// Lists the Spaces of the account.
    #[default]
    List,
    /// Reads one Space.
    Get,
    /// Changes the privacy of a Space.
    Privacy,
    /// Deletes a Space.
    Delete,
}

/// Parameters for `music_spaces`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SpacesParams {
    /// Space operation. The default is `list`. Create a Space with music_chat.
    #[serde(default, deserialize_with = "crate::mcp::null_as_default")]
    pub(crate) action: SpacesAction,
    /// Space version ID (the "id" field of "list") for "get", "privacy", and "delete".
    pub(crate) id: Option<String>,
    /// New privacy for "privacy": "public", "unlisted", or "private".
    pub(crate) privacy: Option<String>,
    /// Include the source files of each Space (default false).
    pub(crate) include_files: Option<bool>,
    /// Maximum number of Spaces for "list" (default 20, max 100).
    pub(crate) limit: Option<u32>,
    /// Number of Spaces to skip for "list" (default 0).
    pub(crate) offset: Option<u32>,
}

/// Runs a `music_playlists` action.
pub(crate) async fn playlists(client: &MusicClient, req: PlaylistsParams) -> Result<Value> {
    client.query("playlists", serde_json::to_value(&req)?).await
}

/// Runs a `music_spaces` action.
pub(crate) async fn spaces(client: &MusicClient, req: SpacesParams) -> Result<Value> {
    client.query("spaces", serde_json::to_value(&req)?).await
}
