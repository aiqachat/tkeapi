# MiniMax 影片生成

OpenAI 相容：`POST /v1/video/generations`。原生路徑：`/v2/video_generation`。[影片生成 API](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

MiniMax H3 支援文字生成影片、首尾影格圖片生成影片，以及圖片/影片/音訊多模態參考生成影片。現已支援兩種呼叫方式：

- OpenAI 相容：`POST /v1/video/generations` 提交，`GET /v1/video/generations/{task_id}` 輪詢
- MiniMax 官方原生：`POST /v2/video_generation` 提交，`GET /v2/query/video_generation/{task_id}` 輪詢

> **場景互斥**：首尾影格圖片生成（`first_frame`/`last_frame`）與參考生成（`reference_image`/`reference_video`/`reference_audio`）不可混用。

---

## 1. OpenAI 相容串接 (POST)

* **HTTP Method**: `POST`
* **請求路徑**: `https://{{domain}}/v1/video/generations`
* **驗證標頭**: `Authorization: Bearer sk-your_token`

### A. 文字生成影片

文字生成影片場景 `ratio` 為必填且不可為 `adaptive`。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "史詩太空歌劇預告：女艦長獨自站在觀測窗前，艦隊躍遷離去，艦橋震動，她被留在原地",
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. 圖片生成影片（首影格 / 首尾影格）

1 張圖片預設為首影格；2 張圖片預設為首影格 + 尾影格。亦可明確指定 `role`。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "鏡頭推向背景人物，拉麵碗熱氣更濃，動作自然連貫",
    "images": [
      "https://example.com/first_frame.png",
      "https://example.com/last_frame.png"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

明確指定角色範例：

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "人物緩緩轉身微笑，鏡頭輕微推進",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "resolution": "768P",
    "duration": 6
  }'
```

### C. 多圖參考生成影片

使用 `role: "reference_image"`（可用 `type` 等價欄位）。參考生成場景不可再傳入首尾影格。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "參考圖一角色外形與圖二咖啡館場景，平穩搖臂運鏡，角色端咖啡入座",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/cafe.png", "role": "reference_image" }
    ],
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. 圖片 + 影片 + 音訊多模態參考生成

至少需一張參考圖片或一段參考影片；不可僅傳入音訊。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "角色說：隨風而行，活在當下。音色跟隨參考音訊，動作跟隨參考影片",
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

## 2. OpenAI 相容輪詢結果 (GET)

* **請求路徑**: `/v1/video/generations/{task_id}` 或 `/v1/tasks/{task_id}`

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. MiniMax 官方原生路由範例

原生路由適合已依照 MiniMax 官方 SDK / 請求主體串接的用戶端，直接替換 Base URL 與驗證資訊即可，無需再改寫為 OpenAI 相容格式。

### A. 原生提交任務

* **請求路徑**: `/v2/video_generation`

```bash
curl -X POST https://{{domain}}/v2/video_generation \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "content": [
      { "type": "text", "text": "城市霓虹雨夜，鏡頭緩慢推進，人物轉身看向鏡頭" },
      { "type": "image_url", "image_url": { "url": "https://example.com/first_frame.png" }, "role": "first_frame" }
    ],
    "resolution": "2K",
    "duration": 5,
    "aigc_watermark": true
  }'
```

### B. 原生查詢任務

* **請求路徑**: `/v2/query/video_generation/{task_id}`

```bash
curl -X GET https://{{domain}}/v2/query/video_generation/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 4. 完整參數字典說明

| 參數名稱 | 類型 | 必填 | 預設值 | 描述與限制 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **是** | - | 影片模型，V2 介面目前為 `MiniMax-H3`（以平台實際可用模型名稱為準）。 |
| `prompt` | `string` | OpenAI 相容必填 | - | 文字描述。走 OpenAI 相容介面時使用。 |
| `images` / `image_urls` | `array` | 否 | - | 圖片 URL 或 `{url, role}`。預設：1 張→`first_frame`，2 張→首尾影格，3+→`reference_image`。角色可用 `first_frame`/`last_frame`/`reference_image`（`type` 等價）。參考圖最多 9 張。 |
| `videos` | `array` | 否 | - | 參考影片 URL 或物件；預設 `role=reference_video`，最多 3 段，單段約 2–15s，總時長 ≤15s。 |
| `audios` | `array` | 否 | - | 參考音訊；預設 `role=reference_audio`，最多 3 段；不可單獨作為唯一參考。 |
| `content` | `array` | 原生路由推薦 | - | 多模態陣列；與扁平欄位同時存在時以 `content` 為準。適合 MiniMax 官方原生路由。 |
| `resolution` | `string` | **是*** | - | `768P` 或 `2K`。 |
| `duration` | `integer` | **是*** | - | 生成秒數，可選 `4`–`15`。 |
| `ratio` | `string` | 條件 | - | 文字生成影片必填且非 `adaptive`：`21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`。圖片生成影片由輸入圖片決定（`adaptive`）。參考生成影片可選，預設 `adaptive`。 |
| `watermark` / `aigc_watermark` | `boolean` | 否 | `false` | `true` 加浮水印 / `false` 不加浮水印（兩者等價）。 |
| `callback_url` | `string` | 否 | - | 任務狀態回呼網址。 |

\* `resolution` / `duration` 請明確傳入。

---

## 5. 回傳結果範例

* **提交任務回應**：
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **查詢結果回應（已完成）**：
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
