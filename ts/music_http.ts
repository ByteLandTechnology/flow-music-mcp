// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Sends one internal API request for the music methods and converts each problem into a
// runtime failure with a stable code.

import { api, readStream, upload, type ApiResult, type StreamResult } from "./api";
import { RuntimeFailure, invalid, obj } from "./music_protocol";

/** Maximum number of characters of an error body in a failure message. */
const ERROR_EXCERPT_CHARS = 600;

/** Characters that an ID in an API path can have. */
const ID_PATTERN = /^[A-Za-z0-9_-]{1,200}$/;

/** Returns `id` for one API path segment, or fails when it can select another route. */
export function seg(id: unknown, field: string): string {
  if (typeof id !== "string" || !ID_PATTERN.test(id)) {
    invalid(`Invalid ${field} '${String(id)}'. IDs may hold only letters, digits, '-', and '_'.`);
  }
  return encodeURIComponent(id);
}

/** Returns `path` with the query parameters `params`. */
export function withQuery(path: string, params: Record<string, string | number | boolean>): string {
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    query.set(key, String(value));
  }
  return `${path}?${query}`;
}

/** Formats a short error text from an API error body. */
export function errorExcerpt(body: unknown): string {
  const record = obj(body);
  const raw = record.message ?? record.detail ?? body;
  const textValue = typeof raw === "string" ? raw : JSON.stringify(raw);
  return (textValue ?? "").slice(0, ERROR_EXCERPT_CHARS);
}

/** Fails when the runtime did not send the request because the session is not usable. */
function checkSession(error: string | undefined, status: number): void {
  if (error === "signed_out") {
    throw new RuntimeFailure("signed_out", "Not signed in to Google Flow Music.", { sent: false });
  }
  if (error === "token_expired" || status === 401) {
    throw new RuntimeFailure("token_expired", "The session token expired.", { sent: false, retryable: true });
  }
}

/** Fails for a response that is not successful, and returns the body of a successful one. */
function checked(label: string, res: ApiResult): unknown {
  checkSession(res.error, res.status);
  if (res.status < 200 || res.status >= 300) {
    throw new RuntimeFailure(
      `http_${res.status}`,
      `Google Flow Music API ${label} returned HTTP ${res.status}: ${errorExcerpt(res.body)}`,
      { retryable: true, confirmed: res.status >= 400 && res.status < 500 },
    );
  }
  return res.body;
}

/** Runs `send` and converts a network error into a retryable failure. */
async function guarded<T>(label: string, send: () => Promise<T>): Promise<T> {
  try {
    return await send();
  } catch (err) {
    if (err instanceof RuntimeFailure) {
      throw err;
    }
    const message = err instanceof Error ? err.message : String(err);
    throw new RuntimeFailure("network", `Google Flow Music API ${label} failed: ${message}`, { retryable: true });
  }
}

/** Sends `method` to `path` and returns the body of a successful response. */
export async function request(method: string, path: string, body?: unknown): Promise<unknown> {
  const label = `${method} ${path.split("?")[0]}`;
  const res = await guarded(label, () => api(method, path, body));
  return checked(label, res);
}

/** Sends a GET request to `path`. */
export function get(path: string): Promise<unknown> {
  return request("GET", path);
}

/** Sends a POST request with a JSON body to `path`. */
export function post(path: string, body: unknown): Promise<unknown> {
  return request("POST", path, body);
}

/** Uploads one file as multipart form data and returns the body of a successful response. */
export async function uploadForm(
  path: string,
  field: string,
  fileName: string,
  mimeType: string,
  base64: string,
  fields: Record<string, string>,
): Promise<unknown> {
  const label = `POST ${path}`;
  const res = await guarded(label, () => upload(path, field, fileName, mimeType, base64, fields));
  return checked(label, res);
}

/** Reads the stream of `jobId` after `lastId` for at most `maxMs` milliseconds. */
export async function streamSlice(
  jobId: string,
  lastId: string,
  maxMs: number,
  toolProgress: boolean,
): Promise<StreamResult> {
  const label = "GET /messages/stream";
  const res = await guarded(label, () => readStream(jobId, lastId, maxMs, toolProgress));
  checkSession(res.error, res.status);
  if (res.status >= 400) {
    throw new RuntimeFailure(`http_${res.status}`, `Job stream ${jobId} returned HTTP ${res.status}`, {
      retryable: true,
    });
  }
  return res;
}
