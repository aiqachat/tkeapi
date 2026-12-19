# MAGI-2 官方原生與 Ark 相容協定說明

若用戶端已整合 Sand.ai 官方介面或火山方舟（Ark）SDK，直接將 Base URL 指向本平台並替換 API 金鑰即可呼叫。[Sand.ai 官方文件](https://platform.sand.ai/docs/get-started)

### 1. 官方路由端點
* **原生提交 / 輪詢**：`POST /v2/generations` · `GET /v2/generations/{id}`
* **Ark 相容提交 / 輪詢**：`POST /compatible/ark/api/v3/contents/generations/tasks` · `GET /compatible/ark/api/v3/contents/generations/tasks/{id}`
* **驗證標頭**：`Authorization: Bearer sk-your_token_here`

### 2. 狀態值與關鍵約束
* **原生狀態（`/v2/generations/{id}`）**：`queued`、`processing`、`succeeded`（成片位於 `output.videoUrl`）、`failed`、`canceled`。
* **Ark 狀態（`/compatible/ark/.../{id}`）**：`queued`、`running`、`succeeded`（成片位於 `content.video_url`）、`failed`、`cancelled`、`expired`。
* **規格約束**：固定 `1080p`（依等效總像素 ≈ `1920×1080` 換算寬高），時長 `4`–`30` 秒整數或 `-1` 自適應，比例支援 `adaptive`，預設開啟音訊，支援 `safetyIdentifier` / `safety_identifier` 查單原樣回傳，參考素材須為公開 `https://` 直連網址；禁傳 `watermark` 及非相容擴充欄位；查詢成功均回傳免驗證直連網址。

### 3. 呼叫範例

#### A. Sand.ai 原生多模態參考 (`POST /v2/generations`)
```bash
curl -X POST https://{{domain}}/v2/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "parts": [
      { "type": "text", "text": "穿紅衣的舞者在古巷石板路上起舞，配合背景古琴聲" },
      { "type": "reference_image", "image": { "url": "https://example.com/dancer.png" } },
      { "type": "reference_audio", "audio": { "url": "https://example.com/guqin.mp3" } }
    ],
    "duration": 6,
    "aspectRatio": "16:9",
    "generateAudio": true
  }'
```

#### B. Ark 相容首尾幀 (`POST /compatible/ark/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/compatible/ark/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "content": [
      { "type": "text", "text": "薄霧散去，鏡頭平滑過渡至陽光下的湖面" },
      { "type": "image_url", "image_url": { "url": "https://example.com/start.png" }, "role": "first_frame" },
      { "type": "image_url", "image_url": { "url": "https://example.com/end.png" }, "role": "last_frame" }
    ],
    "duration": 5,
    "ratio": "16:9"
  }'
```

> [!TIP]
> 使用 Ark 官方 SDK 時，將 `base_url` 設為 `https://{{domain}}/compatible/ark/api/v3` 即可；輪詢直接 `GET /v2/generations/{id}` 或 `/compatible/ark/api/v3/contents/generations/tasks/{id}`。完整參數字典見 **[MAGI-2 影片生成]({{doc:magi-video}})**。
