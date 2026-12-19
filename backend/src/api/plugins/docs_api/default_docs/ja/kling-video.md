# Kling 動画生成

OpenAI 互換：`POST /v1/video/generations`。ネイティブ 4 系統（3.0 / 4.0 / 4.5 / Omni）：`POST /text-to-video/${model_id}`、`POST /image-to-video/${model_id}`、`POST /omni-video/${model_id}`、`POST /draft-to-video/${model_id}`（詳細は [Kling ネイティブプロトコル]({{doc:kling-ai}}) を参照）。

* **送信**：`POST /v1/video/generations` またはネイティブルート `POST /text-to-video/${model_id}`、`POST /image-to-video/${model_id}`、`POST /omni-video/${model_id}`、`POST /draft-to-video/${model_id}`
* **照会**：互換ルート `GET /v1/video/generations/{task_id}` または `/v1/tasks/{task_id}`；ネイティブルート `GET /tasks?task_ids=${task_id}`

---

## 1. 動画生成タスク送信コード例 (POST)

* **HTTP Method**: `POST`
* **リクエストパス**: `https://{{domain}}/v1/video/generations`
* **認証ヘッダー**: `Authorization: Bearer sk-your_token`

### A. クラシックテキストから動画生成
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "繁華街のネオン輝く雨夜、傘をさした歩行者が水たまりのある路面をゆっくり歩いている、実写映画スタイル、まだらな光と影",
    "negative_prompt": "映像のぼやけ、低画質、手足の崩壊、透かし",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. クラシック画像から動画生成 (先頭・末尾フレーム制御)
2 枚の画像 URL を渡すと、1 枚目が先頭フレーム、2 枚目が末尾フレームとなり、両者間の滑らかなトランジションを生成します。
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "1枚目の画像の笑顔の人物から、2枚目の画像の驚いた表情へと滑らかに移行し、リアルで自然な動きにする",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### C. 複数画像融合参照 (Kling-v3-omni 限定)
`kling-v3-omni` は複数画像参照に対応しています。オブジェクト形式で各画像に `role`（`first_frame`、`reference_image` など）を指定できます。
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "画像1のヒロインと画像2のレトロなカフェシーンを参考に、滑らかなクレーンカメラワークの映像を生成する",
    "images": [
      {
        "url": "https://example.com/character.png",
        "role": "first_frame"
      },
      {
        "url": "https://example.com/coffee_shop.png",
        "role": "reference_image"
      }
    ],
    "duration": 5
  }'
```

### D. 画像参照 + 動画参照マルチモーダル混合生成 (Kling-v3-omni 限定)
画像と動画の両方を参照素材として同時に渡すことができます。`role`（または等価な `type`）を使うことで画像の用途をより正確に指定できます。
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "画像1の人物を主人公とし、動画2の太極拳の型と動きを完全に再現する、滑らかな動作、HD実写風",
    "images": [
      {
        "url": "https://example.com/my_character.png",
        "role": "reference_image"
      }
    ],
    "videos": [
      "https://example.com/taichi_motion.mp4"
    ],
    "duration": 5
  }'
```

### E. Kling 4.5 (`kling-4.5`)
テキスト生成、先頭／先頭・末尾フレーム、`480p` 下書き、`1080p` 変換に対応（`4`–`45`秒；参照画像・動画・音声は非対応）：

* **テキスト／先頭・末尾フレーム（`1080p`；テキスト時は `images` 省略、1 枚=先頭、2 枚=先頭・末尾）**：
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "海辺の夕日、カメラがゆっくり寄るシネマティックな映像",
    "images": ["https://example.com/first.png", "https://example.com/last.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

* **`480p` 下書き＆`1080p` 変換**（`resolution: "480p"` で `draft: true` を自動付与、明示指定も互換；変換時は `draft_id` または `draft_task_id` にタスク `id` か `/tasks` の `outputs[0].id` を指定）：
```bash
# 1) 480p 下書きを生成（resolution: "480p" のみで可）
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "海辺の夕日、カメラがゆっくり寄る",
    "resolution": "480p",
    "ratio": "16:9",
    "duration": 5
  }'

# 2) draft_id から 1080p 本番へ変換（draft_task_id も互換）
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "draft_id": "video_task_xyz789",
    "resolution": "1080p"
  }'
```

---

## 2. ポーリングによるタスク結果取得 (GET)

* **リクエストパス**: `/v1/video/generations/{task_id}` または `/v1/tasks/{task_id}`
* **呼び出し例**：
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 完全パラメータ辞書

| OpenAI 互換パラメータ名 | タイプ | 必須 | デフォルト値 | 説明と制限事項 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **はい** | - | 動画生成モデル名（例：`kling-v3-omni`、`kling-4.5`）。 |
| `prompt` | `string` | **はい** | - | 画面の動きの説明。文字数上限 2000 文字。 |
| `negative_prompt` | `string` | いいえ | - | 不要な画面要素や品質劣化を回避するためのネガティブプロンプト。 |
| `images` / `image_urls` | `array` | いいえ | - | 画像リンクまたは `{url, role/type}` 配列（1 枚=先頭、2 枚=先頭・末尾）。v3 は `first_frame` / `middle_frame` / `last_frame` / `refer_image` 対応、`kling-4.5` は先頭・末尾のみ（参照画像非対応）。 |
| `videos` | `array` | いいえ | - | **（v3-omni 限定）** 動画参照リンクまたはオブジェクト配列。 |
| `resolution` | `string` | いいえ | `"720p"` | 解像度。v3 は `"720p"` / `"1080p"` / `"4k"`、`kling-4.5` 本番は `"1080p"`、`"480p"` 指定時は自動で下書きモード。 |
| `ratio` | `string` | いいえ | `"16:9"` | 動画比率。`"16:9"`・`"9:16"`・`"1:1"`（`kling-4.5` は `"21:9"`・`"4:3"`・`"3:4"` も可）。 |
| `duration` | `integer` | いいえ | `5` | 生成秒数（整数秒、v3 は `3`–`15`、`kling-4.5` は `4`–`45`）。 |
| `draft` | `boolean` | いいえ | `false` | **（kling-4.5 任意）** `480p` 指定時に自動有効、`true` 明示も互換；変換時は指定不可。 |
| `draft_id` / `draft_task_id` | `string` | いいえ | - | **（kling-4.5）** `1080p` 変換時の下書き ID（公式 `draft_id`・`draft_task_id` 両対応、タスク `id` または `/tasks` の `outputs[0].id` 指定可；`duration`・`ratio`・`draft`・`generate_audio` 指定不可）。 |
| `generate_audio` | `boolean` | いいえ | `false` | `true` 効果音生成 / `false` ミュート。 |
| `camera_control` | `object` | いいえ | - | カメラワーク制御。`pan`、`tilt`、`zoom`、`roll` などを含められます。 |

---

## 4. レスポンス例 (200 OK)

* **タスク送信レスポンス**：
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **照会結果レスポンス（完了）**：
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```
