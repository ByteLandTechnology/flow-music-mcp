// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Browser runtime bundle entry point that registers window.__flowMusicMcp once per document.

import { api, probeRoutes, readStream, upload } from "./api";
import { beginBinaryRead, closeBinaryRead, readBinaryChunk } from "./binary";
import { checkAuth } from "./check_auth";
import { musicDoctor } from "./music_doctor";
import { musicJobStep } from "./music_jobs";
import { musicQuery } from "./music_queries";
import { uuidV5 } from "./uuid";

/** Methods that the Rust engine calls through CDP `Runtime.evaluate`. */
interface MusicRuntime {
  /** Reports the sign-in state of the page. */
  checkAuth: typeof checkAuth;
  /** Sends one internal API request. */
  api: typeof api;
  /** Reads a job stream for a bounded time. */
  readStream: typeof readStream;
  /** Uploads one file as multipart form data. */
  upload: typeof upload;
  /** Opens one API resource for a transfer in chunks. */
  beginBinaryRead: typeof beginBinaryRead;
  /** Reads one chunk of an open transfer. */
  readBinaryChunk: typeof readBinaryChunk;
  /** Closes an open transfer. */
  closeBinaryRead: typeof closeBinaryRead;
  /** Reads the HTTP status of API routes without credentials. */
  probeRoutes: typeof probeRoutes;
  /** Computes a UUID version 5 value. */
  uuidV5: typeof uuidV5;
  /** Runs one bounded step of a queued music job (interface 1.1). */
  musicJobStep: typeof musicJobStep;
  /** Runs one immediate tool action (interface 1.1). */
  musicQuery: typeof musicQuery;
  /** Runs the live contract checks of `doctor` (interface 1.1). */
  musicDoctor: typeof musicDoctor;
}

declare global {
  interface Window {
    /** Runtime object that the Rust engine installs once per document. */
    __flowMusicMcp?: MusicRuntime;
  }
}

if (!window.__flowMusicMcp) {
  window.__flowMusicMcp = {
    checkAuth,
    api,
    readStream,
    upload,
    beginBinaryRead,
    readBinaryChunk,
    closeBinaryRead,
    probeRoutes,
    uuidV5,
    musicJobStep,
    musicQuery,
    musicDoctor,
  };
}
