// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Runs the queued music jobs one bounded step at a time.
//
// The Rust program calls `musicJobStep` in a loop. The first call gives the job kind and the
// tool parameters. Each later call gives back the `data` of the previous result. The data holds
// the full progress of the job, so a page reload or a new runtime package does not lose the job.
//
// Safety contract with the Rust program:
// - `submits_next` is true when the next call can start a job or spend credits. The Rust
//   program does not repeat such a call after an error, except when the result says `sent: false`.
// - A step without `submits_next` only reads, or makes a record that has no cost, so it can
//   run again after an error.

import {
  createSongArgs,
  createSongPlan,
  checkEdit,
  editAction,
  editRecipe,
  editSongPlan,
  generateSongArgs,
  musicVideoEstimate,
  musicVideoInputs,
  videoKind,
  type SongPlan,
} from "./music_args";
import {
  audioFormat,
  clipAudioItems,
  clipDuration,
  clipIdsIn,
  clipsReadiness,
  clipSession,
  clipSummary,
  fetchClips,
} from "./music_clips";
import { get, post, seg, uploadForm, withQuery } from "./music_http";
import { rememberLyrics } from "./music_lyrics";
import { selectModel, usesSongPlan } from "./music_models";
import {
  chatReturns,
  createConversation,
  emptyReply,
  readChatSlice,
  readToolSlice,
  sendChat,
  submitTool,
  type ChatReply,
  type ToolCall,
} from "./music_producer";
import {
  arr,
  failedFields,
  invalid,
  obj,
  RuntimeFailure,
  SCHEMA,
  str,
  text,
  type DownloadItem,
} from "./music_protocol";

/** Job kinds that this runtime can run. */
const KINDS = ["generate", "lyrics", "edit", "stems", "chat", "video_create", "upload"] as const;

/** One job kind. */
type JobKind = (typeof KINDS)[number];

/** Phases of a job. A phase in `SUBMIT_PHASES` can start a job on the server. */
type Phase = "start" | "tool" | "stream" | "recipe" | "clips" | "video" | "chat_new" | "chat_send" | "chat_stream" | "upload_check";

/** Phases whose step can start a job or spend credits. */
const SUBMIT_PHASES: Phase[] = ["tool", "chat_send"];

/** Suggested pause before the next step of each phase, in milliseconds. */
const POLL_MS: Partial<Record<Phase, number>> = { clips: 4000, video: 5000, upload_check: 2000 };

/** Largest audio upload that the page accepts. */
const MAX_AUDIO_BYTES = 40 * 1024 * 1024;

/** Largest image upload that the page accepts. */
const MAX_IMAGE_BYTES = 5 * 1024 * 1024;

/** Upload check states that mean success, and states that mean rejection. */
const UPLOAD_OK = ["complete", "completed", "success", "succeeded"];
const UPLOAD_BAD = ["failed", "error", "rejected"];

/** Full progress of one job. The Rust program keeps it between calls without reading it. */
interface JobState {
  /** State format version. */
  v: 1;
  /** Job kind. */
  kind: JobKind;
  /** Current phase. */
  phase: Phase;
  /** Tool parameters without large file data. */
  input: Record<string, unknown>;
  /** Selected model. */
  model: string | null;
  /** Session (conversation) ID. */
  session: string | null;
  /** Current tool call and its label. */
  tool: (ToolCall & { label: string }) | null;
  /** Song plan of the job, if any. */
  plan: SongPlan | null;
  /** Title of the new clip of an edit. */
  title: string | null;
  /** Recipe of an edit for models without song plans. */
  recipe: Record<string, unknown> | null;
  /** Clip IDs to wait for. */
  clip_ids: string[];
  /** Music video ID. */
  video_id: string | null;
  /** Chat job ID, stream position, and reply. */
  chat: { job_id: string; last_id: string; reply: ChatReply } | null;
  /** Uploaded audio clip and its check operation. */
  upload: { clip_id: string; operation_id: string; file: string } | null;
  /** Extra result fields. */
  extra: Record<string, unknown>;
  /** Last progress text. */
  progress: string | null;
}

/** Final output of a finished job. */
interface JobOutput {
  /** Result for the caller. */
  result: Record<string, unknown>;
  /** IDs that the job made. */
  created: string[];
  /** Files to download. */
  downloads: DownloadItem[];
  /** Files that cannot download. */
  download_errors: string[];
}

/** Request of `musicJobStep`. */
export interface JobStepRequest {
  /** Result shape version that the caller reads. */
  schema?: number;
  /** Job kind, for the first call. */
  kind?: string;
  /** Tool parameters, for the first call. */
  input?: unknown;
  /** The `data` of the previous result, for each later call. */
  state?: unknown;
}

/** Starts a new state for `kind`. */
function newState(kind: JobKind, input: Record<string, unknown>): JobState {
  return {
    v: 1,
    kind,
    phase: "start",
    input,
    model: null,
    session: text(input.session_id),
    tool: null,
    plan: null,
    title: null,
    recipe: null,
    clip_ids: [],
    video_id: null,
    chat: null,
    upload: null,
    extra: {},
    progress: null,
  };
}

/** Sets the next tool call of `st`. */
function useTool(st: JobState, label: string, tool: string, args: unknown, lyricsMap?: Record<string, string>): void {
  st.tool = { label, tool, args, lyrics_map: lyricsMap };
  st.phase = "tool";
}

/** Reads the title, session, and length of the source clip. A failed read gives no values. */
async function sourceInfo(clipId: string): Promise<{ title: string; session: string | null; duration: number | null }> {
  const clip = (await fetchClips([clipId]).catch(() => []))[0];
  return {
    title: (clip && str(clip.title)) ?? clipId,
    session: clip ? clipSession(clip) : null,
    duration: clip ? clipDuration(clip) : null,
  };
}

/** Checks the parameters of a new job before any request. */
function checkInput(kind: JobKind, input: Record<string, unknown>): void {
  if (kind === "generate" || kind === "edit" || kind === "stems" || kind === "chat") audioFormat(input.format);
  if (kind === "edit") checkEdit(input);
  if (kind === "stems" && !text(input.clip_id)) invalid("music_stems needs 'clip_id'");
  if (kind === "chat" && !text(input.message)) invalid("music_chat needs 'message'");
  if (kind === "lyrics") {
    const action = input.action ?? "write";
    if (!["write", "create", "edit"].includes(String(action))) invalid(`Unknown lyrics action '${String(action)}'`);
    if (action === "edit" && !text(input.lyrics_id) && typeof input.lyrics !== "string") {
      invalid('Action "edit" needs \'lyrics\' or \'lyrics_id\'');
    }
  }
  if (kind === "video_create") {
    if (!text(input.clip_id)) invalid('Action "create" needs \'clip_id\'');
    if (videoKind(input) === "music") musicVideoInputs(input);
  }
}

/** Runs the "start" phase: selects the model and plans the first request. */
async function start(st: JobState): Promise<void> {
  const input = st.input;
  st.model = await selectModel(st.kind === "generate" || st.kind === "edit" ? input.model : null);
  if (st.kind === "generate") {
    st.extra.model = st.model;
    if (usesSongPlan(st.model)) {
      st.plan = createSongPlan(input);
      useTool(st, "plan", "lyria__write_song_plan", st.plan.plan_args);
    } else {
      const built = await createSongArgs(input);
      useTool(st, "song", "audio__create_song", built.args, built.lyrics_map);
    }
  } else if (st.kind === "edit") {
    const clipId = String(input.clip_id);
    const source = await sourceInfo(clipId);
    st.session = st.session ?? source.session;
    st.title = text(input.title) ?? `${source.title} (${editAction(input)})`;
    st.extra.model = st.model;
    st.extra.source_clip_id = clipId;
    if (usesSongPlan(st.model)) {
      st.plan = editSongPlan(input, source.duration, st.title);
      useTool(st, "plan", "lyria__write_song_plan", st.plan.plan_args);
    } else {
      st.recipe = editRecipe(input, st.title);
      st.phase = "recipe";
    }
  } else if (st.kind === "stems") {
    st.session = st.session ?? (await sourceInfo(String(input.clip_id))).session;
    st.extra.source_clip_id = input.clip_id;
    useTool(st, "stems", "audio__split_stems", { clip_id: input.clip_id });
  } else if (st.kind === "lyrics") {
    if (input.action === "edit") {
      const id = text(input.lyrics_id);
      if (id) useTool(st, "lyrics", "lyrics__edit", { lyrics_id: id, prompt: input.prompt });
      else useTool(st, "register", "lyrics__register", { lyrics: input.lyrics });
    } else {
      useTool(st, "lyrics", "lyrics__create", { prompt: input.prompt });
    }
  } else if (st.kind === "chat") {
    st.phase = st.session ? "chat_send" : "chat_new";
  } else if (st.kind === "video_create") {
    if (videoKind(input) === "social") {
      useTool(st, "video", "video__create_social_video", { clip_id: input.clip_id, length_s: input.length_s ?? 15 });
    } else {
      const inputs = musicVideoInputs(input);
      const estimate = musicVideoEstimate(inputs);
      st.extra = { inputs, estimated_credits: estimate };
      st.progress = `proposing music video (about ${estimate} credits)`;
      useTool(st, "propose", "video__propose_music_video", { inputs });
    }
  }
}

/** Returns the video ID that a video tool returned, or fails. */
function submittedVideoId(content: unknown): string {
  const c = obj(content);
  if (c.needs_credits === true || c.needsCredits === true) {
    throw new RuntimeFailure("not_enough_credits", `Not enough credits for this video: ${JSON.stringify(content)}`, {
      confirmed: true,
    });
  }
  const id = ["video_id", "videoId", "job_id", "jobId"].map((k) => str(c[k])).find((v) => v);
  if (!id) throw new RuntimeFailure("no_video_id", `The video tool returned no video ID: ${JSON.stringify(content)}`);
  return id;
}

/** Plans the next phase after the tool call `label` returned `content`. Returns output when the job is done. */
function afterTool(st: JobState, label: string, content: unknown): JobOutput | null {
  const c = obj(content);
  if (label === "plan" && st.plan) {
    const planId = str(c.song_plan_id);
    if (!planId) {
      throw new RuntimeFailure("no_song_plan_id", `The song planner returned no song_plan_id: ${JSON.stringify(content)}`);
    }
    st.extra.song_plan_id = planId;
    st.extra.song_plan = Object.fromEntries(
      ["title", "lyrics", "sound_prompt"].filter((k) => c[k] !== undefined && c[k] !== null).map((k) => [k, c[k]]),
    );
    useTool(st, "song", "lyria__generate_song", generateSongArgs(st.plan, planId));
    return null;
  }
  if (label === "register") {
    const id = str(c.lyrics_id);
    if (!id) throw new RuntimeFailure("no_lyrics_id", "Lyrics registration returned no ID");
    useTool(st, "lyrics", "lyrics__edit", { lyrics_id: id, prompt: st.input.prompt });
    return null;
  }
  if (label === "lyrics") {
    const id = str(c.lyrics_id);
    if (id && typeof c.lyrics === "string") rememberLyrics(id, c.lyrics);
    return {
      result: {
        title: c.title ?? null,
        lyrics: c.lyrics ?? null,
        sound_prompt: c.sound_prompt ?? null,
        lyrics_id: c.lyrics_id ?? null,
        session_id: st.session,
      },
      created: id ? [id] : [],
      downloads: [],
      download_errors: [],
    };
  }
  if (label === "propose") {
    useTool(st, "video", "video__create_music_video", {});
    return null;
  }
  if (label === "video") {
    st.video_id = submittedVideoId(content);
    if (st.input.download === false) {
      return {
        result: {
          session_id: st.session,
          video_id: st.video_id,
          ...st.extra,
          next: 'The video renders on the server. Use music_video with action "status", then music_download with kind "video".',
        },
        created: [st.video_id],
        downloads: [],
        download_errors: [],
      };
    }
    st.phase = "video";
    return null;
  }
  if (label === "stems") st.extra.stems = arr(c.stems);
  st.clip_ids = clipIdsIn([content]);
  if (st.clip_ids.length === 0) throw new RuntimeFailure("no_clip_ids", "The tool returned no clip IDs");
  st.phase = "clips";
  return null;
}

/** Builds the output of a job whose clips are ready. */
function clipsOutput(st: JobState, clips: Record<string, unknown>[]): JobOutput {
  const out: JobOutput = {
    result: { clips: clips.map(clipSummary), session_id: st.session, ...st.extra },
    created: st.clip_ids,
    downloads: [],
    download_errors: [],
  };
  if (st.input.download !== false) {
    const files = clipAudioItems(clips, audioFormat(st.input.format));
    out.downloads = files.items;
    out.download_errors = files.errors;
  }
  return out;
}

/** Polls the render status of the music video once. Returns output when it is done. */
async function pollVideo(st: JobState): Promise<JobOutput | null> {
  const id = st.video_id ?? "";
  const res = obj(await get(`/music-video/${seg(id, "video ID")}/status`));
  const state = obj(res.state);
  const status = str(state.status) ?? "";
  const error = str(state.error_message);
  if (error) throw new RuntimeFailure("video_failed", `Music video ${id} failed: ${error}`);
  if (["failed", "error", "cancelled"].includes(status)) {
    throw new RuntimeFailure("video_failed", `Music video ${id} ended with status ${status}`);
  }
  if (status !== "completed") {
    st.progress = `rendering video: ${str(state.current_stage) ?? "queued"}`;
    return null;
  }
  const url = str(state.final_video_url);
  const out: JobOutput = {
    result: {
      session_id: st.session,
      video_id: id,
      ...st.extra,
      video_url: state.final_video_url ?? null,
      duration_s: state.video_duration_s ?? null,
      start_s: state.video_start_s ?? null,
    },
    created: [id],
    downloads: [],
    download_errors: [],
  };
  if (url) {
    out.downloads.push({ id, kind: "video", media: "video", name: id, url, session_id: st.session, created_at: null });
  } else {
    out.download_errors.push("The finished video has no file URL");
  }
  return out;
}

/** Sends the upload of the first call. Large file data never goes into the state. */
async function submitUpload(st: JobState, raw: Record<string, unknown>): Promise<JobOutput | null> {
  const file = text(raw.file_name) ?? "upload";
  const mime = text(raw.mime_type) ?? "application/octet-stream";
  const base64 = typeof raw.base64 === "string" ? raw.base64 : "";
  const size = typeof raw.size === "number" ? raw.size : Math.floor((base64.length * 3) / 4);
  const kind = raw.kind ?? (mime.startsWith("audio/") ? "audio" : mime.startsWith("image/") ? "image" : null);
  if (kind === null) invalid(`Cannot tell the kind of ${file}; set 'kind'`);
  if (kind !== "audio" && kind !== "image") invalid(`Unknown upload kind '${String(kind)}'. Use audio or image.`);
  const limit = kind === "audio" ? MAX_AUDIO_BYTES : MAX_IMAGE_BYTES;
  if (size > limit) invalid(`${file} is ${size} bytes; the limit for ${kind} uploads is ${limit} bytes`);
  if (kind === "image") {
    const res = obj(await uploadForm("/image/upload", "image", file, mime, base64, { image_type: "clip" }));
    return {
      result: { kind: "image", file, image_id: res.image_id ?? null, image_url: res.image_url ?? null },
      created: [],
      downloads: [],
      download_errors: [],
    };
  }
  st.model = await selectModel(null);
  const res = obj(
    await uploadForm("/producer/upload-audio", "file", file, mime, base64, {
      file_type: mime,
      filename: file,
      selected_model: st.model,
    }),
  );
  const clipId = str(res.clip_id);
  if (!clipId) throw new RuntimeFailure("no_clip_id", `Audio upload returned no clip_id: ${JSON.stringify(res)}`);
  const op = str(res.operation_id);
  if (!op) return audioUploadOutput(file, clipId, null);
  st.upload = { clip_id: clipId, operation_id: op, file };
  st.phase = "upload_check";
  return null;
}

/** Builds the output of a finished audio upload. */
function audioUploadOutput(file: string, clipId: string, check: unknown): JobOutput {
  return {
    result: { kind: "audio", file, clip_id: clipId, check },
    created: [clipId],
    downloads: [],
    download_errors: [],
  };
}

/** Polls the server check of an uploaded audio clip once. */
async function pollUpload(st: JobState): Promise<JobOutput | null> {
  const up = st.upload;
  if (!up) throw new RuntimeFailure("bad_state", "The upload state is missing", { sent: false });
  const status = obj(
    await get(
      withQuery(`/producer/upload-audio/${seg(up.clip_id, "clip ID")}/upload-check-status`, {
        operation_id: up.operation_id,
      }),
    ),
  );
  const value = str(status.status) ?? "";
  if (UPLOAD_OK.includes(value)) return audioUploadOutput(up.file, up.clip_id, status);
  if (UPLOAD_BAD.includes(value)) {
    throw new RuntimeFailure("upload_rejected", `The server rejected the uploaded audio: ${JSON.stringify(status)}`, {
      confirmed: true,
    });
  }
  st.progress = "checking the uploaded audio";
  return null;
}

/** Runs one step of `st`. Returns output when the job is done. */
async function runStep(st: JobState): Promise<JobOutput | null> {
  switch (st.phase) {
    case "start":
      await start(st);
      return null;
    case "tool": {
      const tool = st.tool;
      if (!tool || !st.model) throw new RuntimeFailure("bad_state", "The tool call state is missing", { sent: false });
      await submitTool(tool, st.model, st.session);
      st.progress = `${tool.tool} started`;
      st.phase = "stream";
      return null;
    }
    case "stream": {
      const tool = st.tool;
      if (!tool) throw new RuntimeFailure("bad_state", "The tool call state is missing", { sent: false });
      const slice = await readToolSlice(tool);
      if (slice.conversation) st.session = slice.conversation;
      if (slice.content === undefined) return null;
      st.tool = null;
      return afterTool(st, tool.label, slice.content);
    }
    case "recipe": {
      const created = obj(await post("/recipes/create", { recipe: st.recipe }));
      const recipeId = str(created.recipe_id);
      if (!recipeId) {
        throw new RuntimeFailure("no_recipe_id", `Recipe creation returned no recipe_id: ${JSON.stringify(created)}`);
      }
      st.extra.recipe_id = recipeId;
      useTool(st, "render", "audio__render_edit", { recipe_id: recipeId, title: st.title, image_id: null });
      return null;
    }
    case "clips": {
      const check = await clipsReadiness(st.clip_ids);
      if (check.ready) return clipsOutput(st, check.clips);
      st.progress = `rendering ${st.clip_ids.length} clip(s)`;
      return null;
    }
    case "video":
      return pollVideo(st);
    case "chat_new":
      st.session = await createConversation();
      st.phase = "chat_send";
      return null;
    case "chat_send": {
      const jobId = await sendChat(st.session ?? "", String(st.input.message), st.model ?? "");
      st.chat = { job_id: jobId, last_id: "0", reply: emptyReply() };
      st.progress = "Producer is working";
      st.phase = "chat_stream";
      return null;
    }
    case "chat_stream":
      return readChat(st);
    case "upload_check":
      return pollUpload(st);
  }
}

/** Reads one slice of the chat reply. Returns output when the reply has no clips to wait for. */
async function readChat(st: JobState): Promise<JobOutput | null> {
  const chat = st.chat;
  if (!chat) throw new RuntimeFailure("bad_state", "The chat state is missing", { sent: false });
  const slice = await readChatSlice(chat.job_id, chat.last_id, chat.reply);
  chat.last_id = slice.lastId;
  if (slice.activity) st.progress = slice.activity;
  if (!slice.done) return null;
  st.extra = {
    reply: chat.reply.reply.join("\n\n"),
    title: chat.reply.title,
    tools: chat.reply.tools,
    suggestions: chat.reply.suggestions,
  };
  st.clip_ids = clipIdsIn(chatReturns(chat.reply));
  if (st.clip_ids.length === 0) {
    return { result: { session_id: st.session, ...st.extra }, created: [], downloads: [], download_errors: [] };
  }
  st.phase = "clips";
  return null;
}

/** Reads a state that the caller gave back, or fails. */
function readState(raw: unknown): JobState {
  const st = obj(raw) as unknown as JobState;
  if (st.v !== 1 || !KINDS.includes(st.kind)) {
    throw new RuntimeFailure("bad_state", "The job state is not from a compatible runtime", { sent: false });
  }
  return st;
}

/** Runs one bounded step of a queued music job. */
export async function musicJobStep(req: JobStepRequest): Promise<Record<string, unknown>> {
  let st: JobState | null = null;
  try {
    const request = obj(req);
    if (request.state !== undefined && request.state !== null) {
      st = readState(request.state);
    } else {
      const kind = KINDS.find((k) => k === request.kind);
      if (!kind) invalid(`Unknown job kind '${String(request.kind)}'`);
      const input = { ...obj(request.input) };
      delete input.base64;
      checkInput(kind, input);
      st = newState(kind, input);
      if (kind === "upload") {
        const done = await submitUpload(st, obj(request.input));
        if (done) return finished(st, done);
      }
      return pending(st);
    }
    const done = await runStep(st);
    return done ? finished(st, done) : pending(st);
  } catch (err) {
    return { schema: SCHEMA, state: "failed", progress: st?.progress ?? null, session_id: st?.session ?? null, ...failedFields(err) };
  }
}

/** Returns the result of a step after which the job continues. */
function pending(st: JobState): Record<string, unknown> {
  return {
    schema: SCHEMA,
    state: "pending",
    data: st,
    submits_next: SUBMIT_PHASES.includes(st.phase),
    poll_ms: POLL_MS[st.phase] ?? 250,
    progress: st.progress,
    session_id: st.session,
  };
}

/** Returns the result of a finished job. */
function finished(st: JobState, out: JobOutput): Record<string, unknown> {
  return { schema: SCHEMA, state: "done", progress: st.progress, session_id: st.session, ...out };
}
