// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Builds the Producer tool arguments in the same way as the compose, edit, and video forms
// of the page.
//
// For most models, the page sends `audio__create_song`: BPM goes into the sound prompt, the
// length goes into the lyrics as an `[End - m:ss]` marker, and the lyrics identifier is the
// UUID version 5 of the lyrics text. When the selected model uses song plans, the page sends
// the sound prompt, the BPM, and the length as one user intent, and the lyrics as text.

import { knownLyrics, LYRICS_NAMESPACE } from "./music_lyrics";
import { invalid, num, obj, text } from "./music_protocol";
import { uuidV5 } from "./uuid";

/** Lyrics text that marks an instrumental song. */
const INSTRUMENTAL = "[Instrumental]";

/** Prompt strength that the page sends for a new song, an extend, and a replace. */
const FULL_PROMPT_STRENGTH = 1.0;

/** Default cover strength that the page uses. */
const DEFAULT_COVER_STRENGTH = 0.5;

/** Lowest prompt strength that the page sends for a cover song plan. */
const MIN_COVER_STRENGTH = 0.01;

/** Seconds before the end of the clip where a song plan extend starts by default. */
const EXTEND_OVERLAP_S = 2.0;

/** Default length of new audio for "extend" in seconds. */
const DEFAULT_EXTEND_S = 30.0;

/** Approximate credits per second of a "music" video, as the page estimates them. */
const MUSIC_VIDEO_CREDITS_PER_S = 12.5;

/** Arguments of one song plan generation. */
export interface SongPlan {
  /** Arguments of `lyria__write_song_plan`. */
  plan_args: Record<string, unknown>;
  /** Prompt strength for `lyria__generate_song`. */
  prompt_strength: number;
  /** Seed for repeatable results. */
  seed: number | null;
  /** Edit instruction, if any. */
  instruction: string | null;
  /** Image ID of the prompt image, if any. */
  image_id: string | null;
}

/** Formats `seconds` as `m:ss`. */
function formatLength(seconds: number): string {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

/** Returns a positive whole number from `value`, or 0. */
function positive(value: unknown): number {
  const n = num(value);
  return n !== null && n > 0 ? Math.trunc(n) : 0;
}

/** Builds the `lyria__write_song_plan` arguments. The page omits empty lyrics and titles. */
function planArgs(
  intent: string,
  references: string[],
  regions: unknown[],
  lyrics: string | null,
  title: string | null,
): Record<string, unknown> {
  const args: Record<string, unknown> = { user_intent: intent, reference_clip_ids: references };
  if (lyrics && lyrics.trim()) args.lyrics = lyrics;
  args.region_edits = regions;
  if (title && title.trim()) args.title = title.trim();
  return args;
}

/** Builds the `lyria__generate_song` arguments. The page omits empty values. */
export function generateSongArgs(plan: SongPlan, songPlanId: string): Record<string, unknown> {
  const args: Record<string, unknown> = { song_plan_id: songPlanId, prompt_strength: plan.prompt_strength };
  if (plan.seed !== null) args.seed = plan.seed;
  if (plan.instruction) args.instruction = plan.instruction;
  if (plan.image_id) args.image_id = plan.image_id;
  return args;
}

/** Builds the `audio__create_song` arguments and the lyrics map for `input` (music_generate). */
export async function createSongArgs(
  input: Record<string, unknown>,
): Promise<{ args: Record<string, unknown>; lyrics_map: Record<string, string> }> {
  const instrumental = input.instrumental === true;
  let lyrics = instrumental ? INSTRUMENTAL : (text(input.lyrics) ?? "");
  const length = positive(input.length_s);
  if (length > 0) {
    const marker = `[End - ${formatLength(length)}]`;
    lyrics = lyrics ? `${lyrics}\n${marker}` : marker;
  }
  let sound = text(input.prompt) ?? "";
  const bpm = positive(input.bpm);
  if (bpm > 0) sound = sound ? `${sound}, ${bpm} bpm` : `${bpm} bpm`;
  if (!sound && !lyrics) invalid("Give a sound prompt or lyrics");
  const lyricsMap: Record<string, string> = {};
  const givenId = instrumental ? null : text(input.lyrics_id);
  let lyricsId = "";
  if (givenId) {
    lyricsId = givenId;
  } else if (lyrics && lyrics !== INSTRUMENTAL) {
    lyricsId = await uuidV5(lyrics, LYRICS_NAMESPACE);
    lyricsMap[lyricsId] = lyrics;
  }
  return {
    args: {
      sound_prompt: sound,
      lyrics_id: lyricsId,
      title: text(input.title) ?? "Untitled",
      seed: num(input.seed),
      image_id: input.image_id ?? null,
    },
    lyrics_map: lyricsMap,
  };
}

/** Builds the song plan for a new song (music_generate) in the same way as the compose form. */
export function createSongPlan(input: Record<string, unknown>): SongPlan {
  const instrumental = input.instrumental === true;
  const givenId = text(input.lyrics_id);
  let lyrics: string;
  if (givenId && instrumental) {
    lyrics = "";
  } else if (givenId) {
    const known = knownLyrics(givenId);
    if (known === null) {
      invalid(
        `The model writes a song plan from lyrics text, and the runtime has no text for lyrics ID ${givenId}; give the lyrics text in 'lyrics'`,
      );
    }
    lyrics = known;
  } else {
    lyrics = typeof input.lyrics === "string" ? input.lyrics : "";
  }
  const hasLyrics = !instrumental && lyrics.trim() !== "";
  const bpm = positive(input.bpm);
  const length = positive(input.length_s);
  const parts = [
    text(input.prompt) ?? "",
    bpm > 0 ? `${bpm} bpm` : "",
    length > 0 ? `length ${formatLength(length)}` : "",
    instrumental ? "instrumental, no vocals" : "",
  ].filter((p) => p);
  const intent = parts.join(", ") || (hasLyrics ? "A song with these lyrics" : "A new song");
  return {
    plan_args: planArgs(intent, [], [], hasLyrics ? lyrics : null, text(input.title)),
    prompt_strength: FULL_PROMPT_STRENGTH,
    seed: num(input.seed),
    instruction: null,
    image_id: text(input.image_id),
  };
}

/** Edit actions of music_edit. */
export const EDIT_ACTIONS = ["extend", "replace", "cover"] as const;

/** One edit action. */
export type EditAction = (typeof EDIT_ACTIONS)[number];

/** Returns the checked edit action of `input`. */
export function editAction(input: Record<string, unknown>): EditAction {
  const action = EDIT_ACTIONS.find((a) => a === input.action);
  if (!action) invalid(`Unknown edit action '${String(input.action)}'. Use extend, replace, or cover.`);
  return action;
}

/** Default instruction and recipe node type of each edit action. */
const EDIT_NODES: Record<EditAction, [string, string]> = {
  extend: ["ExtendSection", "Extend audio"],
  replace: ["ReplaceSection", "Replace section"],
  cover: ["CoverSong", "Cover song"],
};

/** Returns the checked regions of a "replace" edit. */
function replaceRegions(input: Record<string, unknown>): { start_s: number; end_s: number }[] {
  const regions = Array.isArray(input.regions) ? input.regions.map(obj) : [];
  if (regions.length === 0) invalid('Action "replace" needs at least one region');
  return regions.map((r) => {
    const start = num(r.start_s);
    const end = num(r.end_s);
    if (start === null || end === null || !(end > start) || start < 0) {
      invalid("Each region needs 0 <= start_s < end_s");
    }
    return { start_s: start, end_s: end };
  });
}

/** Returns the checked cover strength. */
function coverStrength(input: Record<string, unknown>): number {
  const strength = num(input.strength) ?? DEFAULT_COVER_STRENGTH;
  if (strength < 0 || strength > 1) invalid("strength must be between 0 and 1");
  return strength;
}

/** Returns the checked length of new audio of an "extend" edit. */
function extendSeconds(input: Record<string, unknown>): number {
  const extend = num(input.extend_s) ?? DEFAULT_EXTEND_S;
  if (!(extend > 0)) invalid("extend_s must be greater than 0");
  return extend;
}

/** Checks the edit values of `input` before any request. */
export function checkEdit(input: Record<string, unknown>): void {
  const action = editAction(input);
  if (!text(input.clip_id)) invalid("music_edit needs 'clip_id'");
  if (action === "extend") extendSeconds(input);
  if (action === "replace") replaceRegions(input);
  if (action === "cover") coverStrength(input);
}

/** Builds the recipe of a music_edit for models without song plans. */
export function editRecipe(input: Record<string, unknown>, title: string): Record<string, unknown> {
  const action = editAction(input);
  const [nodeType, defaultInstruction] = EDIT_NODES[action];
  const instruction = text(input.instruction) ?? defaultInstruction;
  const node: Record<string, unknown> = {
    node_type: nodeType,
    input_ids: ["input"],
    output_ids: ["processing"],
    instruction,
    seed: num(input.seed),
  };
  if (action === "extend") {
    node.extend_s = extendSeconds(input);
    node.extend_from_s = num(input.extend_from_s);
  } else if (action === "replace") {
    node.masks = replaceRegions(input);
  } else {
    node.strength = coverStrength(input);
  }
  return {
    nodes: [
      { node_type: "Input", clip_id: input.clip_id, input_ids: [], output_ids: ["input"] },
      node,
      { node_type: "Output", input_ids: ["processing"], output_ids: ["output"], title, generate_image: true },
    ],
    instruction,
  };
}

/**
 * Builds the song plan of a music_edit in the same way as the page.
 *
 * The source clip is the reference clip. An extend changes the region from its start point for
 * `extend_s` seconds; the default start point is two seconds before the end of the clip.
 */
export function editSongPlan(
  input: Record<string, unknown>,
  durationS: number | null,
  title: string,
): SongPlan {
  const action = editAction(input);
  const instruction = text(input.instruction);
  const intent = instruction ?? EDIT_NODES[action][1];
  let regions: unknown[] = [];
  if (action === "replace") {
    regions = replaceRegions(input);
  } else if (action === "extend") {
    const extend = extendSeconds(input);
    const from = num(input.extend_from_s);
    let start: number;
    if (from !== null) {
      start = from;
    } else if (durationS !== null) {
      start = Math.max(durationS - EXTEND_OVERLAP_S, 0);
    } else {
      invalid(`The length of clip ${String(input.clip_id)} is not known; give 'extend_from_s'`);
    }
    regions = [{ start_s: start, end_s: start + extend }];
  }
  return {
    plan_args: planArgs(intent, [String(input.clip_id)], regions, null, title),
    prompt_strength: action === "cover" ? Math.max(coverStrength(input), MIN_COVER_STRENGTH) : FULL_PROMPT_STRENGTH,
    seed: num(input.seed),
    instruction,
    image_id: null,
  };
}

/** Builds the proposal inputs of a "music" video from `input` (music_video create). */
export function musicVideoInputs(input: Record<string, unknown>): Record<string, unknown> {
  const length = num(input.length_s) ?? 30;
  if (!(length > 0)) invalid("length_s must be greater than 0");
  const start = num(input.start_s) ?? 0;
  if (start < 0) invalid("start_s must not be negative");
  const aspect = typeof input.aspect_ratio === "string" ? input.aspect_ratio : "9:16";
  if (aspect !== "9:16" && aspect !== "16:9") invalid("aspect_ratio must be 9:16 or 16:9");
  return {
    aspect_ratio: aspect,
    clip_id: input.clip_id,
    duration_s: length,
    render_lyrics: input.show_lyrics === true,
    resolution: "720p",
    start_s: start,
    style_image_url: text(input.style_image_url),
    user_message: text(input.instructions) ?? "",
  };
}

/** Returns the credit estimate of a "music" video with `inputs`, as the page computes it. */
export function musicVideoEstimate(inputs: Record<string, unknown>): number {
  return Math.max(0, Math.ceil((num(inputs.duration_s) ?? 0) * MUSIC_VIDEO_CREDITS_PER_S));
}

/** Returns the video kind of `input`: "music" (default) or "social". */
export function videoKind(input: Record<string, unknown>): "music" | "social" {
  const kind = input.kind ?? "music";
  if (kind !== "music" && kind !== "social") invalid(`Unknown video kind '${String(kind)}'. Use music or social.`);
  return kind;
}
