# ツールリファレンス

このリファレンスでは、`flow-music-mcp` のコマンドラインオプション、環境変数、MCP リソース、MCP ツールを示します。

## コマンドラインオプション

```text
flow-music-mcp [OPTIONS] <COMMAND>
```

`flow-music-mcp` には既定のサブコマンドがありません。サブコマンドを付けずに起動すると、ヘルプを表示してステータス `2` で終了します。

### サブコマンド

| サブコマンド | 説明 |
| :--- | :--- |
| `serve` | 標準入出力で MCP ツールとリソースを提供します。`--http` を付けると Streamable HTTP で提供します。MCP クライアントはこのサブコマンドを使用します。 |
| `login [--timeout <SECS>] [--force] [--json]` | Google ログイン用に可視の Chrome ウィンドウを開き、ログインの完了まで待機します。`--timeout` は最大待機秒数です（既定値 `180`、範囲 `15`〜`3600`）。`--force` は保存済みの Chrome プロファイルを先に削除します。 |
| `status [--json]` | ログイン状態を表示します。保存済みのプロファイルがある場合は、ヘッドレス Chrome を起動します。 |
| `logout [--json]` | `<home>/chrome-profile` を削除します。 |
| `doctor [--json]` | Chrome バイナリ、`<home>` とファイル権限、インスタンスロック、ログイン状態、および稼働中の Google Flow Music フロントエンドの内部 API ルートとレスポンスフィールドを確認します。 |

`login`、`status`、`logout` は `music_login` と同じアクションを使用し、結果フィールドごとに `key: value` を 1 行ずつ出力します。`--json` を付けると、`music_login` の結果オブジェクトを出力します。`doctor` はチェックごとに 1 行を出力し、ステータスは `ok`、`warn`、`fail`、`skip` のいずれかです。

サブコマンドが最後まで実行され、`doctor` のチェックが `fail` を報告しない場合、終了ステータスは `0` です。`warn` または `skip` の結果（たとえば未ログインの場合）でも終了ステータスは `0` です。`doctor` のチェックが `fail` を報告した場合、またはエラーが発生した場合（たとえばログインのタイムアウトや、実行中の別の `flow-music-mcp` が Chrome プロファイルを使用している場合）は `1` です。フラグの値が無効な場合は `2` です。

### フロントエンドの変更を検出する

Google Flow Music には公開 API がありません。各ツールは Web アプリケーションの内部 API を呼び出すため、フロントエンドの更新によってルート名やレスポンスが変わることがあります。次の 4 つのチェックがそのような変更を検出します。いずれもジョブを開始せず、クレジットも消費しません。

| チェック | コマンド | ログイン | 確認内容 |
| :--- | :--- | :--- | :--- |
| ルート一覧 | `cargo xtask api-routes` | 不要（オフライン） | `ts/contract.ts` の `API_ROUTES` が `ts/` が呼び出す API ルートと一致し、`src/` が API ルートを呼び出さないこと。`cargo xtask check` と `cargo xtask ci` にこのチェックが含まれます。 |
| `api-routes` | `flow-music-mcp doctor` | 不要 | ページが `API_ROUTES` の各ルートに、認証情報なしの GET リクエストを 1 回送信します。存在しないルートと同じ HTTP ステータスを返すルートがあると、チェックは失敗します。ID を含むルートでは、そのステータスはプローブ用 ID のレコードがないことを意味する場合もあるため、チェックは未確認として報告するだけで失敗しません。 |
| `api-fields` | `flow-music-mcp doctor` | 必要 | ページがアカウント、クレジット、プラン、各一覧の最初のページ、1 曲、1 つのセッションを読み取ります。リクエストが失敗した場合、またはコードが読み取るレスポンスフィールドが存在しないか型が異なる場合、チェックは失敗します。曲については、`duration.status` フィールドと、ステータスが `completed` のときの `audio_url` フィールドも対象です。ジョブがこれらのフィールドを待つためです。 |
| `api-model` | `flow-music-mcp doctor` | 必要 | ページがモデル一覧（`GET /__api/models`）を読み取ります。ページと同じく、Producer リクエストは一覧の既定モデルを選択モデルとして送信します。このチェックはそのモデルと、使用する曲ツールを表示します。"Lyria 4" は `lyria__write_song_plan` と `lyria__generate_song`、その他のモデルは `audio__create_song` と `audio__render_edit` を使用します。レスポンスにモデル名がない場合、チェックは失敗します。既定マークを持つモデルがない場合は `warn` を報告します。 |

次の値を読み取るチェックはありません。サイトにこれらを返すリクエストがないためです：`ts/music_producer.ts` のクライアントコンテキストのその他のフィールド、`ts/music_lyrics.ts` の歌詞識別子の名前空間、`ts/music_args.ts` の「music」動画のクレジット見積もり。フロントエンドの更新後にジョブが失敗した場合は、ページのスクリプトと比較してください。

2 つの `flow-music-mcp` プロセスは同じデータディレクトリを同時に使用できないため、`doctor` を実行する前に MCP クライアントを停止してください。失敗したチェックは、該当するルートまたはフィールドを示します。修正するには、`https://www.flowmusic.app` でブラウザー開発者ツールのネットワークパネルから新しいルートまたはフィールドを見つけ、`ts/` のランタイムと `ts/contract.ts` を変更して、チェックを再実行します。ランタイムの新しいリリースは、`flow-music-mcp` の新しいリリースなしでユーザーに届きます。

`Flow Music Contracts` ワークフローは、6 時間ごとに未ログイン状態でルート一覧のチェックと `doctor` を実行し、結果の表を実行サマリーに書き込みます。スケジュール実行が失敗すると、Issue `Google Flow Music front-end drift` を作成または更新します。その後の実行が成功すると、その Issue を閉じます。

これらのチェックは、クレジットを消費する呼び出しのリクエスト本文、Producer ツール名、ジョブストリームのイベントを対象にしません。これらの変更は、実際のジョブが失敗したときにのみ判明します。

### HTTP トランスポート

`flow-music-mcp serve --http <IP:PORT>` は標準入出力の代わりに、`http://<IP:PORT>/mcp` で Streamable HTTP により MCP を提供します。すべての HTTP クライアントは 1 つの Chrome プロセスと 1 つのジョブキューを共有します。

| `serve` オプション | 環境変数 | 効果 |
| :--- | :--- | :--- |
| `--http <IP:PORT>` | `FLOW_MUSIC_MCP_HTTP` | このアドレスで待ち受ける（例：`127.0.0.1:8765`、`0.0.0.0:8765`） |
| `--http-token <TOKEN>` | `FLOW_MUSIC_MCP_HTTP_TOKEN` | 各リクエストに `Authorization: Bearer <TOKEN>` を要求する |

- トークンを設定しない場合、`flow-music-mcp` はループバックアドレスでのみ待ち受け、ループバックの `Host` ヘッダーのみを受け付けます。
- 他のコンピューターからの接続を受け付けるには、トークンを設定してください。トークンを設定すると、`flow-music-mcp` は任意のアドレスと任意の `Host` ヘッダーを受け付けます。ループバック以外のアドレスでトークンを設定しない場合、`flow-music-mcp` はエラーで終了します。
- 同じコンピューターの他のユーザーはコマンドラインを見られるため、トークンはコマンドラインではなく `FLOW_MUSIC_MCP_HTTP_TOKEN` で設定してください。十分に長いランダムな値を使用してください。
- サーバーは平文の HTTP を使用します。VPN など信頼できるネットワークでのみ使用するか、前段に TLS プロキシを置いてください。

### ランタイムパッケージの更新

ブラウザランタイムは、`flow-music-mcp` が Flow Music ページに `window.__flowMusicMcp` として注入するスクリプトで、内部 API リクエストを送信します。`flow-music-mcp` は新しい `flow-music-mcp` をリリースしなくても、内蔵ランタイムをより新しい署名済みランタイムパッケージに置き換えられます。

- **提供元**：[`flow-music-mcp-runtime`](https://github.com/ByteLandTechnology/flow-music-mcp-runtime) リポジトリがランタイムのソースを持ち、パッケージをリリースします。各リリースには `manifest.json`、`manifest.json.sig`、`runtime.js` の 3 ファイルがあります。
- **確認**：`flow-music-mcp serve` は起動の 20 秒後に最新リリースを確認し、その後 6 時間ごとに確認します。`flow-music-mcp doctor` は 1 回確認し、結果を `runtime-package` として表示します。
- **署名**：`manifest.json` の Ed25519 署名がバイナリ内の公開鍵と一致し、`runtime.js` の SHA-256 ダイジェストがマニフェストと一致し、インターフェースのバージョンがバイナリと一致し、パッケージのバージョンが現在より新しい場合にだけ受け入れます。どれかの確認に失敗すると、現在のランタイムを使い続けます。
- **有効化**：新しいパッケージは `<home>/compat/`（Unix では `0600` ファイル）に保存され、ランタイム呼び出しとダウンロードが実行されていないときに有効になり、開いているページに注入されます。次回の起動時には `<home>/compat/` から読み込み、署名を再確認します。
- **状態**：`music_status` の `runtime_package` フィールドに、現在のパッケージ、取得元（`built-in`、`cache`、`download`）、前回の確認結果が表示されます。
- **非公開リポジトリ**：`FLOW_MUSIC_MCP_COMPAT_TOKEN` にリポジトリを読める GitHub トークンを設定してください。
- **無効化**：`--no-compat-update`（または `FLOW_MUSIC_MCP_NO_COMPAT_UPDATE=1`）を指定して起動します。この場合、バイナリ内蔵のランタイムだけを使い、GitHub に接続しません。

### グローバルオプション

これらのオプションはサブコマンドの前後どちらにも書けます。フラグは対応する環境変数に優先します。

| オプション | 環境変数 | 説明 |
| :--- | :--- | :--- |
| `--home <PATH>` | `FLOW_MUSIC_MCP_HOME` | データのルートディレクトリ。既定値: `~/.flow-music-mcp`。 |
| `--chrome <PATH>` | `FLOW_MUSIC_MCP_CHROME` | Chrome または Chromium のバイナリ。既定値: 自動検出。 |
| `--cdp-port <PORT>` | `FLOW_MUSIC_MCP_CDP_PORT` | 固定のローカル CDP ポート（`1`〜`65535`）。既定値: Chrome が選ぶ空きポート。 |
| `--pause <MIN[,MAX]>` | `FLOW_MUSIC_MCP_PAUSE` | キュー内のジョブ間のランダムな待機秒数（`0`〜`86400`）。値が 1 つの場合は固定の待機、`0` は待機なし。既定値: `5,15`。 |
| `--no-compat-update` | `FLOW_MUSIC_MCP_NO_COMPAT_UPDATE` | 署名済みランタイムパッケージをダウンロードせず、バイナリ内蔵のランタイムだけを使う。[ランタイムパッケージの更新](#ランタイムパッケージの更新)を参照。既定値：オフ。 |
| `--compat-source <SOURCE>` | `FLOW_MUSIC_MCP_COMPAT_SOURCE` | ランタイムパッケージのリリース元：GitHub リポジトリ `OWNER/NAME`、または 3 つのパッケージファイルを置いた HTTPS ディレクトリの URL。既定値：`ByteLandTechnology/flow-music-mcp-runtime`。 |
| `-h`, `--help` | — | ヘルプを表示して終了します。 |
| `-V`, `--version` | — | バージョンを表示して終了します。 |

値が無効な場合、`flow-music-mcp` は標準エラー出力にエラーを書き込み、Chrome を起動する前に終了します。

### 0.2 からのアップグレード

- MCP クライアント設定の `"args"` に `serve` を追加します。
- `FLOW_MUSIC_MCP_CHROME_CDP_PORT` を `FLOW_MUSIC_MCP_CDP_PORT` に置き換えます。
- `FLOW_MUSIC_MCP_PAUSE_MIN_S` と `FLOW_MUSIC_MCP_PAUSE_MAX_S` を `FLOW_MUSIC_MCP_PAUSE`（たとえば `5,15`）に置き換えます。

## MCP リソース

| URI | 内容 |
| :--- | :--- |
| `music://downloads/{id}` | SQLite レコード ID で指定するダウンロード済みファイル。 |
| `music://downloads/asset/{asset_id}` | クリップ ID または動画 ID の最新のダウンロード済みファイル。 |

`resources/read` は 64 MiB までのファイルを返します。それより大きいファイルには、`music_downloads` のアクション `read_chunk` を使用してください。

## ジョブ

キュー型のツールは、8 文字の `id` を持つジョブオブジェクトを返します。結果を取得するには `music_wait` を呼び出します。終了したジョブの `status` は `done`、`failed`、または `cancelled` で、次のフィールドを持ちます。

| フィールド | 説明 |
| :--- | :--- |
| `created` | 新しいクリップ、歌詞、または動画の ID。 |
| `files` | ダウンロードのローカルファイルパス。 |
| `resources` | ダウンロードの `music://downloads/{id}` URI。 |
| `result` | ジョブの種類に固有のデータ: クリップの概要、歌詞、Producer の返信、または動画データ。 |
| `conversation_id` | ジョブが使用したセッション。 |
| `error` | 失敗したジョブのエラーテキスト。 |

## セッション

### `music_status`

Google Flow Music のセッション状態、ジョブキュー、ダウンロードインデックス、ブラウザーの状態を報告します。probe=true を設定すると、Chrome を起動してアカウント、プラン、クレジットを読み取ります。

時間のかかる操作を待つツールは、45 秒後に `pending: true` と `task_id` を返し、操作は続きます。`music_status` は `background_tasks` にこれらのタスクの最新 20 件を表示します。各項目には `task_id`、`tool`、`state`（`running`、`done`、`failed`）、およびツールの `result` または `error` があります。この一覧はメモリ内にあり、再起動後は空になります。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `probe` | boolean | いいえ | 必要に応じて Chrome を起動し、アカウント、プラン、クレジットを読み取ります（既定値 false）。 |

### `music_login`

可視の Google Chrome ウィンドウで Google Flow Music にログインする（アクション "login"）、セッションを報告する（"status"）、または保存済みのセッションを削除します（"logout"）。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `action` | string | いいえ | アクション名: "login"（別名 "start"）、"status"、または "logout"（別名 "reset_session"）。 |
| `force` | boolean | いいえ | 対話型ログインの開始前に、保存済みの Chrome プロファイルを削除します（既定値 false）。 |
| `timeout_secs` | integer | いいえ | ログイン完了までの最大待機時間（秒）（既定値 180、範囲 15〜3600）。 |
| `wait` | boolean | いいえ | "login" の実行中、Chrome でログインが完了するまで待機します（既定値 true）。 |

## 作成ジョブ

### `music_generate`

Lyria による曲の生成ジョブをキューに入れます（クレジットを消費します）。サウンドプロンプトと、任意で歌詞、インストゥルメンタル、BPM、長さ、タイトル、シード、プロンプト画像を指定します。歌詞、BPM、長さはヒントです。ジョブは終了時にオーディオをダウンロードします。結果を取得するには music_wait を使用します。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `bpm` | integer | いいえ | 1 分あたりの拍数で示すテンポのヒント。この値はサウンドプロンプトに入ります。 |
| `download` | boolean | いいえ | 完成したオーディオをダウンロードします（既定値 true）。 |
| `format` | string | いいえ | ダウンロード形式: "m4a"（既定値）、"wav"、または "mp3"。 |
| `image_id` | string | いいえ | プロンプト画像として使用する、`music_upload` から取得した画像 ID。 |
| `instrumental` | boolean | いいえ | ボーカルのないインストゥルメンタル曲を作成します（既定値 false）。 |
| `length_s` | integer | いいえ | 秒単位の長さのヒント。モデルが異なる長さで作成する場合があります。 |
| `lyrics` | string | いいえ | 歌詞テキスト。モデルは歌詞を目安として使用し、変更する場合があります。省略するとモデルが歌詞を書きます。 |
| `lyrics_id` | string | いいえ | `music_lyrics` から取得した歌詞 ID。設定すると、ツールは `lyrics` を無視します。"Lyria 4" 以外のモデルは `length_s` も無視します。ソングプランのモデル（"Lyria 4"）は歌詞テキストを必要とします。ページは直近 200 件の `music_lyrics` ジョブの歌詞テキストを保存するため、それらのジョブが返した ID だけが使えます。 |
| `model` | string | いいえ | サイトのモデル選択にあるモデル名。例: "Lyria 4"。既定値: サイトの既定モデル。 |
| `prompt` | string | はい | サウンドの説明: ジャンル、楽器、ムード、ボーカルスタイル。 |
| `seed` | integer | いいえ | 再現可能な結果を得るためのシード。 |
| `session_id` | string | いいえ | 既存のセッション ID。省略すると新しいセッションを作成します。 |
| `title` | string | いいえ | 曲のタイトル（既定値 "Untitled"）。 |

"Lyria 4" では、ページと同じく 2 段階で曲を作成します。`lyria__write_song_plan` がソングプランを書き、`lyria__generate_song` がそれをレンダリングします。サウンドプロンプト、BPM、長さ、インストゥルメンタル指定はプランのユーザー意図に入ります。タイトルがない場合はプランがタイトルを選びます。結果には `model`、`song_plan_id`、`song_plan`（プランのタイトル、歌詞、サウンドプロンプト）が含まれます。

### `music_lyrics`

歌詞ジョブをキューに入れます。プロンプトから新しい歌詞を書くか、既存の歌詞を編集します。結果には、歌詞テキスト、タイトル、それに合うサウンドプロンプトが含まれます。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `action` | string | いいえ | アクション: "write"（既定値）は `prompt` から新しい歌詞を作成します。"edit" は `prompt` に従って `lyrics` または `lyrics_id` を変更します。 |
| `lyrics` | string | いいえ | "edit" で編集する既存の歌詞テキスト。 |
| `lyrics_id` | string | いいえ | "edit" で編集する既存の歌詞 ID。 |
| `prompt` | string | はい | 作詞者への指示。 |
| `session_id` | string | いいえ | 既存のセッション ID。省略すると新しいセッションを作成します。 |

### `music_edit`

曲の編集をキューに入れます（クレジットを消費します）。"extend" は新しいオーディオを追加し、"replace" は時間範囲を書き直し、"cover" はメロディーを保ったまま曲のスタイルを変えます。結果は新しいクリップです。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `action` | string | はい | 編集アクション: "extend"、"replace"、または "cover"。 |
| `clip_id` | string | はい | ソースクリップ ID。 |
| `download` | boolean | いいえ | 完成したオーディオをダウンロードします（既定値 true）。 |
| `extend_from_s` | number | いいえ | "extend" の開始位置（秒）。既定値: クリップの末尾。 |
| `extend_s` | number | いいえ | "extend" で追加する新しいオーディオの秒数（既定値 30）。 |
| `format` | string | いいえ | ダウンロード形式: "m4a"（既定値）、"wav"、または "mp3"。 |
| `instruction` | string | いいえ | 編集の指示。例: "add a guitar solo"。既定値: アクションの汎用的な指示。 |
| `model` | string | いいえ | サイトのモデル選択にあるモデル名。例: "Lyria 4"。既定値: サイトの既定モデル。 |
| `regions` | array of Region | いいえ | "replace" で書き直す範囲。 |
| `seed` | integer | いいえ | 再現可能な結果を得るためのシード。 |
| `session_id` | string | いいえ | 編集に使用するセッション ID。既定値: ソースクリップのセッション。 |
| `strength` | number | いいえ | "cover" でのソースとの類似度。0〜1（既定値 0.5）。 |
| `title` | string | いいえ | 新しいクリップのタイトル。既定値: ソースのタイトルの後に括弧付きのアクション名。 |

"Lyria 4" では、ページと同じく編集はソングプランになります。ソースクリップが参照クリップ、指示がユーザー意図です。"extend" は `extend_from_s` から `extend_s` 秒の範囲を変更します。既定の開始位置はクリップの末尾の 2 秒前です。"cover" は `strength` をプロンプト強度として送信します（最小 0.01）。

### `music_stems`

曲をボーカル、ドラム、ベース、その他に分けるステム分離をキューに入れます。ジョブは 4 つのステムをダウンロードします。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `clip_id` | string | はい | ソースクリップ ID。 |
| `download` | boolean | いいえ | 4 つのステム（ボーカル、ドラム、ベース、その他）をダウンロードします（既定値 true）。 |
| `format` | string | いいえ | ダウンロード形式: "m4a"（既定値）、"wav"、または "mp3"。 |
| `session_id` | string | いいえ | ジョブに使用するセッション ID。既定値: ソースクリップのセッション。 |

### `music_chat`

Google Flow Music の Producer エージェントへのメッセージをキューに入れます。Producer は歌詞の作成、曲の生成と編集、ステムの分離、Spaces の構築、ミュージックビデオの企画を自分で行えるため、メッセージがクレジットを消費する場合があります。会話を続けるには、セッション ID を使用します。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `download` | boolean | いいえ | 返信で作成された新しいクリップのオーディオをダウンロードします（既定値 true）。 |
| `format` | string | いいえ | ダウンロード形式: "m4a"（既定値）、"wav"、または "mp3"。 |
| `message` | string | はい | Producer エージェントへのメッセージ。 |
| `session_id` | string | いいえ | 既存のセッション ID。省略すると新しいセッションを作成します。 |
| `timeout_secs` | integer | いいえ | 返信の最大待機時間（秒）（既定値 900、範囲 30〜3600）。 |

### `music_video`

ミュージックビデオの一覧表示、取得、状態確認、削除を行います。アクション "create" は曲の新しい動画をキューに入れます。種類 "social" は短い 720p の縦型クリップを作成し、レンダリングの完了を待って MP4 をダウンロードします。サーバーはクレジットなしで作成する場合があります。種類 "music" は曲の区間、映像の指示、任意のスタイル画像からカスタムミュージックビデオを作成します。動画 1 秒あたり約 12.5 クレジットを消費し（既定値 30 秒）、レンダリングの完了（約 5 分）を待って MP4 をダウンロードします。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `action` | string | いいえ | アクション: "list"（既定値）、"get"、"status"、"delete"、または "create"（キューに入り、クレジットを消費します）。 |
| `aspect_ratio` | string | いいえ | "music" 動画のアスペクト比: "9:16"（既定値）または "16:9"。 |
| `clip_id` | string | いいえ | "create" に使用する曲のクリップ ID。 |
| `download` | boolean | いいえ | 動画のレンダリング完了を待ってダウンロードします（既定値 true）。 |
| `id` | string | いいえ | "get"、"status"、"delete" に使用するミュージックビデオ ID。 |
| `instructions` | string | いいえ | "music" 動画の映像の指示。例: シーンとスタイル。 |
| `kind` | string | いいえ | "create" の動画の種類: "music"（既定値。クレジットを消費するカスタムミュージックビデオ）または "social"（短い縦型クリップ）。 |
| `length_s` | integer | いいえ | 動画の長さ（秒）（"social" は既定値 15、"music" は既定値 30）。"music" 動画は 1 秒あたり約 12.5 クレジットを消費します。 |
| `limit` | integer | いいえ | "list" で返す動画の最大数（既定値 20）。 |
| `offset` | integer | いいえ | "list" でスキップする動画の数（既定値 0）。 |
| `session_id` | string | いいえ | "create" に使用する既存のセッション ID。省略すると新しいセッションを作成します。 |
| `show_lyrics` | boolean | いいえ | "music" 動画に歌詞を表示します（既定値 false）。 |
| `start_s` | number | いいえ | "music" 動画の曲内の開始位置（秒）（既定値 0）。 |
| `style_image_url` | string | いいえ | "music" 動画のスタイル参照画像の URL。例: music_upload の image_url。 |

## キュー制御

### `music_wait`

キュー内または実行中の Google Flow Music ジョブの完了を待ちます。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `id` | string | いいえ | `ids` を省略した場合に待機する単一のジョブ ID。 |
| `ids` | array of string | いいえ | 待機するジョブ ID（省略するとすべてのジョブを待機します）。 |
| `timeout` | integer | いいえ | 最大待機時間（秒）（既定値 600）。1 回の呼び出しは最大 45 秒後に `pending: true` を返します。 |

### `music_cancel`

キュー内または実行中の Google Flow Music ジョブをキャンセルします。キュー内のジョブは credits を消費しません。実行中のジョブでは、ツール呼び出しがすでに開始した clip をサーバーがレンダリングし続け、その credits を消費します。キャンセルで停止するのは、待機、ダウンロード、セッションです。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `id` | string | はい | キューの 8 文字のジョブ ID。 |

### `music_retry`

失敗またはキャンセルされた Google Flow Music ジョブを再実行します。再度クレジットを消費します。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `id` | string | はい | キューの 8 文字のジョブ ID。 |

## ライブラリ

### `music_songs`

Google Flow Music ライブラリ内の曲（クリップ）の一覧表示、取得、名前変更、公開設定の変更、削除を行います。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `action` | string | いいえ | アクション: "list"（既定値）、"favorites"、"get"、"rename"、"privacy"、または "delete"。 |
| `ids` | array of string | いいえ | "get" と "delete" に使用するクリップ ID、または "rename" と "privacy" に使用する 1 つのクリップ ID。 |
| `include_disliked` | boolean | いいえ | "list" で低評価の曲を含めます（既定値 false）。 |
| `limit` | integer | いいえ | "list" と "favorites" で返す曲の最大数（既定値 20、最大 100）。 |
| `offset` | integer | いいえ | "list" と "favorites" でスキップする曲の数（既定値 0）。 |
| `privacy` | string | いいえ | "privacy" の新しい公開設定: "public"、"unlisted"、または "private"。 |
| `title` | string | いいえ | "rename" の新しいタイトル。 |

### `music_sessions`

Google Flow Music のセッション（Producer との会話）の一覧表示、トランスクリプトの読み取り、作成、名前変更、停止、削除を行います。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `action` | string | いいえ | アクション: "list"（既定値）、"get"、"create"、"rename"、"stop"、または "delete"。 |
| `delete_songs` | boolean | いいえ | "delete" でセッションの曲も削除します（既定値 false）。 |
| `delete_spaces` | boolean | いいえ | "delete" でセッションの Spaces も削除します（既定値 false）。 |
| `delete_videos` | boolean | いいえ | "delete" でセッションのミュージックビデオも削除します（既定値 false）。 |
| `id` | string | いいえ | "get"、"rename"、"stop"、"delete" に使用するセッション ID。 |
| `limit` | integer | いいえ | "list" で返すセッションの最大数（既定値 30、最大 100）。 |
| `offset` | integer | いいえ | "list" でスキップするセッションの数（既定値 0）。 |
| `title` | string | いいえ | "rename" の新しいタイトル。 |

### `music_playlists`

プレイリストの一覧表示、取得、作成、更新、削除を行い、プレイリスト内の曲の追加、削除、並べ替えを行います。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `action` | string | いいえ | アクション: "list"（既定値）、"favorites"、"get"、"create"、"update"、"delete"、"add"、"remove"、または "reorder"。 |
| `clip_ids` | array of string | いいえ | "add" と "remove" に使用するクリップ ID、または "reorder" の新しい完全な順序。 |
| `description` | string | いいえ | "create" と "update" に使用するプレイリストの説明。 |
| `id` | string | いいえ | "list"、"favorites"、"create" 以外のすべてのアクションに使用するプレイリスト ID。 |
| `limit` | integer | いいえ | "list" で返すプレイリストの最大数（既定値 20、最大 100）。 |
| `name` | string | いいえ | "create" と "update" に使用するプレイリスト名。 |
| `offset` | integer | いいえ | "list" でスキップするプレイリストの数（既定値 0）。 |

### `music_spaces`

Spaces（インタラクティブな楽器とツール）の一覧表示、取得、公開設定の変更、削除を行います。Space を作成するには、music_chat で Producer に内容を説明してください。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `action` | string | いいえ | アクション: "list"（既定値）、"get"、"privacy"、または "delete"。Space は music_chat で作成します。 |
| `id` | string | いいえ | "get"、"privacy"、"delete" に使用する Space のバージョン ID（"list" の "id" フィールド）。 |
| `include_files` | boolean | いいえ | 各 Space のソースファイルを含めます（既定値 false）。 |
| `limit` | integer | いいえ | "list" で返す Space の最大数（既定値 20、最大 100）。 |
| `offset` | integer | いいえ | "list" でスキップする Space の数（既定値 0）。 |
| `privacy` | string | いいえ | "privacy" の新しい公開設定: "public"、"unlisted"、または "private"。 |

### `music_upload`

ローカルのオーディオファイル（music_edit と music_stems で使用できるクリップになります）または画像ファイル（music_generate 用の画像 ID を返します）をアップロードします。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `kind` | string | いいえ | ファイルの種類: "audio" または "image"。既定値: ファイル形式から判定。 |
| `path` | string | はい | ローカルのオーディオファイル（4 分未満かつ 40 MiB 未満）または画像ファイル（5 MiB 未満）の絶対パス。 |

## ファイル

### `music_download`

曲のオーディオ（m4a、wav、または mp3）、動画、カバーアート、またはミュージックビデオを、ローカルのダウンロードディレクトリにダウンロードします。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `format` | string | いいえ | "audio" のオーディオ形式: "m4a"（既定値）、"wav"、または "mp3"。 |
| `id` | string | はい | "audio" と "image" に使用するクリップ ID、または "video" に使用するクリップ ID かミュージックビデオ ID。 |
| `kind` | string | いいえ | ダウンロード対象: "audio"（既定値）、"video"、または "image"（カバーアート）。 |

### `music_downloads`

ローカルにダウンロードしたファイルの一覧表示、詳細確認、バイナリチャンクの読み取り、整理、削除、全消去を行います。

| パラメーター | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `action` | string | いいえ | アクション名: "list"（既定値）、"get"、"read_chunk"、"delete"、"prune"、または "clear"。 |
| `asset_id` | string | いいえ | "get"、"read_chunk"、または "delete" に使用する Google Flow Music のクリップ ID または動画 ID。 |
| `existing_only` | boolean | いいえ | "list" で、ファイルが現在ディスク上に存在する行のみを返します（既定値 false）。 |
| `id` | integer | いいえ | "get"、"read_chunk"、または "delete" に使用するダウンロードレコードの行 ID。 |
| `kind` | string | いいえ | "list" のファイル種類フィルター: "audio"、"stem"、"video"、"image"、または "all"（既定値）。 |
| `length` | integer | いいえ | "read_chunk" の最大チャンクサイズ（バイト）（1..=4_194_304、既定値 1_048_576）。 |
| `limit` | integer | いいえ | "list" で返すダウンロードレコードの最大数（1..=500、既定値 50）。 |
| `offset` | integer | いいえ | "read_chunk" でのダウンロード済みファイル内のバイトオフセット（既定値 0）。 |
| `older_than_days` | integer | いいえ | アクションが "clear" の場合、この日数より前にダウンロードしたファイルのみを削除します。 |
| `query` | string | いいえ | "list" で、アセット ID、名前、プロンプト、ファイル名、またはパスに一致する、大文字と小文字を区別しない部分文字列。 |
| `session_id` | string | いいえ | "list" で、Google Flow Music のセッション ID によって絞り込みます。 |
