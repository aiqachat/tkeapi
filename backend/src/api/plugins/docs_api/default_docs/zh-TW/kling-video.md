# Kling 影片生成

OpenAI 相容：`POST /v1/video/generations`。原生四軌（3.0 / 4.0 / 4.5 / Omni）：`POST /text-to-video/${model_id}`、`POST /image-to-video/${model_id}`、`POST /omni-video/${model_id}`、`POST /draft-to-video/${model_id}`（詳見 [可靈原生協議文件]({{doc:kling-ai}})）。

* **提交**：`POST /v1/video/generations` 或原生路由 `POST /text-to-video/${model_id}`、`POST /image-to-video/${model_id}`、`POST /omni-video/${model_id}`、`POST /draft-to-video/${model_id}`
* **查詢**：相容路由 `GET /v1/video/generations/{task_id}` 或 `/v1/tasks/{task_id}`；原生路由 `GET /tasks?task_ids=${task_id}`

---

## 1. 提交影片生成任務程式碼範例 (POST)

* **HTTP Method**: `POST`
* **請求路徑**: `https://{{domain}}/v1/video/generations`
* **驗證標頭**: `Authorization: Bearer sk-your_token`

### A. 經典文生影片
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "繁華都市霓虹燈下的雨夜，一名撐著雨傘的行人在積水的路面上緩慢行走，寫實電影風格，光影斑駁",
    "negative_prompt": "畫面模糊，低畫質，肢體崩壞，浮水印",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. 經典圖生影片 (首尾幀控制)
傳入 2 張圖片 URL：第一張為首幀、第二張為尾幀，生成兩者之間的平滑過渡。
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "畫面由第一張圖片的人物微笑平滑過渡到第二張圖片的驚訝表情，動作寫實自然",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### C. 多圖融合參考 (Kling-v3-omni 獨有)
`kling-v3-omni` 支援多圖參考。可用物件形式為每張圖指定 `role`（如 `first_frame`、`reference_image`）。
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "參考圖片一中的女主角與圖片二的復古咖啡廳場景，繪製一段平穩搖臂運鏡的畫面",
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

### D. 影像參考 + 影片參考多模態混合生成 (Kling-v3-omni 獨有)
可同時傳入圖片與影片作為參考。使用 `role`（或等價的 `type`）可更精確指定圖片用途。
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "圖一中的人物作為主角，完美復刻影片二中的太極招式動作，動作流暢，畫風高畫質寫實",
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

### E. 可靈 4.5 (kling-4.5)
支援文生、首幀/首尾幀、`480p` 樣片與轉 `1080p` 正片（`4`–`45`s；不支援參考圖/影片/音訊）：

* **文生 / 首尾幀正片**（`1080p`；文生省略 `images`，1 圖=首幀，2 圖=首尾幀）：
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "海邊日落，鏡頭緩慢推近，電影質感",
    "images": ["https://example.com/first.png", "https://example.com/last.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

* **樣片快審與轉 `1080p` 正片**（`resolution: "480p"` 閘道自動附加 `draft: true`，顯式傳 `draft: true` 仍相容；轉正片傳 `draft_id` 或 `draft_task_id`，支援任務 `id` 或 `/tasks` 的 `outputs[0].id`）：
```bash
# 1) 生成 480p 樣片（只需 resolution: "480p"）
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "海邊日落，鏡頭緩慢推近",
    "resolution": "480p",
    "ratio": "16:9",
    "duration": 5
  }'

# 2) 基於樣片 draft_id 轉 1080p 正片（同時相容 draft_task_id）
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

## 2. 輪詢取得任務結果 (GET)

* **請求路徑**: `/v1/video/generations/{task_id}` 或 `/v1/tasks/{task_id}`
* **呼叫範例**：
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 完整參數字典說明

| OpenAI 相容參數名稱 | 型別 | 必填 | 預設值 | 描述與限制 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **是** | - | 影片生成模型名稱，如 `kling-v3-omni`、`kling-4.5`。 |
| `prompt` | `string` | **是** | - | 畫面動作描述，字數上限 2000 字元。 |
| `negative_prompt` | `string` | 否 | - | 負向提示詞，用於規避不需要的畫面元素或品質缺陷。 |
| `images` / `image_urls` | `array` | 否 | - | 圖片連結或物件 `{url, role/type}` 陣列（1 張=首幀，2 張=首尾幀）。v3 支援 `first_frame` / `middle_frame` / `last_frame` / `refer_image`；`kling-4.5` 僅首幀/首尾幀，不支援參考圖。 |
| `videos` | `array` | 否 | - | **（v3-omni 獨有）** 影片參考連結/物件陣列。 |
| `resolution` | `string` | 否 | `"720p"` | 解析度。v3 可選 `"720p"`、`"1080p"`、`"4k"`；`kling-4.5` 正片 `"1080p"`，`"480p"` 自動生成樣片。 |
| `ratio` | `string` | 否 | `"16:9"` | 影片比例。可選 `"16:9"`、`"9:16"`、`"1:1"`（`kling-4.5` 另支援 `"21:9"`、`"4:3"`、`"3:4"`）。 |
| `duration` | `integer` | 否 | `5` | 生成時長（整數秒，v3 支援 `3`–`15`，`kling-4.5` 支援 `4`–`45`）。 |
| `draft` | `boolean` | 否 | `false` | **（kling-4.5 可選）** 設為 `480p` 時閘道自動開啟，`true` 仍相容；轉正片勿傳。 |
| `draft_id` / `draft_task_id` | `string` | 否 | - | **（kling-4.5）** 轉 `1080p` 正片時的樣片 ID（`draft_id` 為官方欄位、相容 `draft_task_id`，支援填任務 `id` 或 `/tasks` 的 `outputs[0].id`；禁傳 `duration`、`ratio`、`draft`、`generate_audio`）。 |
| `generate_audio` | `boolean` | 否 | `false` | `true` 生成配套音效 / `false` 靜音。 |
| `camera_control` | `object` | 否 | - | 鏡頭控制。可含 `pan`、`tilt`、`zoom`、`roll` 等。 |

---

## 4. 回傳結果範例 (200 OK)

* **提交任務回應**：
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **查詢結果回應（已完成）**：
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
