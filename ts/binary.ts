// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Streams one API resource to the host in small CDP replies.
//
// One CDP reply above 16 MiB closes the host connection. Thus the page keeps the response
// stream and gives the host one bounded chunk for each call.
//
// The page replaces `fetch` with a function that records each request. The response body of
// that function is not a byte stream, and a BYOB reader fails on it. Thus this module uses the
// default reader, which operates on the two types of stream, and keeps the bytes that do not
// go into one chunk.

import { API_BASE, authHeader } from "./api";

/** Maximum bytes in one decoded chunk. */
const CHUNK_BYTES = 262_144;
/** Maximum time that one call collects stream parts before it returns a chunk that is not full. */
const FILL_MS = 2_000;
/** Maximum number of open or opening transfers. */
const MAX_READERS = 2;
/** Maximum time until the response headers arrive. The server can convert the file first. */
const OPEN_MS = 300_000;
/** Maximum time between two reads, including a network read that does not continue. */
const IDLE_MS = 30_000;
/** Maximum lifetime of one transfer after the headers arrive. */
const TOTAL_MS = 900_000;

/** Headers of a transfer that stays in the page. */
export interface BinaryOpenResult {
  /** HTTP status code, or 0 when the runtime did not send the request. */
  status: number;
  /** Runtime error code when no request was sent. */
  error?: string;
  /** Transfer identifier. Empty when the response is not successful. */
  id: string;
  /** Value of the `Content-Type` response header. */
  contentType: string;
  /** Value of the `Content-Disposition` response header. */
  contentDisposition: string;
}

/** One bounded chunk of a transfer. */
export interface BinaryChunk {
  /** Base64 bytes of this chunk only. */
  b64: string;
  /** True when the stream has no more bytes. */
  eof: boolean;
  /** Total decoded bytes that the transfer returned. */
  size: number;
}

/** One response reader and its time limits. */
interface BinaryReader {
  /** Cancels the network request. */
  controller: AbortController;
  /** Default reader. The stream selects the size of each part. */
  reader: ReadableStreamDefaultReader<Uint8Array>;
  /** Bytes of the stream that the host did not receive yet. */
  pending: Uint8Array[];
  /** Number of bytes in `pending`. */
  buffered: number;
  /** True when the stream has no more parts. */
  ended: boolean;
  /** Byte limit of the transfer. */
  limit: number;
  /** Bytes that the host received. */
  size: number;
  /** Absolute end of the transfer lifetime. */
  deadline: number;
  /** Timer for the idle limit and the lifetime limit. */
  timer: ReturnType<typeof setTimeout>;
  /** True while a read is active, so that two calls do not read the same stream. */
  reading: boolean;
}

/** Transfers that have response headers. */
const readers = new Map<string, BinaryReader>();
/** Number of requests that wait for response headers. */
let opening = 0;

/** Cancels the transfer `id` and releases its reader. */
export async function closeBinaryRead(id: string): Promise<void> {
  const state = readers.get(id);
  if (!state) return;
  readers.delete(id);
  clearTimeout(state.timer);
  state.controller.abort();
  try {
    await state.reader.cancel();
  } catch {
    // A failed or cancelled stream can be closed already.
  } finally {
    state.reader.releaseLock();
  }
}

/** Starts the timer that releases a transfer when the host stops reading it. */
function touch(id: string, state: BinaryReader): void {
  clearTimeout(state.timer);
  const remaining = Math.max(0, state.deadline - Date.now());
  state.timer = setTimeout(() => {
    void closeBinaryRead(id);
  }, Math.min(IDLE_MS, remaining));
}

/** Opens the API resource at `path` and returns its headers and a transfer identifier. */
export async function beginBinaryRead(path: string, limit: number): Promise<BinaryOpenResult> {
  const closed = { id: "", contentType: "", contentDisposition: "" };
  const auth = authHeader();
  if (!auth.header) {
    return { status: 0, error: auth.error, ...closed };
  }
  if (!Number.isSafeInteger(limit) || limit <= 0) throw new Error("Invalid byte limit");
  if (readers.size + opening >= MAX_READERS) throw new Error("Transfer limit reached");
  opening += 1;
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), OPEN_MS);
  try {
    const resp = await fetch(API_BASE + path, {
      headers: { Authorization: auth.header },
      signal: controller.signal,
    });
    const headers = {
      contentType: resp.headers.get("content-type") ?? "",
      contentDisposition: resp.headers.get("content-disposition") ?? "",
    };
    if (!resp.ok || !resp.body) {
      clearTimeout(timer);
      await resp.body?.cancel().catch(() => undefined);
      return { status: resp.status, id: "", ...headers };
    }
    const length = Number(resp.headers.get("content-length"));
    if (Number.isFinite(length) && length > limit) {
      throw new Error("download_limit: The file exceeds the byte limit");
    }
    const id = crypto.randomUUID();
    const state: BinaryReader = {
      controller,
      reader: resp.body.getReader(),
      pending: [],
      buffered: 0,
      ended: false,
      limit,
      size: 0,
      deadline: Date.now() + TOTAL_MS,
      timer,
      reading: false,
    };
    readers.set(id, state);
    touch(id, state);
    return { status: resp.status, id, ...headers };
  } catch (error) {
    clearTimeout(timer);
    controller.abort();
    throw error;
  } finally {
    opening -= 1;
  }
}

/** Reads stream parts into `state` until one chunk is full, the stream ends, or `FILL_MS` go by. */
async function fillPending(id: string, state: BinaryReader): Promise<void> {
  const fillEnd = Date.now() + FILL_MS;
  while (!state.ended && state.buffered < CHUNK_BYTES) {
    if (state.buffered > 0 && Date.now() >= fillEnd) return;
    const { value, done } = await state.reader.read();
    state.controller.signal.throwIfAborted();
    if (done) {
      state.ended = true;
      return;
    }
    if (value.byteLength === 0) continue;
    state.pending.push(value);
    state.buffered += value.byteLength;
    if (state.size + state.buffered > state.limit) {
      throw new Error("download_limit: The file exceeds the byte limit");
    }
    touch(id, state);
  }
}

/** Removes at most `CHUNK_BYTES` from the start of the bytes that `state` keeps. */
function takeChunk(state: BinaryReader): Uint8Array {
  const bytes = new Uint8Array(Math.min(CHUNK_BYTES, state.buffered));
  let offset = 0;
  while (offset < bytes.byteLength) {
    const part = state.pending[0];
    if (!part) break;
    const count = Math.min(part.byteLength, bytes.byteLength - offset);
    bytes.set(part.subarray(0, count), offset);
    offset += count;
    if (count === part.byteLength) state.pending.shift();
    else state.pending[0] = part.subarray(count);
  }
  state.buffered -= offset;
  return bytes.subarray(0, offset);
}

/** Reads at most 256 KiB of the transfer `id`. */
export async function readBinaryChunk(id: string): Promise<BinaryChunk> {
  const state = readers.get(id);
  if (!state) throw new Error("The transfer is closed or expired");
  if (state.reading) throw new Error("The transfer has an active read");
  state.reading = true;
  touch(id, state);
  try {
    state.controller.signal.throwIfAborted();
    if (Date.now() >= state.deadline) throw new Error("The transfer exceeded its time limit");
    await fillPending(id, state);
    const bytes = takeChunk(state);
    const done = state.ended && state.buffered === 0;
    state.size += bytes.byteLength;
    const parts: string[] = [];
    for (let offset = 0; offset < bytes.byteLength; offset += 0x4000) {
      parts.push(String.fromCharCode(...bytes.subarray(offset, offset + 0x4000)));
    }
    const result = { b64: btoa(parts.join("")), eof: done, size: state.size };
    if (done) await closeBinaryRead(id);
    else touch(id, state);
    return result;
  } catch (error) {
    await closeBinaryRead(id);
    throw error;
  } finally {
    state.reading = false;
  }
}
