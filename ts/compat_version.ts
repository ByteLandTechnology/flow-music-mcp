// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Version of this browser runtime package and of the interface that the Rust program calls.
// The flow-music-mcp-runtime repository is the source of the files in ts/. Change the files there first.

/**
 * Version `MAJOR.MINOR.PATCH` of the browser runtime package. Each package release increases it.
 * release-please changes this value in its release pull request. Do not change it by hand.
 */
export const COMPAT_VERSION = "1.0.0"; // x-release-please-version

/**
 * Interface version `MAJOR.MINOR` of `window.__flowMusicMcp` that this runtime implements.
 * Increase MINOR when a method is added. Increase MAJOR when a method or its arguments or results change.
 */
export const COMPAT_API = "1.1";
