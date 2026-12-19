# MiniMax 動画生成

OpenAI 互換：`POST /v1/video/generations`。ネイティブパス：`/v2/video_generation`。[動画生成 API](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

MiniMax H3 は、テキストからの動画生成、先頭・最終フレーム画像からの動画生成、および画像・動画・音声を用いたマルチモーダル参照による動画生成に対応しています。現在、2 通りの呼び出し方式をサポートしています：

- OpenAI 互換：`POST /v1/video/generations` で送信し、`GET /v1/video/generations/{task_id}` でポーリング
- MiniMax 公式ネイティブ：`POST /v2/video_generation` で送信し、`GET /v2/query/video_generation/{task_id}` でポーリング

> **モードの排他仕様**：先頭・最終フレーム指定（`first_frame`/`last_frame`）と参照生成（`reference_image`/`reference_video`/`reference_audio`）は併用できません。

---

## 1. OpenAI 互換連携 (POST)

* **HTTP Method**: `POST`
* **リクエストパス**: `https://{{domain}}/v1/video/generations`
* **認証ヘッダー**: `Authorization: Bearer sk-your_token`

### A. テキストから動画生成

テキストから動画生成では `ratio` が必須かつ `adaptive` は指定できません。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "壮大なスペースオペラの予告編：女性艦長が展望窓の前に独り立ち、艦隊がワープで飛び去る中、艦橋が揺れ、彼女はその場に取り残される",
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. 画像から動画生成（先頭フレーム / 先頭・最終フレーム）

画像 1 枚の場合はデフォルトで先頭フレーム、2 枚の場合はデフォルトで先頭＋最終フレームになります。`role` を明示的に指定することも可能です。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "カメラが背景の人物へ寄り、ラーメンの丼から立ち上る湯気がいっそう濃くなり、動きが自然で滑らかにつながる",
    "images": [
      "https://example.com/first_frame.png",
      "https://example.com/last_frame.png"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

ロールを明示的に指定する例：

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "人物がゆっくりと振り返って微笑み、カメラがわずかにズームインする",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "resolution": "768P",
    "duration": 6
  }'
```

### C. 複数画像参照による動画生成

`role: "reference_image"`（同等のフィールド `type` も可）を使用します。参照生成モードでは先頭・最終フレームを同時に渡すことはできません。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "画像1のキャラクターの外見と画像2のカフェの風景を参照し、滑らかなクレーンワークでキャラクターがコーヒーを持って席に着く",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/cafe.png", "role": "reference_image" }
    ],
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. 画像＋動画＋音声マルチモーダル参照による生成

参照画像または参照動画が少なくとも 1 つ必要です。音声のみの指定はできません。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "キャラクターのセリフ：風に乗って、今を生きよう。声質は参照音声に従い、動きは参照動画に従う",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": [
      "https://example.com/motion_ref.mp4"
    ],
    "audios": [
      "https://example.com/voice_ref.mp3"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

---

## 2. OpenAI 互換ポーリング結果 (GET)

* **リクエストパス**: `/v1/video/generations/{task_id}` または `/v1/tasks/{task_id}`

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. MiniMax 公式ネイティブルート例

ネイティブルートは、すでに MiniMax 公式 SDK やリクエストボディで連携済みのクライアントに適しています。OpenAI 互換形式へ書き換える必要はなく、Base URL と認証情報を差し替えるだけでそのまま利用できます。

### A. ネイティブでのタスク送信

* **リクエストパス**: `/v2/video_generation`

```bash
curl -X POST https://{{domain}}/v2/video_generation \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "content": [
      { "type": "text", "text": "ネオンが輝く雨の夜の街で、カメラがゆっくりと前進し、人物が振り返ってカメラを見る" },
      { "type": "image_url", "image_url": { "url": "https://example.com/first_frame.png" }, "role": "first_frame" }
    ],
    "resolution": "2K",
    "duration": 5,
    "aigc_watermark": true
  }'
```

### B. ネイティブでのタスク照会

* **リクエストパス**: `/v2/query/video_generation/{task_id}`

```bash
curl -X GET https://{{domain}}/v2/query/video_generation/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 4. パラメータ詳細一覧

| パラメータ名 | 型 | 必須 | デフォルト値 | 説明・制限事項 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **はい** | - | 動画モデル。V2 チャネルでは現在 `MiniMax-H3` です（プラットフォーム上の実際の公開名に準拠）。 |
| `prompt` | `string` | OpenAI 互換では必須 | - | テキストプロンプト。OpenAI 互換ルート利用時に使用します。 |
| `images` / `image_urls` | `array` | いいえ | - | 画像 URL または `{url, role}`。デフォルト：1 枚→`first_frame`、2 枚→先頭・最終フレーム、3 枚以上→`reference_image`。ロールには `first_frame`/`last_frame`/`reference_image`（`type` も同等）を指定可能。参照画像は最大 9 枚まで。 |
| `videos` | `array` | いいえ | - | 参照動画 URL またはオブジェクト。デフォルトは `role=reference_video`、最大 3 本、1 本あたり約 2–15 秒、合計時間 ≤15 秒。 |
| `audios` | `array` | いいえ | - | 参照音声。デフォルトは `role=reference_audio`、最大 3 本。音声のみを単独の参照として指定することはできません。 |
| `content` | `array` | ネイティブルート推奨 | - | マルチモーダル配列。フラットなフィールドと併用された場合は `content` が優先されます。MiniMax 公式ネイティブルートに適しています。 |
| `resolution` | `string` | **はい*** | - | `768P` または `2K`。 |
| `duration` | `integer` | **はい*** | - | 生成する動画の秒数。`4`–`15` の範囲で指定します。 |
| `ratio` | `string` | 条件付き | - | テキストから動画生成では必須かつ `adaptive` 以外（`21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`）。画像から動画生成では入力画像により決定（`adaptive`）。参照生成では任意、デフォルトは `adaptive`。 |
| `watermark` / `aigc_watermark` | `boolean` | いいえ | `false` | `true` 透かしあり / `false` 透かしなし（両者同等）。 |
| `callback_url` | `string` | いいえ | - | タスクステータスのコールバック URL。 |

\* `resolution` / `duration` は明示的に指定してください。

---

## 5. レスポンス例

* **タスク送信レスポンス**：
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **照会結果レスポンス（完了）**：
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/minimax_h3.mp4"
    }
  ]
}
```
