# Tools Reference

This reference lists the subcommands, command-line options, environment variables, MCP resources, and MCP tools of `flow-music-mcp`.

## Command-line options

```text
flow-music-mcp [OPTIONS] <COMMAND>
```

`flow-music-mcp` has no default subcommand. If you start it without a subcommand, it prints help and exits with status `2`.

### Subcommands

| Subcommand | Description |
| :--- | :--- |
| `serve` | Serve the MCP tools and resources over standard input and output. With `--http`, serve them over Streamable HTTP. MCP clients use this subcommand. |
| `login [--timeout <SECS>] [--force] [--json]` | Open a visible Chrome window for Google Sign-In and wait until sign-in completes. `--timeout` sets the maximum wait in seconds (default `180`, range `15` to `3600`). `--force` deletes the saved Chrome profile first. |
| `status [--json]` | Show the sign-in status. If a saved profile exists, this subcommand starts headless Chrome. |
| `logout [--json]` | Delete `<home>/chrome-profile`. |
| `doctor [--json]` | Check the Chrome binary, `<home>` and file permissions, the instance lock, the sign-in status, and the internal API routes and response fields of the live Google Flow Music front end. |

`login`, `status`, and `logout` use the same actions as `music_login`. They write one `key: value` line for each result field. With `--json`, they write the `music_login` result object. `doctor` writes one line for each check with the status `ok`, `warn`, `fail`, or `skip`.

The exit status is `0` when the subcommand runs to completion and no `doctor` check reports `fail`. A `warn` or `skip` result (for example when you are not signed in) still exits with status `0`. The exit status is `1` when a `doctor` check reports `fail` or when an error occurs, for example a sign-in timeout or a Chrome profile that another running `flow-music-mcp` uses. The exit status is `2` when a flag value is not valid.

### Check for front-end drift

Google Flow Music has no public API. The tools call the internal API of the web application, and a front-end update can rename a route or change a response. Four checks find such a change. None of them starts a job or spends credits.

| Check | Command | Sign-in | What it checks |
| :--- | :--- | :--- | :--- |
| Route list | `cargo xtask api-routes` | Not necessary, offline | `API_ROUTES` in `ts/contract.ts` is equal to the API routes that `ts/` calls, and `src/` calls no API route. `cargo xtask check` and `cargo xtask ci` include this check. |
| `api-routes` | `flow-music-mcp doctor` | Not necessary | The page sends one GET request without credentials to each route in `API_ROUTES`. The check fails when a route answers with the same HTTP status as a route that does not exist. For a route with an ID, that status can also mean that no record has the probe ID, so the check reports the route as not confirmed and does not fail. |
| `api-fields` | `flow-music-mcp doctor` | Necessary | The page reads the account, the credits, the plan, the first page of each list, one song, and one session. The check fails when a request fails or when a response field that the code reads is missing or has a different type. For the song, this includes the `duration.status` field, and the `audio_url` field when the status is `completed`, because jobs wait for these fields. |
| `api-model` | `flow-music-mcp doctor` | Necessary | The page reads the model list (`GET /__api/models`). Producer requests send the default model of the list as the selected model, as the page does. The check shows this model and the song tools that it uses: `lyria__write_song_plan` and `lyria__generate_song` for "Lyria 4", else `audio__create_song` and `audio__render_edit`. The check fails when the response shows no model names. It reports `warn` when no model has the default mark. |

No check reads these values, because the site has no request that returns them: the other fields of the client context in `ts/music_producer.ts`, the namespace of the lyrics identifiers in `ts/music_lyrics.ts`, and the credit estimate of a "music" video in `ts/music_args.ts`. Compare them with the page scripts when a job fails after a front-end update.

Stop your MCP client before you run `doctor`, because two `flow-music-mcp` processes cannot use one data directory. Each failed check names the route or the field. To repair a failure, find the new route or field in the network panel of the browser developer tools on `https://www.flowmusic.app`, change the runtime in `ts/` and `ts/contract.ts`, and run the checks again. A runtime release reaches users without a new `flow-music-mcp` release.

The `Flow Music Contracts` workflow runs the route list check and `doctor` without sign-in every 6 hours. It writes the result table to the run summary. When a scheduled run fails, it opens or updates the issue `Google Flow Music front-end drift`. It closes the issue when a later run passes.

The checks do not cover the request bodies of calls that spend credits, the Producer tool names, or the job stream events. A change there shows only when a real job fails.

### HTTP transport

`flow-music-mcp serve --http <IP:PORT>` serves MCP over Streamable HTTP at `http://<IP:PORT>/mcp` instead of standard input and output. All HTTP clients share one Chrome process and one job queue.

| `serve` option | Environment variable | Effect |
| :--- | :--- | :--- |
| `--http <IP:PORT>` | `FLOW_MUSIC_MCP_HTTP` | Listen on this address, for example `127.0.0.1:8765` or `0.0.0.0:8765` |
| `--http-token <TOKEN>` | `FLOW_MUSIC_MCP_HTTP_TOKEN` | Require `Authorization: Bearer <TOKEN>` on each request |

- Without a token, `flow-music-mcp` listens only on a loopback address and accepts only a loopback `Host` header.
- To accept connections from other computers, set a token. With a token, `flow-music-mcp` accepts any address and any `Host` header. If the address is not a loopback address and you do not set a token, `flow-music-mcp` stops with an error.
- Set the token in `FLOW_MUSIC_MCP_HTTP_TOKEN` instead of on the command line, because other users of the computer can see command lines. Use a long random value.
- The server uses plain HTTP. Use it only on a network that you trust, such as a VPN, or put a TLS proxy in front of it.

### Runtime package updates

The browser runtime is the script that `flow-music-mcp` injects into the Flow Music page as `window.__flowMusicMcp`. It sends the internal API requests. `flow-music-mcp` can replace its built-in runtime with a newer signed runtime package without a new `flow-music-mcp` release.

- **Source**: The [`flow-music-mcp-runtime`](https://github.com/ByteLandTechnology/flow-music-mcp-runtime) repository holds the runtime source and releases the packages. A release has three files: `manifest.json`, `manifest.json.sig`, and `runtime.js`.
- **Check**: `flow-music-mcp serve` checks the latest release 20 seconds after it starts, and then each 6 hours. `flow-music-mcp doctor` checks one time and shows the result as `runtime-package`.
- **Signature**: `flow-music-mcp` accepts a package only when the Ed25519 signature of `manifest.json` agrees with a public key in the binary, the SHA-256 digest of `runtime.js` agrees with the manifest, the interface version agrees with the binary, and the package version is higher than the active version. If one check fails, `flow-music-mcp` continues with the active runtime.
- **Activation**: `flow-music-mcp` keeps a new package in `<home>/compat/` (`0600` files on Unix). It activates the package when no runtime call and no download runs, and then injects the new runtime into the open page. At the next start, it loads the package from `<home>/compat/` again and checks the signature again.
- **State**: The `runtime_package` field of `music_status` shows the active package, its origin (`built-in`, `cache`, or `download`), and the result of the last check.
- **Private repository**: Set `FLOW_MUSIC_MCP_COMPAT_TOKEN` to a GitHub token that can read the repository.
- **Off switch**: Start `flow-music-mcp` with `--no-compat-update` (or `FLOW_MUSIC_MCP_NO_COMPAT_UPDATE=1`). Then `flow-music-mcp` uses only the runtime in the binary and does not connect to GitHub.

### Global options

You can write these options before or after the subcommand. A flag has priority over its environment variable.

| Option | Environment variable | Description |
| :--- | :--- | :--- |
| `--home <PATH>` | `FLOW_MUSIC_MCP_HOME` | Data root directory. Default: `~/.flow-music-mcp`. |
| `--chrome <PATH>` | `FLOW_MUSIC_MCP_CHROME` | Chrome or Chromium binary. Default: auto-detection. |
| `--cdp-port <PORT>` | `FLOW_MUSIC_MCP_CDP_PORT` | Fixed local CDP port from `1` to `65535`. Default: a free port that Chrome selects. |
| `--pause <MIN[,MAX]>` | `FLOW_MUSIC_MCP_PAUSE` | Random pause between queued jobs in seconds, from `0` to `86400`. One value sets a fixed pause. `0` disables the pause. Default: `5,15`. |
| `--no-compat-update` | `FLOW_MUSIC_MCP_NO_COMPAT_UPDATE` | Do not download signed runtime packages, and use only the runtime in the binary. Refer to [Runtime package updates](#runtime-package-updates). Default: off. |
| `--compat-source <SOURCE>` | `FLOW_MUSIC_MCP_COMPAT_SOURCE` | Release source of runtime packages: a GitHub repository `OWNER/NAME`, or an HTTPS directory URL that holds the three package files. Default: `ByteLandTechnology/flow-music-mcp-runtime`. |
| `-h`, `--help` | — | Print help and exit. |
| `-V`, `--version` | — | Print the version and exit. |

If a value is not valid, `flow-music-mcp` writes an error to standard error and stops before it starts Chrome.

### Upgrade from 0.2

- Add `serve` to the `"args"` of your MCP client configuration.
- Replace `FLOW_MUSIC_MCP_CHROME_CDP_PORT` with `FLOW_MUSIC_MCP_CDP_PORT`.
- Replace `FLOW_MUSIC_MCP_PAUSE_MIN_S` and `FLOW_MUSIC_MCP_PAUSE_MAX_S` with `FLOW_MUSIC_MCP_PAUSE` (for example `5,15`).

## MCP resources

| URI | Content |
| :--- | :--- |
| `music://downloads/{id}` | Downloaded file by SQLite record ID. |
| `music://downloads/asset/{asset_id}` | Latest downloaded file of a clip or video ID. |

`resources/read` returns files up to 64 MiB. For a larger file, use `music_downloads` with action `read_chunk`.

## Jobs

Queued tools return a job object with an eight-character `id`. Call `music_wait` to get the result. A finished job has `status` `done`, `failed`, or `cancelled`, and these fields:

| Field | Description |
| :--- | :--- |
| `created` | New clip, lyrics, or video IDs. |
| `files` | Local file paths of downloads. |
| `resources` | `music://downloads/{id}` URIs of downloads. |
| `result` | Kind-specific data: clip summaries, lyrics, the Producer reply, or video data. |
| `conversation_id` | Session that the job used. |
| `error` | Error text of a failed job. |

## Session

### `music_status`

Report Google Flow Music session state, job queue, download index, and browser state. Set probe=true to start Chrome and read the account, plan, and credits.

A tool that waits for a slow operation returns `pending: true` and a `task_id` after 45 seconds, and the operation continues. `music_status` shows the last 20 of these tasks in `background_tasks`: each entry has `task_id`, `tool`, `state` (`running`, `done`, or `failed`), and the `result` or the `error` of the tool. The list is in memory and is empty after a restart.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `probe` | boolean | no | Start Chrome if needed and read the account, plan, and credits (default false). |

### `music_login`

Sign in to Google Flow Music through a visible Google Chrome window (action "login"), report the session ("status"), or delete the saved session ("logout").

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `action` | string | no | Action name: "login" (alias "start"), "status", or "logout" (alias "reset_session"). |
| `force` | boolean | no | Delete the saved Chrome profile before interactive sign-in starts (default false). |
| `timeout_secs` | integer | no | Maximum wait time in seconds for sign-in completion (default 180, range 15 to 3600). |
| `wait` | boolean | no | Wait during "login" until sign-in finishes in Chrome (default true). |

## Creation jobs

### `music_generate`

Queue a song generation job with Lyria (spends credits). Give a sound prompt, and optional lyrics, instrumental, BPM, length, title, seed, and prompt image. Lyrics, BPM, and length are hints. The job downloads the audio when it finishes. Use music_wait to get the result.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `bpm` | integer | no | Tempo hint in beats per minute. The value goes into the sound prompt. |
| `download` | boolean | no | Download the finished audio (default true). |
| `format` | string | no | Download format: "m4a" (default), "wav", or "mp3". |
| `image_id` | string | no | Image ID from `music_upload` to use as the prompt image. |
| `instrumental` | boolean | no | Make an instrumental song without vocals (default false). |
| `length_s` | integer | no | Length hint in seconds. The model can make a different length. |
| `lyrics` | string | no | Lyrics text. The model uses the lyrics as guidance and can change them. Omit for model-written lyrics. |
| `lyrics_id` | string | no | Lyrics ID from `music_lyrics`. When set, the tool ignores `lyrics`. Models other than "Lyria 4" also ignore `length_s`. A song plan model ("Lyria 4") needs the lyrics text: the page keeps the texts of the last 200 `music_lyrics` jobs, thus the ID works only for these jobs. |
| `model` | string | no | Model name from the model selector of the site, for example "Lyria 4". Default: the default model of the site. |
| `prompt` | string | yes | Sound description: genre, instruments, mood, and vocal style. |
| `seed` | integer | no | Seed for repeatable results. |
| `session_id` | string | no | Existing session ID. Omit to create a new session. |
| `title` | string | no | Song title (default "Untitled"). |

With "Lyria 4", the tool makes the song in two steps, as the page does: `lyria__write_song_plan` writes a song plan, and `lyria__generate_song` renders it. The sound prompt, BPM, length, and the instrumental mark go into the user intent of the plan. Without a title, the planner selects a title. The result gives `model`, `song_plan_id`, and `song_plan` (title, lyrics, and sound prompt of the plan).

### `music_lyrics`

Queue a lyrics job: write new lyrics from a prompt, or edit existing lyrics. The result gives the lyrics text, a title, and a matching sound prompt.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `action` | string | no | Action: "write" (default) makes new lyrics from `prompt`; "edit" changes `lyrics` or `lyrics_id` with `prompt`. |
| `lyrics` | string | no | Existing lyrics text to edit for "edit". |
| `lyrics_id` | string | no | Existing lyrics ID to edit for "edit". |
| `prompt` | string | yes | Instruction for the lyrics writer. |
| `session_id` | string | no | Existing session ID. Omit to create a new session. |

### `music_edit`

Queue an edit of a song (spends credits): "extend" adds new audio, "replace" rewrites time regions, and "cover" restyles the song but keeps its melody. The result is a new clip.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `action` | string | yes | Edit action: "extend", "replace", or "cover". |
| `clip_id` | string | yes | Source clip ID. |
| `download` | boolean | no | Download the finished audio (default true). |
| `extend_from_s` | number | no | Start point in seconds for "extend". Default: the end of the clip. |
| `extend_s` | number | no | Seconds of new audio for "extend" (default 30). |
| `format` | string | no | Download format: "m4a" (default), "wav", or "mp3". |
| `instruction` | string | no | Instruction for the edit, for example "add a guitar solo". Default: a generic instruction for the action. |
| `model` | string | no | Model name from the model selector of the site, for example "Lyria 4". Default: the default model of the site. |
| `regions` | array of Region | no | Regions to rewrite for "replace". |
| `seed` | integer | no | Seed for repeatable results. |
| `session_id` | string | no | Session ID for the edit. Default: the session of the source clip. |
| `strength` | number | no | Similarity to the source for "cover", from 0 to 1 (default 0.5). |
| `title` | string | no | Title of the new clip. Default: the source title followed by the action in parentheses. |

With "Lyria 4", the edit is a song plan, as on the page: the source clip is the reference clip, and the instruction is the user intent. "extend" changes the region from `extend_from_s` for `extend_s` seconds. The default start point is 2 seconds before the end of the clip. "cover" sends `strength` as the prompt strength (minimum 0.01).

### `music_stems`

Queue a stem separation of a song into vocals, drums, bass, and other. The job downloads the four stems.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `clip_id` | string | yes | Source clip ID. |
| `download` | boolean | no | Download the four stems: vocals, drums, bass, and other (default true). |
| `format` | string | no | Download format: "m4a" (default), "wav", or "mp3". |
| `session_id` | string | no | Session ID for the job. Default: the session of the source clip. |

### `music_chat`

Queue a message to the Google Flow Music Producer agent. The Producer can write lyrics, generate and edit songs, split stems, build Spaces, and plan music videos by itself, thus a message can spend credits. Use a session ID to continue a conversation.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `download` | boolean | no | Download the audio of new clips that the reply creates (default true). |
| `format` | string | no | Download format: "m4a" (default), "wav", or "mp3". |
| `message` | string | yes | Message to the Producer agent. |
| `session_id` | string | no | Existing session ID. Omit to create a new session. |
| `timeout_secs` | integer | no | Maximum wait for the reply in seconds (default 900, range 30 to 3600). |

### `music_video`

List, get, check status of, or delete music videos. Action "create" queues a new video for a song. Kind "social" makes a short vertical 720p clip, waits for the render, and downloads the MP4; the server can make it without credits. Kind "music" makes a custom music video from the song section, the visual direction, and an optional style image; it spends about 12.5 credits per second of video (30 seconds by default), waits for the render (about 5 minutes), and downloads the MP4.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `action` | string | no | Action: "list" (default), "get", "status", "delete", or "create" (queued, spends credits). |
| `aspect_ratio` | string | no | Aspect ratio of a "music" video: "9:16" (default) or "16:9". |
| `clip_id` | string | no | Song clip ID for "create". |
| `download` | boolean | no | Wait for the video to render and download it (default true). |
| `id` | string | no | Music video ID for "get", "status", and "delete". |
| `instructions` | string | no | Visual direction for a "music" video, for example the scene and the style. |
| `kind` | string | no | Video type for "create": "music" (default, a custom music video that spends credits) or "social" (a short vertical clip). |
| `length_s` | integer | no | Video length in seconds (default 15 for "social", 30 for "music"). A "music" video costs about 12.5 credits per second. |
| `limit` | integer | no | Maximum number of videos for "list" (default 20). |
| `offset` | integer | no | Number of videos to skip for "list" (default 0). |
| `session_id` | string | no | Existing session ID for "create". Omit to create a new session. |
| `show_lyrics` | boolean | no | Show the lyrics on screen in a "music" video (default false). |
| `start_s` | number | no | Start point in the song in seconds for a "music" video (default 0). |
| `style_image_url` | string | no | Style reference image URL for a "music" video, for example the image_url from music_upload. |

## Queue control

### `music_wait`

Wait for queued or running Google Flow Music jobs to finish.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `id` | string | no | Single job ID to wait for when `ids` is omitted. |
| `ids` | array of string | no | Job IDs to wait for (waits for all jobs when omitted). |
| `timeout` | integer | no | Maximum wait time in seconds (default 600). One call returns after at most 45 seconds with `pending: true`. |

### `music_cancel`

Cancel a queued or running Google Flow Music job. A queued job spends no credits. For a running job, the server keeps rendering the clips that a tool call already started, and spends their credits; the cancel stops the wait, the download, and the session.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `id` | string | yes | Eight-character job ID from the queue. |

### `music_retry`

Run a failed or cancelled Google Flow Music job again. This spends credits again.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `id` | string | yes | Eight-character job ID from the queue. |

## Library

### `music_songs`

List, get, rename, change privacy of, or delete songs (clips) in the Google Flow Music library.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `action` | string | no | Action: "list" (default), "favorites", "get", "rename", "privacy", or "delete". |
| `ids` | array of string | no | Clip IDs for "get" and "delete", or one clip ID for "rename" and "privacy". |
| `include_disliked` | boolean | no | Include disliked songs for "list" (default false). |
| `limit` | integer | no | Maximum number of songs for "list" and "favorites" (default 20, max 100). |
| `offset` | integer | no | Number of songs to skip for "list" and "favorites" (default 0). |
| `privacy` | string | no | New privacy for "privacy": "public", "unlisted", or "private". |
| `title` | string | no | New title for "rename". |

### `music_sessions`

List, read the transcript of, create, rename, stop, or delete Google Flow Music sessions (Producer conversations).

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `action` | string | no | Action: "list" (default), "get", "create", "rename", "stop", or "delete". |
| `delete_songs` | boolean | no | Also delete the songs of the session for "delete" (default false). |
| `delete_spaces` | boolean | no | Also delete the Spaces of the session for "delete" (default false). |
| `delete_videos` | boolean | no | Also delete the music videos of the session for "delete" (default false). |
| `id` | string | no | Session ID for "get", "rename", "stop", and "delete". |
| `limit` | integer | no | Maximum number of sessions for "list" (default 30, max 100). |
| `offset` | integer | no | Number of sessions to skip for "list" (default 0). |
| `title` | string | no | New title for "rename". |

### `music_playlists`

List, get, create, update, or delete playlists, and add, remove, or reorder songs in a playlist.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `action` | string | no | Action: "list" (default), "favorites", "get", "create", "update", "delete", "add", "remove", or "reorder". |
| `clip_ids` | array of string | no | Clip IDs for "add" and "remove", or the full new order for "reorder". |
| `description` | string | no | Playlist description for "create" and "update". |
| `id` | string | no | Playlist ID for every action except "list", "favorites", and "create". |
| `limit` | integer | no | Maximum number of playlists for "list" (default 20, max 100). |
| `name` | string | no | Playlist name for "create" and "update". |
| `offset` | integer | no | Number of playlists to skip for "list" (default 0). |

### `music_spaces`

List, get, change the privacy of, or delete Spaces (interactive instruments and tools). To create a Space, describe it to the Producer with music_chat.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `action` | string | no | Action: "list" (default), "get", "privacy", or "delete". Create a Space with music_chat. |
| `id` | string | no | Space version ID (the "id" field of "list") for "get", "privacy", and "delete". |
| `include_files` | boolean | no | Include the source files of each Space (default false). |
| `limit` | integer | no | Maximum number of Spaces for "list" (default 20, max 100). |
| `offset` | integer | no | Number of Spaces to skip for "list" (default 0). |
| `privacy` | string | no | New privacy for "privacy": "public", "unlisted", or "private". |

### `music_upload`

Upload a local audio file (becomes a clip that music_edit and music_stems can use) or an image file (gives an image ID for music_generate).

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `kind` | string | no | File kind: "audio" or "image". Default: from the file type. |
| `path` | string | yes | Absolute path of a local audio file (under 4 minutes and 40 MiB) or image file (under 5 MiB). |

## Files

### `music_download`

Download the audio (m4a, wav, or mp3), video, or cover art of a song, or a music video, into the local downloads directory.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `format` | string | no | Audio format for "audio": "m4a" (default), "wav", or "mp3". |
| `id` | string | yes | Clip ID for "audio" and "image", or a clip ID or music video ID for "video". |
| `kind` | string | no | What to download: "audio" (default), "video", or "image" (the cover art). |

### `music_downloads`

List, inspect, read binary chunks, prune, delete, or clear locally downloaded files.

| Parameter | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `action` | string | no | Action name: "list" (default), "get", "read_chunk", "delete", "prune", or "clear". |
| `asset_id` | string | no | Google Flow Music clip or video ID for "get", "read_chunk", or "delete". |
| `existing_only` | boolean | no | Return only rows whose file currently exists on disk for "list" (default false). |
| `id` | integer | no | Download record row ID for "get", "read_chunk", or "delete". |
| `kind` | string | no | File kind filter for "list": "audio", "stem", "video", "image", or "all" (default). |
| `length` | integer | no | Maximum chunk size in bytes for "read_chunk" (1..=4_194_304, default 1_048_576). |
| `limit` | integer | no | Maximum number of download records to return for "list" (1..=500, default 50). |
| `offset` | integer | no | Byte offset in the downloaded file for "read_chunk" (default 0). |
| `older_than_days` | integer | no | Delete only files downloaded more than this many days ago when action is "clear". |
| `query` | string | no | Case-insensitive substring that matches asset ID, name, prompt, file name, or path for "list". |
| `session_id` | string | no | Filter by Google Flow Music session ID for "list". |
