---
name: flow-music-frontend-compat
description: Use when a flowmusic.app front-end update breaks flow-music-mcp, when `music_status` with `probe` or `doctor` shows a sign-in or API failure that a restart does not fix, or when a user asks to check compatibility with a new Google Flow Music front end. Gives the procedure to check the runtime, the session cookie, the internal API paths and response shapes, and to fix and release.
---

# Fix Google Flow Music front-end compatibility

Google Flow Music (`https://www.flowmusic.app`) can change its front end and its internal API without notice. `flow-music-mcp` does not read minified names from the page bundle. It depends on these items only:

- The Supabase session cookie `sb-sb-auth-token` (one value or numbered chunks) on `www.flowmusic.app`. `ts/session.ts` reads it.
- The internal API base `/__api` and the Bearer access token. `ts/api.ts` sends the requests.
- The fixed API paths, request bodies, and response shapes in the Rust domain modules.
- The Producer tool names and the server-sent event format of job streams.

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
| `Producer tool call returned no job_id` | `/producer/tool-call` body or response changed | 4.3 |
| `Producer job ... ended without a result` or a time-out | Stream event names, `parts`, or `tool_call_id` changed | 4.3 |
| `Producer tool <name> returned status ...` | Tool name or tool arguments changed | 4.3 |
| `Clip ... has no audio file yet` for a complete song | Clip record fields changed | 4.4 |
| `Chat message returned no job_id` or `Session creation returned no ID` | `/conversation` or `/conversation/create` changed | 4.3 |
| Only one tool fails with HTTP 4xx | One path or one request body changed | 4.2 |

## 2. Where the contract lives

- `ts/session.ts`: the session cookie name, the `base64-` prefix, the chunk order, and the fields `access_token`, `expires_at`, `user.id`, and `user.email`.
- `ts/api.ts`: `API_BASE`, the `Authorization` header, the stream URL `/messages/<job_id>/stream` with `last_id` and `tool_progress`, the event fields `id`, `event`, and `data`, and the end events `final` and `error`.
- `ts/check_auth.ts`: the sign-in check with `GET /users/me`.
- `ts/index.ts`: the `window.__flowMusicMcp` object. `src/engine.rs` calls its methods by name, so keep the names `checkAuth`, `api`, `readStream`, `upload`, `beginBinaryRead`, `readBinaryChunk`, `closeBinaryRead`, `probeRoutes`, and `uuidV5`.
- `src/config.rs`: `APP_ORIGIN`, `APP_URL`, and `LOGIN_URL`.
- `src/producer.rs`: `/producer/tool-call`, `/conversation`, `/conversation/create`, `POST /clips`, the `tool-return` part, the clip fields `duration.status`, `clip_id`, `clip_outputs`, and `stems`, and the model selection. `selected_model` reads the model list (`GET /__api/models`) and returns the default model, or the `model` parameter of a tool. `client_context` and the audio upload send this name as `selected_model`. `SONG_PLAN_MODEL` ("Lyria 4") is the model for which the page uses the song plan tools. The `api-model` check of `doctor` shows the default model.
- `src/song_plan.rs`: `lyria__write_song_plan` (`user_intent`, `reference_clip_ids`, `lyrics`, `region_edits`, `title`, and `song_plan_id` in the return) and `lyria__generate_song` (`song_plan_id`, `prompt_strength`, `seed`, `instruction`, `image_id`). Find them in the page bundle near `generateWithLyriaAgent` and `writeSongPlanArgs`.
- `src/generation.rs`, `src/edits.rs`, `src/chat.rs`: the Producer tool names (`audio__create_song`, `lyrics__create`, `lyrics__register`, `lyrics__edit`, `audio__render_edit`, `audio__split_stems`, `video__create_social_video`, `video__propose_music_video`, `video__create_music_video`), their arguments, and `/recipes/create`.
- `src/library.rs`: `/clips/*`, `/conversations/*`.
- `src/collections.rs`: `/users/*/playlists`, `/playlists/*`, `/spaces/get`, `/space/*`.
- `src/chat.rs`: `/music-videos/get`, `/music-video/*`.
- `src/uploads.rs`: `/image/upload`, `/producer/upload-audio` and its status check.
- `src/download.rs`: the clip fields `audio_url`, `wav_url`, `op_type`, `title`, and `/download/audio/<id>?format=mp3`.
- `src/service.rs`: `/billing/credits`, `/billing/subscription`, and the video URL fields.
- `docs/en/architecture.md`: the description of the request flow. Update it, and the `zh-CN` and `ja` guides, when the flow changes.

To list all paths, run `grep -rnoE '"/[a-z_-]+[^"]*"' src/*.rs`.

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

   The output must list the six methods, and `checkAuth` must return `signed_in: false`, `has_session: false`, and `status: 0`.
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
3. Call read-only paths directly with the runtime: `await window.__flowMusicMcp.api("GET", "/users/me")`. Only send `GET` requests and the read-only `POST /clips` this way.

### 4.3 Producer tools and job streams

1. Start one action on the website that uses a Producer tool, and record the `POST /__api/producer/tool-call` body: `part.tool_name`, `part.args`, `part.part_kind`, `part.tool_call_id`, and `client_context`.
2. Record the stream `GET /__api/messages/<job_id>/stream`. Check the event names (`conversation_id`, `final`, `error`), `data.parts` and `data.part`, and the `tool-return` part with `tool_call_id` and `content.status`.
3. Compare the tool names and arguments with `src/generation.rs`, `src/edits.rs`, and `src/chat.rs`. Ask the user before you start an action that spends credits (section 5).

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

1. Change only the paths, keys, and names that changed. Keep fixed API paths in Rust. Do not add a generic API or tool-call pass-through tool.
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

When the fix changes only `ts/` and `src/` calls no new runtime method, release it as a signed runtime package from the `flow-music-mcp-runtime` repository. Running `flow-music-mcp` servers then load it without a restart.

1. Make the same `ts/` change in `flow-music-mcp-runtime`, and increase `COMPAT_VERSION` in `ts/compat_version.ts`.
2. Open a pull request there. Its CI copies `ts/` into `flow-music-mcp` `main` and runs `cargo xtask check` and `cargo build`.
3. When the pull request merges, CI drafts the release `vX.Y.Z`. The owner signs and publishes it with `npm run sign-release -- vX.Y.Z` on the signing computer.
4. Check one running server: `runtime_package.active.version` in the status tool shows the new version after the next update check (at most 6 hours), or at once after a restart. `flow-music-mcp doctor` checks at once.
5. Before the next `flow-music-mcp` release, run `npm run sync-host -- <path to flow-music-mcp>` in `flow-music-mcp-runtime` and commit the copied `ts/` in `flow-music-mcp`.
