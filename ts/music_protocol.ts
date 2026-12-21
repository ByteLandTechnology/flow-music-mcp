// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Result shapes of the methods that flow-music-mcp 1.7.0 and later call, and the error type
// that the runtime gives to the Rust program.
//
// The Rust program knows only these shapes. All knowledge about the Google Flow Music API
// (paths, tool names, fields, and states) stays in the runtime, so a new runtime package can
// follow a front-end change without a new flow-music-mcp release.

/** Version of the result shapes of `musicJobStep`, `musicQuery`, and `musicDoctor`. */
export const SCHEMA = 1;

/** Options of a runtime failure. */
export interface FailureOptions {
  /** False when the runtime sent no request to the server in this call. */
  sent?: boolean;
  /** True when the same call can run again without a new effect on the server. */
  retryable?: boolean;
  /** True when Google Flow Music gave proof that it did not do the work. */
  confirmed?: boolean;
}

/** Error with a stable code that the runtime reports to the Rust program. */
export class RuntimeFailure extends Error {
  /** Stable error code, for example `signed_out`, `invalid_argument`, or `http_500`. */
  readonly code: string;
  /** False when the runtime sent no request in this call. */
  readonly sent: boolean;
  /** True when the call can run again. */
  readonly retryable: boolean;
  /** True when the server gave proof that it did not do the work. */
  readonly confirmed: boolean;

  constructor(code: string, message: string, options: FailureOptions = {}) {
    super(message);
    this.code = code;
    this.sent = options.sent ?? true;
    this.retryable = options.retryable ?? false;
    this.confirmed = options.confirmed ?? false;
  }
}

/** Throws a failure with code `invalid_argument`. Nothing was sent. */
export function invalid(message: string): never {
  throw new RuntimeFailure("invalid_argument", message, { sent: false });
}

/** Converts any thrown value into a runtime failure. */
export function asFailure(err: unknown): RuntimeFailure {
  if (err instanceof RuntimeFailure) {
    return err;
  }
  const message = err instanceof Error ? err.message : String(err);
  // A network error can occur after the server received the request, so `sent` stays true.
  return new RuntimeFailure("runtime_error", message, { retryable: true });
}

/** One file that the Rust program downloads and indexes. */
export interface DownloadItem {
  /** Clip or video ID. */
  id: string;
  /** Index kind: `audio`, `stem`, `video`, or `image`. */
  kind: "audio" | "stem" | "video" | "image";
  /** Media family that the file must contain. */
  media: "audio" | "video" | "image";
  /** Display name, for example the song title. */
  name: string;
  /** Public HTTPS URL that needs no session. */
  url?: string;
  /** Internal API path below the API base that needs the session of the page. */
  api_path?: string;
  /** Prompt text, if known. */
  prompt?: string | null;
  /** Session (conversation) ID, if known. */
  session_id?: string | null;
  /** Creation time, if known. */
  created_at?: string | null;
}

/** Fields that a failed result has. */
export interface FailedFields {
  /** Stable error code. */
  code: string;
  /** Message for the caller. */
  message: string;
  /** False when nothing was sent in this call. */
  sent: boolean;
  /** True when the call can run again. */
  retryable: boolean;
  /** True when the server gave proof that it did not do the work. */
  confirmed: boolean;
}

/** Returns the fields of a failed result for `err`. */
export function failedFields(err: unknown): FailedFields {
  const f = asFailure(err);
  return { code: f.code, message: f.message, sent: f.sent, retryable: f.retryable, confirmed: f.confirmed };
}

/** Returns `value` as an object, or an empty object. */
export function obj(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

/** Returns `value` as an array, or an empty array. */
export function arr(value: unknown): unknown[] {
  return Array.isArray(value) ? value : [];
}

/** Returns `value` as a non-empty string, or null. */
export function str(value: unknown): string | null {
  return typeof value === "string" && value !== "" ? value : null;
}

/** Returns `value` as a trimmed non-empty string, or null. */
export function text(value: unknown): string | null {
  return typeof value === "string" && value.trim() !== "" ? value.trim() : null;
}

/** Returns `value` as a finite number, or null. */
export function num(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

/** Returns `value` as a boolean, or `fallback`. */
export function bool(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

/** Returns `value` as a string list without empty items. */
export function strList(value: unknown): string[] {
  return arr(value).filter((v): v is string => typeof v === "string" && v !== "");
}

/** Returns the integer `value` limited to `min`..`max`, or `fallback` when it is not a number. */
export function clampInt(value: unknown, fallback: number, min: number, max: number): number {
  const n = num(value);
  return Math.min(max, Math.max(min, n === null ? fallback : Math.trunc(n)));
}
