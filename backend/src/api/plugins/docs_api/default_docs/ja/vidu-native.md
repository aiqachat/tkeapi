# Vidu 公式ネイティブプロトコルガイド

クライアントがすでに Vidu 公式 SDK またはネイティブのリクエストペイロードを使用している場合は、Base URL を本プラットフォームに向けるだけで、Vidu 公式のネイティブパスとフィールドをシームレスに利用できます。[Vidu 開発者ドキュメントセンター](https://platform.vidu.cn/docs)

### 1. 動画モデルエンドポイント (公式ネイティブ)
* **テキストから動画生成 (Text-to-Video)**: `POST /ent/v2/text2video`（`viduq2` などテキストから動画生成に対応したモデルを選択する必要があります）
* **画像から動画生成 (Image-to-Video)**: `POST /ent/v2/img2video`（`viduq4-preview`、`viduq2` などに対応）
* **先頭・最終フレームから動画生成 (Start-End-to-Video)**: `POST /ent/v2/start-end2video`（`viduq2` など先頭・最終フレームに対応したモデルを選択する必要があります）
* **参照から動画生成 (Reference-to-Video)**: `POST /ent/v2/reference2video`（`viduq4-preview` などの複数被写体・音声参照モデルに対応）
* **タスクステータス照会と結果ポーリング**: `GET /ent/v2/tasks/{id}/creations`

### 2. 認証と共通仕様
* **認証方式**: リクエストヘッダーに統一して Bearer トークンを付与します：
  ```http
  Authorization: Bearer sk-your_token_here
  ```
* **タスク作成レスポンス**: タスク ID `task_id`、タスク種別 `type`、ステータス `state: "created"`、モデル名 `model`、および送信パラメータが含まれます。
* **照会ポーリングレスポンス**: タスク主キー `id`、タスク種別 `type`、タスクステータス `state`（`"success"` / `"failed"` / `"processing"` / `"queueing"`）、エラーコード `err_code`、および生成結果一覧 `creations`（各生成動画の `id`、`url`、`cover_url` を含む）が含まれます。

### 3. ネイティブ呼び出し例 (Curl)

#### A. 画像から動画生成タスクの送信 (viduq4-preview の例)
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "画面の中の少女が振り返って微笑み、そよ風が髪をなびかせる、リアルで自然な動き",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### B. テキストから動画生成タスクの送信 (テキスト入力対応モデルが必要)
```bash
curl -X POST https://{{domain}}/ent/v2/text2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq2",
    "prompt": "そよ風の吹く緑の草原の上を、かわいい子柴犬が楽しそうに駆け回る、明るい日差し、超高精細画質",
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### C. タスクステータスのポーリング
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

### 4. 互換性に関する説明
* 汎用的な標準クライアントや OpenAI SDK をご利用の場合は、引き続き `/v1/video/generations` を使用できます。
* Vidu 公式 SDK や公式フォーマットのスクリプトをすでに導入済みの場合は、直接 `/ent/v2/*` を使用できます。
* 2 種類のプロトコル入口は、同一のキー権限、負荷分散チャネル、および課金決済システムを共有しています。
