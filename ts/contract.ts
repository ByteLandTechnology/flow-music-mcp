// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Contract with the Google Flow Music front end: the internal API routes and the response
// fields that the runtime reads. `musicDoctor` compares them with the live site.

/**
 * Every internal API route that the runtime calls, below the `/__api` base.
 *
 * `{}` marks one ID segment. The list has no query parts. `cargo xtask api-routes` in
 * flow-music-mcp fails when this list and the routes in `ts/` are not equal.
 */
export const API_ROUTES = [
  "/billing/credits",
  "/billing/subscription",
  "/clips",
  "/clips/auth-user",
  "/clips/delete",
  "/clips/favorites",
  "/clips/{}",
  "/conversation",
  "/conversation/create",
  "/conversations",
  "/conversations/{}",
  "/conversations/{}/stop",
  "/download/audio/{}",
  "/image/upload",
  "/messages/{}/stream",
  "/models",
  "/music-video/get/{}",
  "/music-video/{}",
  "/music-video/{}/status",
  "/music-videos/get",
  "/playlists",
  "/playlists/add",
  "/playlists/clips/reorder",
  "/playlists/{}",
  "/playlists/{}/songs",
  "/producer/tool-call",
  "/producer/upload-audio",
  "/producer/upload-audio/{}/upload-check-status",
  "/recipes/create",
  "/space/{}",
  "/spaces/get",
  "/users/me",
  "/users/{}/playlists",
];

/** Route that the internal API does not have. Its status shows how the API answers a missing route. */
export const MISSING_ROUTE = `/flow-music-mcp-doctor/no-such-route`;

/** ID that replaces `{}` in a route probe. No record has this ID. */
export const PLACEHOLDER_ID = "00000000-0000-0000-0000-000000000000";

/** JSON type that a response field must have. */
export type FieldKind = "present" | "text" | "array";

/** One response field that the runtime reads: dotted path (empty for the body) and type. */
export type Field = [string, FieldKind];

/** Read-only list requests that `doctor` sends with the session. `{uid}` is the user ID. */
export const FIELD_PROBES: { path: string; fields: Field[] }[] = [
  { path: "/billing/credits", fields: [["data", "present"]] },
  { path: "/billing/subscription", fields: [["data", "present"]] },
  { path: "/clips/favorites?limit=1&offset=0", fields: [["clips", "array"]] },
  { path: "/users/{uid}/playlists?favorites=false&public=false&offset=0&limit=1", fields: [] },
  { path: "/spaces/get?offset=0&limit=1", fields: [["data", "array"]] },
  { path: "/music-videos/get?offset=0&limit=1", fields: [] },
];

/** Fields of the `GET /users/me` response. */
export const USER_FIELDS: Field[] = [["id", "text"]];

/** Path of the song list probe. */
export const CLIP_LIST_PATH = "/clips/auth-user?limit=1&offset=0&filter=generations&include_disliked=false";

/** Fields of the song list response. */
export const CLIP_LIST_FIELDS: Field[] = [["clips", "array"]];

/** Fields of one clip record. */
export const CLIP_FIELDS: Field[] = [
  ["id", "text"],
  ["created_at", "text"],
  ["duration.status", "text"],
];

/** Fields that a clip record must have when its audio is complete. */
export const COMPLETED_CLIP_FIELDS: Field[] = [["audio_url", "text"]];

/** Path of the session list probe. */
export const SESSION_LIST_PATH = "/conversations?limit=1&offset=0";

/** Fields of the session list response. */
export const SESSION_LIST_FIELDS: Field[] = [["", "array"]];

/** Fields of one session record. */
export const SESSION_FIELDS: Field[] = [
  ["id", "text"],
  ["messages", "array"],
];
