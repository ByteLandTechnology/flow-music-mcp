// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Runs the immediate tool actions: songs, sessions, playlists, Spaces, music videos, the
// account, the download targets, and the model list.
//
// The Rust program calls `musicQuery` with the tool name and the tool parameters. The runtime
// accepts only the fixed actions below. There is no generic API pass-through.

import {
  audioFormat,
  clipAudioItem,
  clipImageItem,
  clipSummary,
  clipVideoItem,
  fetchClips,
} from "./music_clips";
import { get, post, request, seg, withQuery } from "./music_http";
import { defaultModel, readModels } from "./music_models";
import {
  arr,
  bool,
  clampInt,
  failedFields,
  invalid,
  obj,
  RuntimeFailure,
  SCHEMA,
  str,
  strList,
  text,
  type DownloadItem,
} from "./music_protocol";

/** Maximum number of characters of one message text in a session transcript. */
const TRANSCRIPT_TEXT_CHARS = 2000;

/** Privacy values of songs and Spaces. */
const PRIVACY = ["public", "unlisted", "private"];

/** Request of `musicQuery`. */
export interface QueryRequest {
  /** Result shape version that the caller reads. */
  schema?: number;
  /** Tool name without the prefix, for example `songs`. */
  tool?: string;
  /** Tool parameters, with `action`. */
  input?: unknown;
}

/** Returns the non-empty text field `field` of `input`, or fails. */
function need(input: Record<string, unknown>, field: string): string {
  const value = text(input[field]);
  if (!value) invalid(`This action needs '${field}'`);
  return value;
}

/** Returns the one clip ID of `ids`, or fails. */
function singleId(input: Record<string, unknown>): string {
  const ids = strList(input.ids);
  if (ids.length !== 1) invalid("This action needs exactly one clip ID in 'ids'");
  return ids[0];
}

/** Returns the checked privacy value of `input`. */
function privacy(input: Record<string, unknown>): string {
  const value = typeof input.privacy === "string" ? input.privacy : "";
  if (!PRIVACY.includes(value)) invalid("privacy must be public, unlisted, or private");
  return value;
}

/** Returns the songs of a list response. */
function clipList(res: unknown, offset: number): Record<string, unknown> {
  const songs = arr(obj(res).clips).map(clipSummary);
  return { count: songs.length, offset, songs };
}

/** Runs a `music_songs` action. */
async function songs(input: Record<string, unknown>, action: string): Promise<unknown> {
  const limit = clampInt(input.limit, 20, 1, 100);
  const offset = clampInt(input.offset, 0, 0, Number.MAX_SAFE_INTEGER);
  switch (action) {
    case "list": {
      const path = withQuery("/clips/auth-user", {
        limit,
        offset,
        filter: "generations",
        include_disliked: bool(input.include_disliked, false),
      });
      return clipList(await get(path), offset);
    }
    case "favorites":
      return clipList(await get(withQuery("/clips/favorites", { limit, offset })), offset);
    case "get": {
      const ids = strList(input.ids);
      if (ids.length === 0) invalid('Action "get" needs \'ids\'');
      const clips = await fetchClips(ids);
      const found = clips.filter((c) => c.created_at !== undefined && c.created_at !== null);
      const missing = clips.filter((c) => c.created_at === undefined || c.created_at === null).map((c) => c.id);
      return { songs: found.map(clipSummary), missing };
    }
    case "rename": {
      const id = singleId(input);
      const title = text(input.title);
      if (!title) invalid('Action "rename" needs \'title\'');
      const res = await request("PATCH", `/clips/${seg(id, "clip ID")}`, { title });
      return { song: obj(res).clip ? clipSummary(obj(res).clip) : null };
    }
    case "privacy": {
      const id = singleId(input);
      const res = await request("PATCH", `/clips/${seg(id, "clip ID")}`, { privacy: privacy(input) });
      return { song: obj(res).clip ? clipSummary(obj(res).clip) : null };
    }
    case "delete": {
      const ids = strList(input.ids);
      if (ids.length === 0) invalid('Action "delete" needs \'ids\'');
      await post("/clips/delete", { clip_ids: ids });
      return { deleted: ids };
    }
  }
  return unknownAction("music_songs", action);
}

/** Truncates `value` to the transcript limit. */
function shortText(value: string): string {
  const chars = Array.from(value);
  return chars.length <= TRANSCRIPT_TEXT_CHARS ? value : `${chars.slice(0, TRANSCRIPT_TEXT_CHARS).join("")}…`;
}

/** Converts the messages of a conversation into a compact transcript. */
function transcript(messages: unknown[]): Record<string, unknown>[] {
  const out: Record<string, unknown>[] = [];
  for (const message of messages) {
    for (const raw of arr(obj(message).parts)) {
      const part = obj(raw);
      const content = typeof part.content === "string" ? part.content : "";
      if (part.part_kind === "user-prompt") {
        if (content.startsWith("<ui-hidden>")) continue;
        out.push({ role: "user", text: shortText(content) });
      } else if (part.part_kind === "text") {
        out.push({ role: "producer", text: shortText(content) });
      } else if (part.part_kind === "tool-call") {
        out.push({ role: "tool_call", tool: part.tool_name ?? null, args: part.args ?? null });
      } else if (part.part_kind === "tool-return") {
        out.push({ role: "tool_return", tool: part.tool_name ?? null, content: part.content ?? null });
      }
    }
  }
  return out;
}

/** Builds a compact session summary. */
function sessionSummary(raw: unknown): Record<string, unknown> {
  const c = obj(raw);
  return {
    id: c.id ?? null,
    title: c.title ?? null,
    created_at: c.created_at ?? null,
    last_message_at: c.last_message_at ?? null,
    project_id: c.project_id ?? null,
  };
}

/** Runs a `music_sessions` action. */
async function sessions(input: Record<string, unknown>, action: string): Promise<unknown> {
  const id = () => seg(need(input, "id"), "session ID");
  switch (action) {
    case "list": {
      const limit = clampInt(input.limit, 30, 1, 100);
      const offset = clampInt(input.offset, 0, 0, Number.MAX_SAFE_INTEGER);
      const list = arr(await get(withQuery("/conversations", { limit, offset }))).map(sessionSummary);
      return { count: list.length, offset, sessions: list };
    }
    case "get": {
      const conv = obj(await get(`/conversations/${id()}`));
      return { ...sessionSummary(conv), transcript: transcript(arr(conv.messages)) };
    }
    case "create":
      return { id: obj(await post("/conversation/create", { project_id: null })).conversation_id ?? null };
    case "rename": {
      const title = text(input.title);
      if (!title) invalid('Action "rename" needs \'title\'');
      await request("PATCH", `/conversations/${id()}`, { title });
      return { id: input.id, title };
    }
    case "stop":
      return { stopped: input.id, response: await post(`/conversations/${id()}/stop`, {}) };
    case "delete": {
      const body = {
        delete_clips: bool(input.delete_songs, false),
        delete_spaces: bool(input.delete_spaces, false),
        delete_music_videos: bool(input.delete_videos, false),
      };
      await request("DELETE", `/conversations/${id()}`, body);
      return { deleted: input.id, options: body };
    }
  }
  return unknownAction("music_sessions", action);
}

/** Returns the ID of the signed-in user. */
async function userId(): Promise<string> {
  const id = str(obj(await get("/users/me")).id);
  if (!id) throw new RuntimeFailure("no_user_id", "GET /users/me returned no user ID");
  return id;
}

/** Returns the non-empty clip ID list of `input`, or fails. */
function clipIds(input: Record<string, unknown>): string[] {
  const ids = strList(input.clip_ids);
  if (ids.length === 0) invalid("This action needs 'clip_ids'");
  return ids;
}

/** Runs a `music_playlists` action. */
async function playlists(input: Record<string, unknown>, action: string): Promise<unknown> {
  const id = () => seg(need(input, "id"), "playlist ID");
  switch (action) {
    case "list":
    case "favorites": {
      const uid = seg(await userId(), "user ID");
      return get(
        withQuery(`/users/${uid}/playlists`, {
          favorites: action === "favorites",
          public: false,
          offset: clampInt(input.offset, 0, 0, Number.MAX_SAFE_INTEGER),
          limit: clampInt(input.limit, 20, 1, 100),
        }),
      );
    }
    case "get":
      return get(withQuery(`/playlists/${id()}`, { offset: 0, limit: 200 }));
    case "create":
      return post("/playlists", { name: need(input, "name"), image_id: null, description: input.description ?? null });
    case "update":
    case "rename": {
      const body: Record<string, unknown> = {};
      if (text(input.name)) body.name = input.name;
      if (typeof input.description === "string") body.description = input.description;
      if (Object.keys(body).length === 0) invalid('Action "update" needs \'name\' or \'description\'');
      return request("PATCH", `/playlists/${id()}`, body);
    }
    case "delete":
      await request("DELETE", `/playlists/${id()}`);
      return { deleted: input.id };
    case "add": {
      const ids = clipIds(input);
      await post("/playlists/add", { playlist_id: need(input, "id"), clip_ids: ids });
      return { playlist_id: input.id, added: ids };
    }
    case "remove": {
      const ids = clipIds(input);
      await request("DELETE", `/playlists/${id()}/songs`, { clip_ids: ids });
      return { playlist_id: input.id, removed: ids };
    }
    case "reorder": {
      const ids = clipIds(input);
      await post("/playlists/clips/reorder", { playlist_id: need(input, "id"), clip_ids: ids });
      return { playlist_id: input.id, order: ids };
    }
  }
  return unknownAction("music_playlists", action);
}

/** Builds a compact Space summary. The summary `id` is the Space version ID, which the API paths take. */
function spaceSummary(raw: unknown, includeFiles: boolean): Record<string, unknown> {
  const space = obj(raw);
  const files = Array.isArray(space.files) ? space.files : null;
  const out: Record<string, unknown> = {
    id: space.version_id ?? null,
    space_id: space.id ?? null,
    name: space.name ?? null,
    type: space.type ?? null,
    version: space.version ?? null,
    privacy: space.privacy ?? null,
    file_names: files ? files.map((f) => obj(f).filepath).filter((p) => p !== undefined) : null,
  };
  if (includeFiles) out.files = files;
  return out;
}

/** Reads one Space by version ID. */
async function readSpace(id: string): Promise<Record<string, unknown>> {
  const res = obj(await get(`/space/${seg(id, "Space ID")}`));
  return res.data !== undefined ? obj(res.data) : res;
}

/** Runs a `music_spaces` action. */
async function spaces(input: Record<string, unknown>, action: string): Promise<unknown> {
  const includeFiles = bool(input.include_files, false);
  switch (action) {
    case "list": {
      const offset = clampInt(input.offset, 0, 0, Number.MAX_SAFE_INTEGER);
      const limit = clampInt(input.limit, 20, 1, 100);
      const res = obj(await get(withQuery("/spaces/get", { offset, limit })));
      const list = arr(res.data).map((s) => spaceSummary(s, includeFiles));
      return { count: list.length, offset, spaces: list };
    }
    case "get":
      return spaceSummary(await readSpace(need(input, "id")), includeFiles);
    case "privacy": {
      const id = need(input, "id");
      if (typeof input.privacy !== "string" || !input.privacy.trim()) invalid("This action needs 'privacy'");
      await request("PATCH", `/space/${seg(id, "Space ID")}`, { privacy: privacy(input) });
      return spaceSummary(await readSpace(id), includeFiles);
    }
    case "delete": {
      const id = need(input, "id");
      // The DELETE path takes the Space ID, not the version ID, so read it first.
      const space = await readSpace(id);
      const spaceId = str(space.id);
      if (!spaceId) throw new RuntimeFailure("no_space_id", `Space ${id} has no Space ID: ${JSON.stringify(space)}`);
      await request("DELETE", `/space/${seg(spaceId, "Space ID")}`);
      return { deleted: id, space_id: spaceId };
    }
  }
  return unknownAction("music_spaces", action);
}

/** Runs the immediate `music_video` actions. */
async function videos(input: Record<string, unknown>, action: string): Promise<unknown> {
  const id = () => seg(need(input, "id"), "video ID");
  switch (action) {
    case "list":
      return get(
        withQuery("/music-videos/get", {
          offset: clampInt(input.offset, 0, 0, Number.MAX_SAFE_INTEGER),
          limit: clampInt(input.limit, 20, 1, 100),
        }),
      );
    case "get":
      return get(`/music-video/get/${id()}`);
    case "status":
      return get(`/music-video/${id()}/status`);
    case "delete":
      return request("DELETE", `/music-video/${id()}`);
    case "create":
      invalid('Action "create" operates as a queued job');
  }
  return unknownAction("music_video", action);
}

/** Reads the credits and the plan of the account. A failed read gives null. */
async function account(): Promise<unknown> {
  const [credits, plan] = await Promise.all([
    get("/billing/credits").catch(() => null),
    get("/billing/subscription").catch(() => null),
  ]);
  return { credits: obj(credits).data ?? null, plan: obj(plan).data ?? null };
}

/** Builds the download item of a music video record. */
async function musicVideoItem(id: string): Promise<DownloadItem> {
  const res = obj(await get(`/music-video/get/${seg(id, "video ID")}`));
  const video = res.data !== undefined ? obj(res.data) : res;
  const url = ["video_url", "url", "final_video_url", "output_url"].map((k) => str(video[k])).find((u) => u);
  if (!url) throw new RuntimeFailure("no_file", `Music video ${id} has no video file yet`);
  return {
    id,
    kind: "video",
    media: "video",
    name: id,
    url,
    session_id: str(video.conversation_id),
    created_at: str(video.created_at),
  };
}

/** Finds the file of `music_download`: the audio, video, or cover image of a clip, or a music video. */
async function downloadTarget(input: Record<string, unknown>): Promise<unknown> {
  const id = need(input, "id");
  const kind = typeof input.kind === "string" ? input.kind : "audio";
  if (!["audio", "video", "image"].includes(kind)) {
    invalid(`Unknown download kind '${kind}'. Use audio, video, or image.`);
  }
  const format = kind === "audio" ? audioFormat(input.format) : "m4a";
  const clip = (await fetchClips([id]))[0] ?? null;
  let item: DownloadItem | null = null;
  if (kind === "audio" && clip) item = clipAudioItem(clip, format);
  if (kind === "video") item = (clip && clipVideoItem(clip)) ?? (await musicVideoItem(id));
  if (kind === "image" && clip) {
    item = clipImageItem(clip);
    if (!item) throw new RuntimeFailure("no_file", `Clip ${id} has no cover image`);
  }
  if (!item) invalid(`No clip with ID ${id}`);
  return { downloads: [item] };
}

/** Reads the model list and the default model. */
async function modelList(): Promise<unknown> {
  const list = await readModels();
  return { models: list, default: defaultModel(list)?.name ?? null };
}

/** Fails for an action that the tool does not have. */
function unknownAction(tool: string, action: string): never {
  invalid(`Unknown ${tool} action '${action}'`);
}

/** Runs one immediate tool action. */
export async function musicQuery(req: QueryRequest): Promise<Record<string, unknown>> {
  try {
    const request = obj(req);
    const input = obj(request.input);
    const action = typeof input.action === "string" && input.action ? input.action : "list";
    let result: unknown;
    switch (request.tool) {
      case "songs":
        result = await songs(input, action);
        break;
      case "sessions":
        result = await sessions(input, action);
        break;
      case "playlists":
        result = await playlists(input, action);
        break;
      case "spaces":
        result = await spaces(input, action);
        break;
      case "videos":
        result = await videos(input, action);
        break;
      case "account":
        result = await account();
        break;
      case "download":
        result = await downloadTarget(input);
        break;
      case "models":
        result = await modelList();
        break;
      default:
        invalid(`Unknown query '${String(request.tool)}'`);
    }
    return { schema: SCHEMA, ok: true, result };
  } catch (err) {
    return { schema: SCHEMA, ok: false, ...failedFields(err) };
  }
}
