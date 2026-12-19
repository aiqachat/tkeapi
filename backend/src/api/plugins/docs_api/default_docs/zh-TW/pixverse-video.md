# PixVerse V7 影片生成

PixVerse V7 影片生成模型（`pixverse-v7-jm`）支援文生影片、首幀圖生影片及圖/影/音多模態參考生成，統一透過 OpenAI 相容協議非同步呼叫。

- **OpenAI 相容協議**：提交 `POST /v1/video/generations`，輪詢 `GET /v1/video/generations/{task_id}`（或 `GET /v1/tasks/{task_id}`）

> [!NOTE]
> - **預設規格與支援範圍**：預設 `resolution: "720p"`（支援 `480p`、`720p`、`1080p`、`2k`，**不支援 `4k`**）、`ratio: "16:9"`（支援 `16:9`、`4:3`、`3:2`、`21:9`、`1:1`、`9:16`、`3:4`、`2:3`，**不支援 `adaptive`**）、`duration: 5`（支援 `4`–`60` 秒整數）。
> - **模式與素材限制**：**不支援尾幀（`last_frame`）**；首幀僅限 1 張且不可與參考素材混用；`images` 傳 1 張純 URL 預設識別為 `first_frame`，傳 2+ 張純 URL 或搭配 `videos`/`audios` 時自動識別為 `reference_image`（僅傳 1 張參考圖且無影/音時請顯式傳 `{ "url": "...", "role": "reference_image" }`）。三類參考素材總計 ≤ 40 個（圖 ≤ 30、影片 ≤ 5 且單條 3–30s / 合計 ≤ 30s、音訊 ≤ 5 且單段 3–30s / 合計 < 30s 且不可單獨傳音訊），公網 URL 須可直接免鑑權下載。
> - **計費與時效**：按 `（輸出時長 + 參考影片總時長）× 解析度單價` 計費（首幀、參考圖、參考音訊不計費）；傳入 `videos` 時，終態 `usage` 回傳 `input_video_duration`、`output_video_duration` 與總計費時長 `duration`。生成連結最長保留 72 小時，完成後請及時下載轉存。

---

## 1. 提交影片生成任務 (POST)

### A. 文生影片
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "海邊日落，海浪拍打礁石，鏡頭緩慢橫移，電影級光影",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. 首幀圖生影片
> 僅支援單張首幀圖且不可混入參考圖、影片或音訊（不支援 `last_frame`）。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "人物轉身走向鏡頭，自然光影",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. 多模態參考生影片（圖 + 影片 + 音訊）
> 音訊不可單獨傳入，須搭配 `images` 或 `videos` 使用。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "參考圖中的角色，沿用參考影片的運鏡與參考音訊節奏，在雨夜街頭奔跑",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. 輪詢任務結果 (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 參數字典

| 參數 | 類型 | 必填 | 預設值 | 說明 |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **是** | - | 模型 ID，如 `pixverse-v7-jm` |
| `prompt` | `string` | **是** | - | 提示詞文本，最長 20,000 字元 |
| `images` / `image_urls` | `array` | 否 | - | 首幀（1 張）或參考圖（≤ 30 張，URL 或 Base64）；1 張純 URL 預設 `first_frame`，2+ 張或含影/音預設 `reference_image`；僅 1 張作參考圖需顯式指定 `role: "reference_image"`；不支援 `last_frame` |
| `videos` | `array` | 否 | - | 參考影片公網 HTTP/HTTPS URL 陣列（≤ 5 條，每條 3–30 秒，合計 ≤ 30 秒） |
| `audios` | `array` | 否 | - | 參考音訊公網 HTTP/HTTPS URL 陣列（≤ 5 段，每段 3–30 秒，合計 < 30 秒；須搭配圖或影片，不計費） |
| `resolution` | `string` | 否 | `"720p"` | 解析度：`480p`、`720p`、`1080p`、`2k`（不支援 `4k`） |
| `ratio` | `string` | 否 | `"16:9"` | 寬高比：`16:9`、`4:3`、`3:2`、`21:9`、`1:1`、`9:16`、`3:4`、`2:3`（不支援 `adaptive`） |
| `duration` | `integer` | 否 | `5` | 輸出影片時長，`4`–`60` 秒整數 |
| `callback_url` | `string` | 否 | - | 非同步終態回呼位址（須為公網可存取 HTTPS） |

---

## 4. 回傳範例

**提交**：`{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**完成**（如生成 8s 影片 + 6s 參考影片）：
```json
{
  "id": "vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b",
  "object": "video.generation",
  "status": "completed",
  "created": 1783819200,
  "data": [{ "url": "https://example.com/output/pixverse_v7.mp4" }],
  "usage": {
    "SR": 720,
    "ratio": "9:16",
    "input_video_duration": 6,
    "output_video_duration": 8,
    "duration": 14
  }
}
```

非同步輪詢 HTTP 200 時也可能出現 `"status": "failed"`，詳見 [閘道器常見錯誤碼與排解]({{error_codes_href}})。