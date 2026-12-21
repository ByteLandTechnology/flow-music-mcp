// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Keeps the lyrics texts of `music_lyrics` jobs, keyed by lyrics ID.
//
// A song plan needs the lyrics text, but a caller can give only the lyrics ID. The page
// storage keeps the texts, so that they stay after a page reload and a program restart.

/** Key of the lyrics texts in the local storage of the page. */
const STORAGE_KEY = "__flowMusicMcp.lyrics";

/** Maximum number of lyrics texts that the storage keeps. */
const LIMIT = 200;

/** Namespace UUID that the page uses for lyrics identifiers. */
export const LYRICS_NAMESPACE = "b8f9e3a1-7c2d-4f5e-9a8b-1c3d5e7f9a2b";

/** Stored lyrics texts, oldest first. */
type Entries = [string, string][];

/** Reads the stored entries. A storage that does not operate gives no entries. */
function load(): Entries {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "[]");
    return Array.isArray(parsed)
      ? parsed.filter(
          (e): e is [string, string] => Array.isArray(e) && typeof e[0] === "string" && typeof e[1] === "string",
        )
      : [];
  } catch {
    return [];
  }
}

/** Keeps the lyrics text of `lyricsId` for later song plans. */
export function rememberLyrics(lyricsId: string, lyrics: string): void {
  const entries = load().filter(([id]) => id !== lyricsId);
  entries.push([lyricsId, lyrics]);
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(entries.slice(-LIMIT)));
  } catch {
    // A full or blocked storage only loses the cache. The caller can give the text again.
  }
}

/** Returns the stored lyrics text of `lyricsId`, or null. */
export function knownLyrics(lyricsId: string): string | null {
  return load().find(([id]) => id === lyricsId)?.[1] ?? null;
}
