// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Reads clip (song) records, gives their summaries, and finds their files.

import { post } from "./music_http";
import { arr, invalid, num, obj, str, RuntimeFailure, type DownloadItem } from "./music_protocol";

/** Audio formats that the tools can save. */
export const AUDIO_FORMATS = ["m4a", "wav", "mp3"] as const;

/** One audio format. */
export type AudioFormat = (typeof AUDIO_FORMATS)[number];

/** Value of `duration.status` in a clip record when the audio is complete. */
const CLIP_COMPLETED = "completed";

/** Values of `duration.status` that mean that the clip failed. */
const CLIP_FAILED = ["failed", "error"];

/** Returns the normalized audio format, or fails for an unknown format. */
export function audioFormat(raw: unknown): AudioFormat {
  const wanted = (typeof raw === "string" && raw.trim() ? raw : "m4a").trim().toLowerCase();
  const found = AUDIO_FORMATS.find((f) => f === wanted);
  if (!found) invalid(`Unknown audio format '${wanted}'. Use m4a, wav, or mp3.`);
  return found;
}

/** Reads the clip records of `ids`, in the order of `ids`. Missing records are left out. */
export async function fetchClips(ids: string[]): Promise<Record<string, unknown>[]> {
  if (ids.length === 0) return [];
  const map = obj(obj(await post("/clips", { clip_ids: ids })).clips);
  return ids.map((id) => map[id]).filter((c) => c !== null && c !== undefined).map(obj);
}

/** Returns the status of the `duration` field of a clip record. */
export function durationStatus(clip: Record<string, unknown>): string {
  return str(obj(clip.duration).status) ?? "";
}

/** Returns the measured length of `clip` in seconds when its status is "completed", as the page does. */
export function clipDuration(clip: Record<string, unknown>): number | null {
  const duration = obj(clip.duration);
  if (duration.status !== CLIP_COMPLETED) return null;
  const raw = duration.value;
  const value = typeof raw === "string" ? Number.parseFloat(raw.trim()) : num(raw);
  return value !== null && Number.isFinite(value) && value > 0 ? value : null;
}

/** Builds a compact clip summary for tool results. */
export function clipSummary(raw: unknown): Record<string, unknown> {
  const clip = obj(raw);
  const value = obj(clip.duration).value;
  const parsed = typeof value === "string" ? Number.parseFloat(value) : num(value);
  const duration = parsed !== null && Number.isFinite(parsed) ? Math.round(parsed * 10) / 10 : null;
  const op = obj(clip.operation);
  return {
    id: clip.id ?? null,
    title: clip.title ?? null,
    type: clip.op_type ?? null,
    duration_s: duration,
    status: durationStatus(clip),
    privacy: clip.privacy ?? null,
    lyrics: obj(obj(clip.lyrics).value).text ?? null,
    sound_prompt: op.sound_prompt ?? null,
    session_id: op.conversation_id ?? null,
    audio_url: clip.audio_url ?? null,
    wav_url: clip.wav_url ?? null,
    image_url: clip.image_url ?? null,
    video_url: clip.video_url ?? null,
    created_at: clip.created_at ?? null,
  };
}

/** Readiness of a set of clips. */
export interface ClipsReadiness {
  /** True when every clip has completed audio. */
  ready: boolean;
  /** Clip records in the order of the IDs. */
  clips: Record<string, unknown>[];
}

/** Reads the clips `ids` once, fails when one failed, and tells if all are ready. */
export async function clipsReadiness(ids: string[]): Promise<ClipsReadiness> {
  let clips: Record<string, unknown>[];
  try {
    clips = await fetchClips(ids);
  } catch (err) {
    if (err instanceof RuntimeFailure) {
      throw new RuntimeFailure(err.code, `Polling clip status failed: ${err.message}`, {
        sent: err.sent,
        retryable: true,
      });
    }
    throw err;
  }
  const bad = clips.find((c) => CLIP_FAILED.includes(durationStatus(c)));
  if (bad) {
    throw new RuntimeFailure("clip_failed", `Clip ${str(bad.id) ?? "?"} failed to render`, { confirmed: false });
  }
  const ready =
    clips.length === ids.length &&
    clips.every((c) => durationStatus(c) === CLIP_COMPLETED && typeof c.audio_url === "string");
  return { ready, clips };
}

/** Returns the session (conversation) ID of a clip record. */
export function clipSession(clip: Record<string, unknown>): string | null {
  return str(obj(clip.operation).conversation_id);
}

/** Returns the common download fields of `clip`. */
function clipItem(clip: Record<string, unknown>): Omit<DownloadItem, "kind" | "media"> {
  const id = str(clip.id);
  if (!id) throw new RuntimeFailure("bad_record", "Clip record has no id", { retryable: false });
  return {
    id,
    name: str(clip.title) ?? id,
    prompt: str(obj(clip.operation).sound_prompt),
    session_id: clipSession(clip),
    created_at: str(clip.created_at),
  };
}

/** Builds the download item for the audio of `clip` in `format`. */
export function clipAudioItem(clip: Record<string, unknown>, format: AudioFormat): DownloadItem {
  const base = clipItem(clip);
  const kind = clip.op_type === "audio__split_stems" ? "stem" : "audio";
  if (format === "mp3") {
    return { ...base, kind, media: "audio", api_path: `/download/audio/${encodeURIComponent(base.id)}?format=mp3` };
  }
  const url = str(format === "wav" ? clip.wav_url : clip.audio_url);
  if (!url) {
    throw new RuntimeFailure("no_file", `Clip ${base.id} has no ${format === "wav" ? "WAV" : "audio"} file yet`);
  }
  return { ...base, kind, media: "audio", url };
}

/** Builds the download item of the video of `clip`, or null when it has none. */
export function clipVideoItem(clip: Record<string, unknown>): DownloadItem | null {
  const url = str(clip.video_url);
  return url ? { ...clipItem(clip), kind: "video", media: "video", url } : null;
}

/** Builds the download item of the cover image of `clip`, or null when it has none. */
export function clipImageItem(clip: Record<string, unknown>): DownloadItem | null {
  const url = str(clip.image_url);
  return url ? { ...clipItem(clip), kind: "image", media: "image", url } : null;
}

/** Builds the audio download items of `clips`. A clip without a file gives an error text. */
export function clipAudioItems(
  clips: Record<string, unknown>[],
  format: AudioFormat,
): { items: DownloadItem[]; errors: string[] } {
  const items: DownloadItem[] = [];
  const errors: string[] = [];
  for (const clip of clips) {
    try {
      items.push(clipAudioItem(clip, format));
    } catch (err) {
      errors.push(err instanceof Error ? err.message : String(err));
    }
  }
  return { items, errors };
}

/** Returns the clip IDs in Producer tool return contents, in order and without duplicates. */
export function clipIdsIn(contents: unknown[]): string[] {
  const out: string[] = [];
  const add = (v: unknown) => {
    if (typeof v === "string" && v && !out.includes(v)) out.push(v);
  };
  for (const content of contents) {
    const c = obj(content);
    add(c.clip_id);
    add(c.clip_id_b);
    add(c.result_clip_id);
    for (const key of ["clip_outputs", "stems"]) {
      for (const item of arr(c[key])) add(obj(item).clip_id);
    }
  }
  return out;
}
