# Vidu 影片生成

Vidu 旗艦級影片模型 `viduq4-preview` 專注於高畫質**圖片生成影片（首影格驅動）與多主體/音訊參考影片生成（reference2video）**。

平台全面支援雙軌串接：
* **OpenAI 相容協定**：提交 `POST /v1/video/generations`，查詢 `GET /v1/video/generations/{task_id}`；
* **Vidu 官方原生協定**：提交 `POST /ent/v2/img2video`、`POST /ent/v2/reference2video`，查詢 `GET /ent/v2/tasks/{id}/creations`。

> [!NOTE]
> **模型能力邊界說明**：
> `viduq4-preview` 專注於高品質圖片生成影片與主體參考影片生成，**不支援純文字生成影片（text2video）與首尾影格生成影片（start-end2video）**。
> * 提交請求時必須在 `images` 中提供至少 1 張參考圖片；
> * 如需使用純文字生成影片或首尾影格控制生成，請選用對應支援特性的 Vidu 模型（如 `viduq2` 等）並呼叫對應端點（如 `POST /ent/v2/text2video` 或 `POST /ent/v2/start-end2video`）。

---

## 1. 提交影片生成任務程式碼範例 (POST)

* **HTTP Method**: `POST`
* **驗證標頭**: `Authorization: Bearer sk-your_token_here`
* **Content-Type**: `application/json`

### A. 經典圖片生成影片 (首影格圖片驅動)
傳入 1 張圖片作為影片首影格，模型根據提示詞驅動畫面產生自然逼真的動態與運鏡。

**OpenAI 相容介面呼叫：**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "畫面中的女孩轉頭微笑，微風吹拂髮絲，樹影搖曳，電影級光影質感，動作寫實自然",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5,
    "generate_audio": true
  }'
```

**Vidu 官方原生端點呼叫：**
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "畫面中的女孩轉頭微笑，微風吹拂髮絲，樹影搖曳，電影級光影質感，動作寫實自然",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "duration": 5,
    "audio": true
  }'
```

### B. 多主體參考生成影片與音訊輸入 (reference2video)
傳入 1 張或多張主體/角色參考圖，並可傳入 `audios`（OpenAI 相容）或 `sounds`（Vidu 原生）參考音訊連結以引導影片動作與音效氛圍。

**OpenAI 相容介面呼叫：**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "參考圖片一中的主角形象，在古風竹林中舞劍，動作精準飄逸，配合背景樂曲節奏",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "audios": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p"
  }'
```

**Vidu 官方原生端點呼叫：**
```bash
curl -X POST https://{{domain}}/ent/v2/reference2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "參考圖片一中的主角形象，在古風竹林中舞劍，動作精準飄逸，配合背景樂曲節奏",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "sounds": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p",
    "off_peak": true
  }'
```

---

## 2. 輪詢取得任務結果 (GET)

* **官方原生查詢端點**: `/ent/v2/tasks/{id}/creations`
* **OpenAI 相容查詢端點**: `/v1/video/generations/{task_id}` 或 `/v1/tasks/{task_id}`

### 呼叫範例
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 完整參數字典說明

| OpenAI 相容參數名稱 | Vidu 官方原生參數名稱 | 類型 | 必填 | 預設值 | 描述與限制 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `string` | **是** | - | 影片生成模型名稱，傳入 `viduq4-preview` 等。 |
| `images` / `image_urls` | `images` | `array` | **是** | - | 參考圖片 URL 陣列。用於提供首影格圖片（`img2video` 傳入 1 張）或主體參考圖片（`reference2video` 傳入 1~多張）。（註：`viduq4-preview` 不支援首尾影格） |
| `prompt` | `prompt` | `string` | 否 | - | 畫面動作與運鏡描述文字。 |
| `audios` | `sounds` | `array` | 否 | - | 參考音訊連結陣列（`reference2video` 獨有能力）。 |
| `resolution` | `resolution` | `string` | 否 | `"540p"` | 影片解析度，可選 `"540p"`、`"720p"`、`"1080p"`。 |
| `ratio` | `aspect_ratio` | `string` | 否 | `"16:9"` | 影片比例。可選 `"16:9"`、`"9:16"`、`"1:1"`。 |
| `duration` | `duration` | `integer` | 否 | `5` | 生成時長（秒），支援 3、5、8 等。 |
| `generate_audio` | `audio` | `boolean` | 否 | `false` | `true` 生成音效配樂 / `false` 靜音。 |
| - | `off_peak` | `boolean` | 否 | `false` | `true` 開啟離峰生成（更低成本） / `false` 正常優先生成。 |
| `seed` | `seed` | `integer` | 否 | - | 亂數種子整數（`0` 或未傳為隨機，相同值可重現）。 |

---

## 4. 回傳結果範例 (200 OK)

* **官方原生提交任務回應 (POST)**：
```json
{
  "task_id": "1250000000-vidu999",
  "type": "img2video",
  "state": "created",
  "model": "viduq4-preview",
  "prompt": "畫面中的女孩轉頭微笑...",
  "duration": 5,
  "created_at": "2026-10-12T11:24:00.000Z"
}
```

* **官方原生查詢回應（生成完成）(GET)**：
```json
{
  "id": "1250000000-vidu999",
  "type": "img2video",
  "state": "success",
  "err_code": "",
  "err_msg": "",
  "creations": [
    {
      "id": "1250000000-vidu999_0",
      "url": "https://example.com/output/vidu_video.mp4",
      "cover_url": "https://example.com/output/vidu_cover.jpg"
    }
  ]
}
```
