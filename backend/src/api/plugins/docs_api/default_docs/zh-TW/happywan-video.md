# HappyWan 影片生成

阿里百煉全能影片模型 `happywan`（標準版）與 `happywan-prime`（優速版），支援 `480P`–`1080P`、最長 `45s` 有聲影片、文生/首尾影格/全模態參考/編輯/延長。官方參考：[HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference)。

- **OpenAI 相容（推薦）**：提交 `POST /v1/video/generations`，輪詢 `GET /v1/video/generations/{task_id}`（或 `/v1/tasks/{task_id}`）
- **百煉原生直通**：提交 `POST /api/v1/services/aigc/video-generation/video-synthesis`（需帶 `X-DashScope-Async: enable`），輪詢 `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **預設規格與上限**：預設 `1080P`、`duration: -1`（智慧時長，或傳 `2`–`45`）、`ratio: "adaptive"`、`audio: true`（開關同價）、`output_format: "mp4"`；單次上限圖 `≤ 50`、視 `≤ 10`、音 `≤ 10`。
> - **模式互斥與單圖對應**：首尾影格（`first_frame` / `last_frame`）不可與參考素材（`reference_*`）混用；傳入視/音或 `reference_task_type`（`reference` / `edit` / `extend`）時，單圖自動對應為 `reference_image`。

---

## 1. OpenAI 相容接取 (POST)

### A. 文生影片
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "一隻小貓在月光下的屋頂奔跑，城市霓虹在遠處閃爍，電影級運鏡",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. 首尾影格圖生影片（支援回傳尾影格）
> 1 張純 URL 預設 `first_frame`，2+ 張預設 `reference_image`；首尾影格需明確傳 `role`。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "鏡頭從清晨花海緩緩推近至山頂日落雲海，光影自然過渡",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. 多模態參考（圖 + 影片 + 音訊）
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "參考影片1動作與圖1人物、圖2背景，搭配音訊1節奏生成自然互動鏡頭",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. 影片編輯與延長
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "將影片1畫面轉為定格黏土風格，保留人物動作與背景原聲",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **影片延長**：將 `reference_task_type` 改為 `"extend"`，保持 `ratio: "adaptive"` 且僅傳 `videos`。

---

## 2. 輪詢結果 (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 參數字典

| 參數 | 類型 | 必填 | 預設值 | 說明 |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **是** | - | `happywan`（標準）或 `happywan-prime`（優速） |
| `prompt` | `string` | 否 | - | 文字描述（無 `media` 時必填） |
| `images` / `image_urls` | `array` | 否 | - | URL 或 `{url, role}` 陣列（≤ 50；1 張預設 `first_frame`，2+ 張預設 `reference_image`） |
| `videos` / `audios` | `array` | 否 | - | 參考影片 / 音訊 URL（各 ≤ 10，預設 `reference_video` / `reference_audio`） |
| `reference_task_type` | `string` | 否 | `"auto"` | `auto`、`reference`、`edit`（須 `duration=-1`, `ratio="adaptive"`）、`extend`（須 `ratio="adaptive"`，僅 `videos`） |
| `resolution` / `size` | `string` | 否 | `"1080P"` | `480P`、`720P`、`1080P` |
| `ratio` | `string` | 否 | `"adaptive"` | `adaptive`、`16:9`、`9:16`、`4:3`、`3:4`、`1:1`、`21:9` |
| `duration` | `integer` | 否 | `-1` | `-1`（智慧時長）或 `2`–`45` 整數秒 |
| `audio` / `generate_audio` | `boolean` | 否 | `true` | `true` 生成音軌 / `false` 靜音（開關同價） |
| `output_format` | `string` | 否 | `"mp4"` | `mp4` 或 `mov` |
| `return_last_frame` | `boolean` | 否 | `false` | `true` 回傳尾影格 JPEG 直鏈 / `false` 不回傳 |
| `watermark` / `seed` | `bool/int` | 否 | `false/-` | `watermark`：`true` 加浮水印 / `false` 不加；`seed`：亂數種子整數 |

---

## 4. 百煉原生直通（SDK 快速遷移）

DashScope SDK **僅需將 Base URL 改為 `https://{{domain}}` 並使用本站權杖**即可原樣呼叫（`GET /api/v1/tasks/{task_id}` 輪詢）：

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "參考圖1角色與影片1動作生成街舞鏡頭",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. 回傳範例

**提交**：`{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**完成**：
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

非同步輪詢 HTTP 200 時也可能出現 `"status": "failed"`，詳見 [閘道器常見錯誤碼與排解]({{error_codes_href}})。
