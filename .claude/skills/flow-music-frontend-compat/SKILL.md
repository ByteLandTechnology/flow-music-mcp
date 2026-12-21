---
name: flow-music-frontend-compat
description: Use when a flowmusic.app front-end update breaks flow-music-mcp, when `music_status` with `probe` or `doctor` shows a sign-in or API failure that a restart does not fix, or when a user asks to check compatibility with a new Google Flow Music front end. Gives the procedure to check the runtime, the session cookie, the internal API paths and response shapes, and to fix and release.
---

# Fix Google Flow Music front-end compatibility

Google Flow Music (`https://www.flowmusic.app`) can change its front end and its internal API without notice. `flow-music-mcp` does not read minified names from the page bundle. It depends on these items only:

- The Supabase session cookie `sb-sb-auth-token` (one value or numbered chunks) on `www.flowmusic.app`. `ts/session.ts` reads it.
- The internal API base `/__api` and the Bearer access token. `ts/api.ts` sends the requests.
- The fixed API paths, request bodies, and response shapes in the runtime modules `ts/music_*.ts`.
- The Producer tool names and the server-sent event format of job streams.

The Rust code in `src/` knows none of these items except the cookie name (sign-in window) and the site origin. Thus almost each fix changes only `ts/`, and a signed runtime release delivers it without a new `flow-music-mcp` version (section 7).

This skill is the procedure to find the item that changed, fix it, and release.

Write all English text in ASD-STE100. Obey `AGENTS.md`. Put test tools, scripts, captured responses, and test data outside the repository.

## 1. Confirm that the code is the problem

1. Find the running server version. Run `flow-music-mcp --version` and `ps` for the `flow-music-mcp serve` process. The MCP client caches the `npx @flow-music-mcp/cli` package. A cached old version can fail after a fix is released, and the fix is a restart (`/mcp` reconnect, or delete the `~/.npm/_npx/<hash>` directory). Do not change code before this check.
2. Run `flow-music-mcp doctor --json`. Read the `chrome`, `home`, `instance-lock`, and `sign-in` checks. A `fail` on `chrome`, `home`, or `instance-lock` is a local problem, not a front-end change. While a server holds the lock of the home directory, `instance-lock` shows `warn` and `sign-in` shows `skip`. Then use step 3 for the sign-in state.
3. Call `music_status` with `{"probe": true}`. Read `account.auth` (`signed_in`, `has_session`, `token_expired`, `status`), `account.credits`, and `account.plan`.
4. Use this table to find the next step:

| Symptom | Probable cause | Section |
| --- | --- | --- |
| `has_session: false` right after a successful `music_login` | Cookie name or cookie format changed | 4.1 |
| `has_session: true`, `status` is 401 or 403 after a page reload | Token field or auth header changed | 4.1 |
| `status` is 404 on `GET /users/me` | API base or path changed | 4.2 |
| `credits` or `plan` is `null`, sign-in is `ok` | `/billing/*` path or the `data` envelope changed | 4.2 |
| `no_job_id: ...` | `/producer/tool-call` or `/conversation` body or response changed | 4.3 |
| `no_tool_result: ...`, `producer_error: ...`, or `outcome_unknown: Timed out ...` | Stream event names, `parts`, or `tool_call_id` changed | 4.3 |
| `tool_failed: Producer tool <name> returned status ...` | Tool name or tool arguments changed | 4.3 |
| `no_file: Clip ... has no audio file yet` for a complete song | Clip record fields changed | 4.4 |
| `no_session_id: ...` | `/conversation/create` changed | 4.3 |
| Only one tool fails with `http_4xx: ...` | One path or one request body changed | 4.2 |
| `Runtime result has schema ...` or `bad_state: ...` | The host and the runtime do not agree on the interface | 2 |

Errors from the runtime start with a code (`code: message`). `src/jobs.rs` adds a note when a failed step possibly started a job.

## 2. Where the contract lives

- `ts/session.ts`: the session cookie name, the `base64-` prefix, the chunk order, and the fields `access_token`, `expires_at`, `user.id`, and `user.email`.
- `ts/api.ts`: `API_BASE`, the `Authorization` header, the stream URL `/messages/<job_id>/stream` with `last_id` and `tool_progress`, the event fields `id`, `event`, and `data`, and the end events `final` and `error`.
- `ts/check_auth.ts`: the sign-in check with `GET /users/me`.
- `ts/index.ts`: the `window.__flowMusicMcp` object. `src/` calls `checkAuth`, `musicJobStep`, `musicQuery`, `musicDoctor`, `beginBinaryRead`, `readBinaryChunk`, and `closeBinaryRead` by name. Keep the old methods `api`, `readStream`, `upload`, `probeRoutes`, and `uuidV5` for `flow-music-mcp` 1.6.0, which calls them.
- `ts/music_protocol.ts`: the result schema (`SCHEMA`), the error codes, and the `sent`, `retryable`, and `confirmed` flags. Results are a public contract: add fields, but do not rename or remove fields without a new `SCHEMA` and a host change.
- `ts/music_http.ts`: the request helper, the HTTP error codes, and the job stream slices.
- `ts/music_models.ts`: the model list (`GET /models`, 10 minute cache), the default model, and `SONG_PLAN_MODELS` ("Lyria 4"), the models for which the page uses the song plan tools.
- `ts/music_producer.ts`: `/producer/tool-call`, `/conversation`, `/conversation/create`, the `client_context` fields, the `tool-return` part, and the chat stream parts.
- `ts/music_args.ts`: the tool arguments: `audio__create_song`, `lyria__write_song_plan` (`user_intent`, `reference_clip_ids`, `lyrics`, `region_edits`, `title`), `lyria__generate_song` (`song_plan_id`, `prompt_strength`, `seed`, `instruction`, `image_id`), the recipe nodes (`ExtendSection`, `ReplaceSection`, `CoverSong`), and the music video inputs. Find the song plan tools in the page bundle near `generateWithLyriaAgent` and `writeSongPlanArgs`.
- `ts/music_jobs.ts`: the job kinds and their steps: which step submits, the poll intervals, `/recipes/create`, the video status, and the audio upload status check. The job state (`v: 1`) goes to the host and comes back. A new runtime must read the state of the old runtime, or return `bad_state` with `sent: false`.
- `ts/music_clips.ts`: `POST /clips`, the clip fields `duration.status`, `audio_url`, `wav_url`, `op_type`, `clip_id`, `clip_outputs`, and `stems`, and the download items (`/download/audio/<id>?format=mp3`).
- `ts/music_lyrics.ts`: the lyrics ID namespace and the lyrics text cache in the local storage of the page.
- `ts/music_queries.ts`: the immediate actions of `music_songs`, `music_sessions`, `music_playlists`, `music_spaces`, `music_video`, `music_download`, and the account (`/billing/*`).
- `ts/contract.ts` and `ts/music_doctor.ts`: `API_ROUTES`, the field probes, and the `doctor` checks.
- `src/config.rs`: `APP_ORIGIN`, `APP_URL`, and `LOGIN_URL`. `src/auth.rs`: the cookie name for the sign-in window.
- `src/jobs.rs`, `src/client.rs`, `src/download.rs`: the host safety rules (time-outs, poll limits, no retry of a submit step, download path checks). A front-end change does not change these files.
- `docs/en/architecture.md`: the description of the request flow. Update it, and the `zh-CN` and `ja` guides, when the flow changes.

To list all paths, run `grep -rnoE '"/[a-z_-]+[^"]*"|`/[a-z_-]+[^`]*`' ts/*.ts`.

## 3. Type-check, build, and smoke-test the runtime

Do these steps first, before and after each change to `ts/`.

1. Run `npm ci` if `node_modules` does not exist.
2. Run `npm run typecheck`. It runs `tsc --noEmit`. `cargo xtask check` runs the same check.
3. Build the bundle outside the repository, with the same flags as `build.rs`:

   ```sh
   mkdir -p /tmp/fmm-smoke
   node_modules/.bin/esbuild ts/index.ts --bundle --format=iife --platform=browser \
     --target=es2022 --charset=utf8 --outfile=/tmp/fmm-smoke/music_runtime.js
   ```

4. Smoke-test the bundle in Node with no session. Run the command in the bundle directory:

   ```sh
   node -e 'globalThis.window=globalThis; globalThis.document={cookie:""};
     require("./music_runtime.js"); const r=window.__flowMusicMcp;
     console.log(Object.keys(r).join(","));
     r.checkAuth().then(a=>console.log(JSON.stringify(a)))'
   ```

   The output must list the methods of section 2, and `checkAuth` must return `signed_in: false`, `has_session: false`, and `status: 0`.
5. Run `cargo build --locked`. `build.rs` bundles `ts/index.ts` again and `src/engine.rs` embeds it.

## 4. Check the live page

Use a copy of the home directory, and a test server with the built binary and `--home <copy> --cdp-port <port>`. Only one `flow-music-mcp` process can hold the lock for a home directory. Connect to the page over CDP. Do not print access tokens or cookie values in logs or reports.

### 4.1 Session cookie

1. On `https://www.flowmusic.app/library?hl=en`, list the cookie names with `document.cookie` or `Network.getCookies`. Compare them with `SESSION_COOKIE` in `ts/session.ts`.
2. Decode the value. Check the `base64-` prefix, and the fields `access_token`, `expires_at`, and `user`.
3. If the page stops using a readable cookie, find where the page keeps the token (for example `localStorage`). Report this to the user before a large change, because `AGENTS.md` requires that the session stays only in the Chrome profile.

### 4.2 Paths and response shapes

1. Open the page with the `Network` domain enabled, and use the website: open the library, a song, a playlist, a Space, a session, and the billing page. Record the method, the path below `/__api`, the request body, and the response keys of each request.
2. Compare each path and body with the list in section 2. Compare the response keys that the Rust code reads: for example `data` in `/billing/*`, `clips` in `POST /clips`, `job_id` in tool calls, and `conversation_id` in `/conversation/create`.
3. Call read-only actions directly with the runtime: `await window.__flowMusicMcp.musicQuery({schema: 1, tool: "songs", input: {action: "list"}})` or `await window.__flowMusicMcp.musicDoctor({signed_in: true})`. Do not start a job with `musicJobStep` this way, because the first step after the input check can spend credits.

### 4.3 Producer tools and job streams

1. Start one action on the website that uses a Producer tool, and record the `POST /__api/producer/tool-call` body: `part.tool_name`, `part.args`, `part.part_kind`, `part.tool_call_id`, and `client_context`.
2. Record the stream `GET /__api/messages/<job_id>/stream`. Check the event names (`conversation_id`, `final`, `error`), `data.parts` and `data.part`, and the `tool-return` part with `tool_call_id` and `content.status`.
3. Compare the tool names and arguments with `ts/music_args.ts`, `ts/music_jobs.ts`, and `ts/music_producer.ts`. Ask the user before you start an action that spends credits (section 5).

### 4.4 Clip records

Call `POST /clips` with `{"clip_ids": [...]}` for a known song. Check `id`, `title`, `audio_url`, `wav_url`, `duration.status`, `op_type`, `operation.sound_prompt`, `operation.conversation_id`, and `created_at`.

## 5. Tools: read-only or credit-spending

Use the read-only tools first. Ask the user before each call that can spend credits, and report the credit use (compare `account.credits` before and after).

| Group | Tools and actions |
| --- | --- |
| Read-only, no credits | `music_status`, `music_login` (`status`), `music_wait`, `music_songs` (`list`, `get`), `music_sessions` (`list`, `get`), `music_playlists` (`list`, `get`), `music_spaces` (`list`, `get`), `music_video` (`list`, `get`, `status`), `music_downloads` (`list`, `inspect`, `read`) |
| Writes, no credits | `music_download`, `music_upload`, `music_cancel` of a queued job, rename, privacy, and delete actions, playlist changes, `music_sessions` (`create`, `stop`), `music_video` with `create` and kind `social` |
| Spends credits | `music_generate`, `music_edit`, `music_retry`, `music_chat` (the Producer can start credit-spending tools), `music_video` with `create` and kind `music` (about 12.5 credits per second) |
| Queued jobs, treat as credit-spending | `music_lyrics`, `music_stems` |

Delete, privacy, and `music_login` (`logout`) change the user's account or library. Use test items, and ask the user before you change items that the user owns.

## 6. Fix and verify

1. Change only the paths, keys, and names that changed, in `ts/`. Keep fixed API paths in the runtime, and add each new path to `ts/contract.ts`. Do not add a generic API or tool-call pass-through tool or runtime method.
2. Run section 3 again.
3. Stop the test server, and run `flow-music-mcp --home <copy> doctor --json`. `doctor` needs the lock of the home directory, thus it cannot check the sign-in while the server runs. `sign-in` must be `ok`. Then start the test server again and call `music_status` with `probe: true`. `signed_in` must be `true`, and `credits` and `plan` must not be `null`.
4. Run the read-only tools in section 5. Then, with the user's approval, run one item for each changed path: for example `music_generate` with a short length, `music_stems`, or `music_upload`. Each item must finish, not only start. Download the result and check the file.
5. Report the items that you did not test.
6. Remove the test items, the bundle in `/tmp/fmm-smoke`, captured responses, and the copied home directory.

## 7. Commit and release

1. Run `cargo xtask ci`. Check disk space first (at least 20 GiB).
2. If `cargo deny` fails on a yanked crate or an advisory, run `cargo update -p <crate>` and then `cargo fetch --locked`.
3. Commit with `fix(flow): <change>` (for example `fix(flow): read the new session cookie`). Use the commit rules in `AGENTS.md`. Commit to `main`.
4. `release-please` opens the release pull request. When it merges, CI builds the assets and publishes `@flow-music-mcp/cli` to npm. Check the GitHub release and `npm view @flow-music-mcp/cli version`.
5. Tell the user to restart the MCP client, because the client caches the old version.

### Release without a new `flow-music-mcp` version

When the fix changes only `ts/` and `src/` calls no new runtime method, release it as a signed runtime package from the `flow-music-mcp-runtime` repository. Running `flow-music-mcp` servers then load it without a restart. This is the usual path.

1. Make the same `ts/` change in `flow-music-mcp-runtime`, with a `fix(runtime): ...` commit. Do not change `COMPAT_VERSION`: `release-please` sets it.
2. Open a pull request there. Its CI copies `ts/` into `flow-music-mcp` `main` and runs `cargo xtask check` and `cargo build`.
3. When the pull request merges, `release-please` opens a release pull request. When that merges, CI signs and publishes the release `vX.Y.Z`.
4. Check one running server: `runtime_package.active.version` in the status tool shows the new version after the next update check (at most 6 hours), or at once after a restart. `flow-music-mcp doctor` checks at once.
5. Before the next `flow-music-mcp` release, run `npm run sync-host -- <path to flow-music-mcp>` in `flow-music-mcp-runtime` and commit the copied `ts/` in `flow-music-mcp`.
