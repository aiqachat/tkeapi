# HappyWan 動画生成

Alibaba Bailian のオールインワン動画モデル `happywan`（標準）および `happywan-prime`（高速）は、`480P`–`1080P`・最大 `45s` の音声付き生成、テキスト/首尾フレーム/全モーダル参照/編集/延長に対応します。公式情報：[HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference)。

- **OpenAI 互換（推奨）**：送信 `POST /v1/video/generations`、照会 `GET /v1/video/generations/{task_id}`（または `/v1/tasks/{task_id}`）
- **Bailian ネイティブ**：送信 `POST /api/v1/services/aigc/video-generation/video-synthesis`（`X-DashScope-Async: enable` 必須）、照会 `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **既定仕様と上限**：既定 `1080P`、`duration: -1`（自動、または `2`–`45`）、`ratio: "adaptive"`、`audio: true`（オン/オフ同額）、`output_format: "mp4"`；上限は画像 ≤ 50、動画 ≤ 10、音声 ≤ 10。
> - **排他仕様と単一画像変換**：首尾フレーム（`first_frame` / `last_frame`）と参照素材（`reference_*`）は混在不可。参照動画・音声や `reference_task_type`（`reference` / `edit` / `extend`）指定時、単一画像は自動で `reference_image` となります。

---

## 1. OpenAI 互換連携 (POST)

### A. テキストから動画
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "月明かりの屋根を走る子猫、遠くでネオンがきらめく映画のようなカメラワーク",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. 首尾フレーム生成（最終フレーム返却対応）
> URL 1件は既定 `first_frame`、2件+は `reference_image`；首尾フレームは `role` を明示してください。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "朝の花畑から山頂の夕焼け雲海へ滑らかにカメラが前進する",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. マルチモーダル参照（画像 + 動画 + 音声）
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "動画1の動きと画像1のキャラクター、画像2の背景を音声1に合わせて生成",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. 動画編集・延長
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "動画1をクレイアニメ風に変換し、動きと元音声を保持",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **動画延長**：`reference_task_type` を `"extend"` にし、`ratio: "adaptive"`・`videos` のみを渡してください。

---

## 2. 結果照会 (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. パラメータ一覧

| パラメータ | 型 | 必須 | 既定値 | 説明 |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **はい** | - | `happywan`（標準）または `happywan-prime`（高速） |
| `prompt` | `string` | いいえ | - | プロンプト（`media` 未指定時は必須） |
| `images` / `image_urls` | `array` | いいえ | - | URL または `{url, role}` 配列（≤ 50；1件は `first_frame`、2件+は `reference_image`） |
| `videos` / `audios` | `array` | いいえ | - | 参照動画 / 音声 URL（各 ≤ 10、既定 `reference_video` / `reference_audio`） |
| `reference_task_type` | `string` | いいえ | `"auto"` | `auto`、`reference`、`edit`（`duration=-1`, `ratio="adaptive"`）、`extend`（`ratio="adaptive"`, `videos` のみ） |
| `resolution` / `size` | `string` | いいえ | `"1080P"` | `480P`、`720P`、`1080P` |
| `ratio` | `string` | いいえ | `"adaptive"` | `adaptive`、`16:9`、`9:16`、`4:3`、`3:4`、`1:1`、`21:9` |
| `duration` | `integer` | いいえ | `-1` | `-1`（自動）または整数 `2`–`45` 秒 |
| `audio` / `generate_audio` | `boolean` | いいえ | `true` | `true` 音声出力 / `false` 無音（オン/オフ同額） |
| `output_format` | `string` | いいえ | `"mp4"` | `mp4` または `mov` |
| `return_last_frame` | `boolean` | いいえ | `false` | `true` 最終フレーム JPEG 直リンクを返却 / `false` 返却しない |
| `watermark` / `seed` | `bool/int` | いいえ | `false/-` | `watermark`：`true` 透かしあり / `false` なし；`seed`：乱数シード整数 |

---

## 4. Bailian ネイティブパススルー（SDK 移行）

DashScope SDK は **Base URL を `https://{{domain}}` に変更しトークンを設定するだけ** でそのまま動作します（照会：`GET /api/v1/tasks/{task_id}`）：

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "画像1のキャラクターと動画1の動きでストリートダンスを生成",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. レスポンス例

**送信**：`{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**完了**：
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

非同期ポーリングでは HTTP 200 でも `"status": "failed"` が返る場合があります。詳細は [ゲートウェイの主なエラーコードとトラブルシューティング]({{error_codes_href}}) をご参照ください。
