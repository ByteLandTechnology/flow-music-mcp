# Architecture

This guide explains how `flow-music-mcp` works.

## Components

| Component | Source | Role |
| :--- | :--- | :--- |
| MCP adapter | `src/mcp.rs` | Registers 18 tools and the `music://downloads/...` resources with `rmcp`. Slow tools return `pending: true` after 45 seconds. |
| Service | `src/service.rs` | Routes tools, queues jobs, and serves downloads and resources. |
| `ChromeEngine` | `src/engine.rs`, `src/chrome.rs`, `src/cdp.rs` | Starts Chrome, keeps one page on the application origin, and runs the page runtime. |
| Page runtime | `ts/*.ts` | Knows all front-end details: API routes, Producer tool names, request bodies, stream events, and clip states. Runs each job one step at a time (`musicJobStep`), runs immediate actions (`musicQuery`), and checks the API contract (`musicDoctor`). |
| API client | `src/client.rs` | Calls the page runtime, checks the result schema, and refreshes an expired session once by a page reload. |
| Job loop | `src/jobs.rs` | Calls `musicJobStep` until the job is done. Applies the safety rules: timeouts, poll interval limits, and no retry of a step that can start a job. |
| Domain modules | `src/generation.rs`, `src/edits.rs`, `src/chat.rs`, `src/library.rs`, `src/collections.rs`, `src/uploads.rs` | Define the tool parameters and give them to the runtime. |
| `JobQueue` | `src/queue.rs` | Runs credit-spending jobs one at a time. |
| Storage | `src/db.rs`, `src/download.rs`, `src/media_files.rs` | Saves files in `<home>/downloads` and indexes them in SQLite. |

## Sign-in and session

Google Flow Music keeps its session in Supabase cookies (`sb-sb-auth-token.0`, `sb-sb-auth-token.1`, and more chunks) on `www.flowmusic.app`. The session lives only in the persistent Chrome profile at `<home>/chrome-profile`. The server does not copy session cookies to other files.

1. `music_login` opens a visible Chrome window without CDP flags on a clean profile.
2. The server reads scratch copies of the Chrome `Cookies` and `History` databases each second. It looks for the session cookie and for a Google Accounts rejection page.
3. When the session cookie exists, or when the user closes the window, the server stops the visible Chrome and starts headless Chrome on the same profile.
4. The page runtime confirms the session with `GET /__api/users/me`.

The access token expires after about one hour. When the runtime finds an expired token, or when the API returns HTTP 401, the client reloads the page. The page client then refreshes the token, and the client sends the request again once.

### Single-instance lock and orphaned Chrome

- Before Chrome starts, `flow-music-mcp` takes an exclusive lock on `<home>/flow-music-mcp.lock` and keeps it until the process stops. The operating system releases the lock when the process stops, also after a crash.
- If another process holds the lock, the Chrome start, `login`, `status`, `logout`, and `music_login` with `logout` fail with an error. `doctor` shows a warning.
- While `flow-music-mcp` holds the lock, each Chrome process on `<home>/chrome-profile` that it did not start is orphaned. `flow-music-mcp` asks these processes to stop (`SIGINT` on Unix, `taskkill` on Windows) and stops them by force after 3 seconds.

## Requests from the page

The internal API is at `https://www.flowmusic.app/__api/...`. Each request carries `Authorization: Bearer <access token>`. The runtime sends all requests with `fetch` from the page, thus the requests have the same origin, cookies, and browser identity as the website.

The Rust side knows no API path. The runtime sends requests only to its own fixed routes (`ts/contract.ts`). No tool can send a request to a path that a caller selects. A file download from the API must have a path that `src/client.rs` accepts, and a file download from a public URL must use HTTPS.

## Job steps

The runtime owns each credit-spending job. The Rust side calls `musicJobStep` again and again:

1. The first call gives the job kind (`generate`, `lyrics`, `edit`, `stems`, `chat`, `video_create`, or `upload`) and the tool input. The runtime checks the input and returns the job state.
2. Each next call gives back the last job state. The Rust side does not read the state, thus the job continues after a page reload or a runtime update.
3. Each result has `schema: 1`, a `state` (`pending`, `done`, or `failed`), a poll interval, the progress text, and the session ID. A done result gives the tool result and the files to download.

Safety rules in `src/jobs.rs`:

- When a step can start a job on the site (`submits_next`), the Rust side never sends it again after an error, unless the runtime says that the request was not sent (`sent: false`). The error then says that the job possibly started.
- The Rust side retries a read step up to 4 times.
- A job stops after 30 minutes (a chat message: its timeout plus 15 minutes, an upload: 10 minutes). The error then starts with `outcome_unknown`.
- The poll interval stays between 250 ms and 5 seconds.

## Producer tool calls

The runtime does these steps for the song, edit, stem, lyrics, and video tools:

1. `POST /__api/producer/tool-call` sends one tool call and returns a `job_id`.
2. `GET /__api/messages/<job_id>/stream` sends server-sent events. The runtime reads the stream in slices of 20 seconds and continues with `last_id`.
3. The `tool-return` part with the same `tool_call_id` carries the result, for example the new clip IDs.
4. A clip can still render after the tool return. The runtime polls `POST /__api/clips` until the audio of each clip is complete.

Edits use recipes. `POST /__api/recipes/create` stores three nodes: the input clip, an `ExtendSection`, `ReplaceSection`, or `CoverSong` node, and the output. Then the `audio__render_edit` tool renders the recipe.

`music_generate` builds the same arguments as the compose form of the website. The BPM goes into the sound prompt, and the length goes into the lyrics as an `[End - m:ss]` marker. The lyrics ID is the UUID version 5 of the lyrics text, and the lyrics text goes in the client context. The model uses lyrics, BPM, and length as guidance.

Each Producer request sends the default model of the site (`GET /__api/models`) as `selected_model`, as the page does. A tool can name a different model with `model`. When the model is "Lyria 4", `music_generate` and `music_edit` use the song plan tools of the page: `lyria__write_song_plan` writes a plan from one user intent, the lyrics text, the reference clips, and the time regions to change, and `lyria__generate_song` renders the plan. For other models, the tools use `audio__create_song` and recipes with `audio__render_edit`. The page keeps the texts of the lyrics that `music_lyrics` wrote in its local storage, thus a later `lyrics_id` can find the text.

`music_chat` sends `POST /__api/conversation`. The Producer agent selects tools by itself, thus a chat message can spend credits.

## Job queue

`JobQueue` runs one job at a time on one worker task. Between jobs, the worker waits a random time in the `--pause` or `FLOW_MUSIC_MCP_PAUSE` range (default 5 to 15 seconds).

- The queue never retries a job automatically. `music_retry` runs a failed or cancelled job again and spends credits again.
- `music_cancel` stops the local job. When the job has a session, the server also sends `POST /__api/conversations/<id>/stop`. Clips that a tool call already started continue to render on the server and spend credits.
- The queue keeps the last 200 jobs in memory. A server restart clears the queue, but the songs stay in your library.

## Storage

All data is under `<home>` (default `~/.flow-music-mcp`):

| Path | Content | Unix permissions |
| :--- | :--- | :--- |
| `chrome-profile/` | Persistent Chrome profile with the session | `0700` |
| `flow-music-mcp.lock` | Single-instance lock that a process holds while it can start Chrome | `0600` |
| `flow-music-mcp.db` | SQLite index of downloads | `0600` |
| `downloads/` | Downloaded audio, video, and images | `0700` directory |

M4A, WAV, stem, and cover files come from public storage URLs. MP3 files come from `GET /__api/download/audio/<clip_id>?format=mp3` through the page. The server checks the leading bytes of each file before it indexes the file. Direct HTTP downloads use the proxy from the `HTTPS_PROXY`, `HTTP_PROXY`, and `ALL_PROXY` environment variables. For a protocol that has no variable, they use the manual proxy of the system settings on macOS and Windows. They do not read an automatic proxy configuration (PAC) file.
