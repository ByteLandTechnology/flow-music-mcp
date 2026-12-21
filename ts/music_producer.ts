// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Producer tool calls, chat messages, and bounded reads of their job streams.
//
// A Producer tool call returns a job ID. The job stream sends the tool call, then the tool
// return with the result. Each read of the stream is bounded, so that one runtime call stays
// short. The stream position (`last_id`) goes into the job state, so a later call resumes it.

import type { StreamEvent } from "./api";
import { post, streamSlice } from "./music_http";
import { arr, obj, str, RuntimeFailure } from "./music_protocol";

/** Maximum duration of one bounded stream read in milliseconds. */
const STREAM_SLICE_MS = 20_000;

/** One Producer tool call that a job makes. */
export interface ToolCall {
  /** Producer tool name, for example `audio__create_song`. */
  tool: string;
  /** Tool arguments. */
  args: unknown;
  /** Lyrics text keyed by lyrics ID, sent in the client context. */
  lyrics_map?: Record<string, string>;
  /** Tool call ID that the runtime made. */
  call_id?: string;
  /** Job ID that the server returned. */
  job_id?: string;
  /** Identifier of the last stream event. */
  last_id?: string;
}

/** Builds the client context object that the page sends with Producer requests. */
export function clientContext(model: string, lyricsMap: Record<string, string> = {}): Record<string, unknown> {
  return {
    song_queue: [],
    selected_model: model,
    lyrics_id_map: lyricsMap,
    ghostwriter_version: "standard",
    onboarding_variant: null,
    client_platform: "web",
    clarifying_questions: {
      supports_question_options: false,
      supports_multi_question_options: false,
    },
  };
}

/** Returns the job ID of a start response, or fails. */
function jobIdOf(started: unknown, what: string): string {
  const id = str(obj(started).job_id);
  if (!id) {
    throw new RuntimeFailure("no_job_id", `${what} returned no job_id: ${JSON.stringify(started)}`);
  }
  return id;
}

/** Sends the tool call `call` in `conversation` with `model` and stores its job ID in `call`. */
export async function submitTool(call: ToolCall, model: string, conversation: string | null): Promise<void> {
  call.call_id = crypto.randomUUID();
  const body: Record<string, unknown> = {
    part: { tool_name: call.tool, args: call.args, part_kind: "tool-call", tool_call_id: call.call_id },
    client_context: clientContext(model, call.lyrics_map ?? {}),
  };
  if (conversation) body.conversation_id = conversation;
  call.job_id = jobIdOf(await post("/producer/tool-call", body), "Producer tool call");
  call.last_id = "0";
}

/** Returns the parts of a stream event: `data.parts` for messages, or `[data.part]` for chat parts. */
function eventParts(event: StreamEvent): Record<string, unknown>[] {
  const data = obj(event.data);
  if (Array.isArray(data.parts)) return data.parts.map(obj);
  if (data.status === "final" && data.part !== undefined) return [obj(data.part)];
  return [];
}

/** Fails for a stream `error` event. */
function streamError(event: StreamEvent): never {
  const data = obj(event.data);
  const message = str(data.message) ?? "Producer job failed";
  const kind = str(data.type);
  throw new RuntimeFailure("producer_error", kind ? `${message} (${kind})` : message);
}

/** Fails when tool return `content` reports a status other than success. */
function checkToolContent(tool: string, content: unknown): void {
  const record = obj(content);
  const status = typeof record.status === "string" ? record.status : "success";
  if (status === "success" || status === "complete") return;
  const detail = JSON.stringify(record.error ?? record.message ?? content);
  throw new RuntimeFailure("tool_failed", `Producer tool ${tool} returned status ${status}: ${detail}`);
}

/** Result of one read of a tool call stream. */
export interface ToolSlice {
  /** Content of the tool return, when it arrived. */
  content?: unknown;
  /** Conversation ID that the stream gave, if any. */
  conversation?: string;
}

/** Reads one slice of the stream of `call` and returns the tool return when it arrived. */
export async function readToolSlice(call: ToolCall): Promise<ToolSlice> {
  const res = await streamSlice(call.job_id ?? "", call.last_id ?? "0", STREAM_SLICE_MS, false);
  call.last_id = res.lastId;
  const out: ToolSlice = {};
  for (const event of res.events) {
    if (event.event === "conversation_id") {
      const id = str(obj(event.data).id);
      if (id) out.conversation = id;
    } else if (event.event === "error") {
      streamError(event);
    }
    for (const part of eventParts(event)) {
      if (part.part_kind === "tool-return" && part.tool_call_id === call.call_id) {
        const content = part.content ?? null;
        checkToolContent(call.tool, content);
        out.content = content;
        return out;
      }
    }
  }
  if (res.done) {
    throw new RuntimeFailure("no_tool_result", `Producer job ${call.job_id} ended without a result for ${call.tool}`);
  }
  return out;
}

/** Creates a session and returns its ID. */
export async function createConversation(): Promise<string> {
  const created = obj(await post("/conversation/create", { project_id: null }));
  const id = str(created.conversation_id);
  if (!id) {
    throw new RuntimeFailure("no_session_id", `Session creation returned no ID: ${JSON.stringify(created)}`);
  }
  return id;
}

/** Sends a chat message and returns the job ID. */
export async function sendChat(conversation: string, message: string, model: string): Promise<string> {
  const body = {
    conversation_id: conversation,
    parts: [{ part_kind: "user-prompt", content: message }],
    client_context: clientContext(model),
    mode: "standard",
  };
  return jobIdOf(await post("/conversation", body), "Chat message");
}

/** Reply of the Producer that the chat stream collects. */
export interface ChatReply {
  /** Final text parts of the reply. */
  reply: string[];
  /** Tool calls and tool returns, in order. */
  tools: Record<string, unknown>[];
  /** Suggested next actions. */
  suggestions: string[];
  /** Generated session title. */
  title: string | null;
}

/** Returns an empty chat reply. */
export function emptyReply(): ChatReply {
  return { reply: [], tools: [], suggestions: [], title: null };
}

/** Reads one slice of the chat stream of `jobId` into `out`. Returns the new position and the end flag. */
export async function readChatSlice(
  jobId: string,
  lastId: string,
  out: ChatReply,
): Promise<{ lastId: string; done: boolean; activity: string | null }> {
  const res = await streamSlice(jobId, lastId, STREAM_SLICE_MS, true);
  let activity: string | null = null;
  for (const event of res.events) {
    if (event.event === "error") streamError(event);
    if (event.event === "generated-title") {
      out.title = str(obj(event.data).title);
      continue;
    }
    if (event.event === "suggestion") {
      for (const part of eventParts(event)) {
        if (part.tool_name === "synthetic__suggest_actions") {
          for (const v of Object.values(obj(part.args))) if (typeof v === "string") out.suggestions.push(v);
        }
      }
      continue;
    }
    if (event.event !== "part") continue;
    for (const part of eventParts(event)) {
      if (part.part_kind === "text" && typeof part.content === "string") {
        out.reply.push(part.content);
      } else if (part.part_kind === "tool-call") {
        const name = typeof part.tool_name === "string" ? part.tool_name : "";
        activity = `Producer calls ${name}`;
        out.tools.push({ type: "call", tool: name, args: part.args ?? null });
      } else if (part.part_kind === "tool-return") {
        out.tools.push({ type: "return", tool: part.tool_name ?? null, content: part.content ?? null });
      }
    }
  }
  return { lastId: res.lastId, done: res.done, activity };
}

/** Returns the contents of the tool returns in a chat reply. */
export function chatReturns(out: ChatReply): unknown[] {
  return arr(out.tools)
    .map(obj)
    .filter((t) => t.type === "return")
    .map((t) => t.content);
}
