// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Reads the model list of the model selector and selects the model in the same way as the page.

import { get } from "./music_http";
import { invalid, obj, RuntimeFailure } from "./music_protocol";

/**
 * Model names for which the page uses the song plan tools.
 *
 * When one of these models is selected, the page makes and edits songs with
 * `lyria__write_song_plan` and `lyria__generate_song`. For all other models, the page uses
 * `audio__create_song` and recipes with `audio__render_edit`.
 */
const SONG_PLAN_MODELS = ["Lyria 4"];

/** Milliseconds for which a model list stays in use. */
const MODEL_CACHE_MS = 600_000;

/** One model of the model selector. */
export interface ModelEntry {
  /** Public name of the model. The page sends this name as the selected model. */
  name: string;
  /** True when the site marks the model as the default model. */
  is_default: boolean;
}

/** Model list from the last read, with the time of the read. */
let cache: { at: number; models: ModelEntry[] } | null = null;

/**
 * Collects the model records in `value`.
 *
 * A model record is an object with a `public_name` string. The search reads nested objects and
 * arrays, because the response layout is not a part of the contract.
 */
export function collectModels(value: unknown, found: ModelEntry[] = []): ModelEntry[] {
  if (Array.isArray(value)) {
    for (const child of value) collectModels(child, found);
  } else if (typeof value === "object" && value !== null) {
    const record = obj(value);
    if (typeof record.public_name === "string") {
      found.push({ name: record.public_name, is_default: record.is_default === true });
    } else {
      for (const child of Object.values(record)) collectModels(child, found);
    }
  }
  return found;
}

/** Returns the model with the default mark, or the first model, as the page does. */
export function defaultModel(models: ModelEntry[]): ModelEntry | null {
  return models.find((m) => m.is_default) ?? models[0] ?? null;
}

/** Reads the model list without the cache. */
export async function readModels(): Promise<ModelEntry[]> {
  const models = collectModels(await get("/models"));
  if (models.length === 0) {
    throw new RuntimeFailure("model_list_empty", "GET /models shows no record with a `public_name`", {
      retryable: true,
    });
  }
  cache = { at: Date.now(), models };
  return models;
}

/** Returns the model list from the cache when it is recent, or reads it again. */
export async function models(): Promise<ModelEntry[]> {
  if (cache && Date.now() - cache.at < MODEL_CACHE_MS) {
    return cache.models;
  }
  return readModels();
}

/**
 * Returns the model name to send with Producer requests.
 *
 * `requested` is a model name from the tool parameters. The comparison ignores letter case.
 * Without it, the function returns the default model of the site.
 */
export async function selectModel(requested: unknown): Promise<string> {
  const list = await models();
  const wanted = typeof requested === "string" ? requested.trim() : "";
  if (wanted) {
    const match = list.find((m) => m.name.toLowerCase() === wanted.toLowerCase());
    if (!match) {
      invalid(`The model list does not hold '${wanted}'; models: ${list.map((m) => m.name).join(", ")}`);
    }
    return match.name;
  }
  const chosen = defaultModel(list);
  if (!chosen) invalid("GET /models shows no model");
  return chosen.name;
}

/** Returns true when the page uses the song plan tools for `model`. */
export function usesSongPlan(model: string): boolean {
  return SONG_PLAN_MODELS.includes(model);
}

/** Returns the Producer tool names that songs use with `model`, for a status text. */
export function songTools(model: string): string {
  return usesSongPlan(model)
    ? "lyria__write_song_plan and lyria__generate_song"
    : "audio__create_song and audio__render_edit";
}
