# 可靈 AI (Kling) 原生協定說明

可靈官方原生協定路徑。使用本平台 API 金鑰呼叫即可。[圖片生成 API](https://klingai.com/document-api/apiReference/model/OmniImage) | [影片生成 API](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. 影片模型介面 (官方原生)
* **文生影片**: `/text-to-video/{model_id}` (`POST`)
* **圖生影片**: `/image-to-video/{model_id}` (`POST`)
* **Omni 影片參考生影片**: `/omni-video/{model_id}` (`POST`)
* **樣片生正片**: `/draft-to-video/{model_id}` (`POST`)
* **任務狀態查詢**: `/tasks?task_ids={task_id}` (`GET`)

*註：查詢介面支援透過 URL query 參數 `task_ids` 批次或單筆查詢任務狀態。*

### 2. 可靈 4.5 (kling-4.5) 原生範例
支援文生、首幀/首尾幀與樣片生正片（正片 `1080p`，`480p` 即樣片無需額外 `draft` 參數，`4`–`45`s，比例 `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`；不支援參考圖/視/音）。OpenAI 入口用法見 [Kling 影片生成]({{doc:kling-video}})。

* **文生影片** (`POST /text-to-video/kling-4.5`，`resolution` 設為 `480p` 即輸出樣片)：
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "海邊日落，鏡頭緩慢推近，電影質感",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **圖生影片 / 首尾幀** (`POST /image-to-video/kling-4.5`，`prompt` 放於 `contents` 內，不含 `aspect_ratio`)：
```bash
curl -X POST https://{{domain}}/image-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      { "type": "prompt", "text": "人物自然走入花園，光影柔和" },
      { "type": "first_frame", "url": "https://example.com/first.png" },
      { "type": "last_frame", "url": "https://example.com/last.png" }
    ],
    "settings": { "duration": 5, "resolution": "1080p" }
  }'
```

* **樣片生正片** (`POST /draft-to-video/kling-4.5`，`draft_id` 取自 480p 樣片查詢 `data[0].outputs[0].id` 或任務 `id`)：
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **查詢任務結果** (`GET /tasks?task_ids={task_id}`，回傳可靈官方 `code: 0`、`data[0].outputs[]`、`usage.output_duration`)：
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. 影像模型介面
* **標準文/圖生圖**: `/v1/images/generations` (`POST`)
* **多圖生圖**: `/v1/images/multi-image2image` (`POST`)
* **Omni 生圖**: `/v1/images/omni-image` (`POST`)
* **任務狀態查詢**: `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. 可靈官方文件參考
詳細的請求酬載結構（例如 `camera_control` 鏡頭控制、`aspect_ratio` 比例控制、首尾幀圖片等）請對照官方標準。您可以從這裡前往官方文件說明：
* [可靈 4.5 文生影片官方規範](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [可靈 4.5 圖生影片官方規範](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [可靈 4.5 樣片生正片官方規範](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [可靈 OmniVideo 官方規範](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [可靈 OmniImage 官方規範](https://klingai.com/document-api/apiReference/model/OmniImage)