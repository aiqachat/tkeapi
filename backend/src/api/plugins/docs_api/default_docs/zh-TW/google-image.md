# Gemini 影像生成

OpenAI 相容：`POST /v1/images/generations`。官方原生路徑：`POST /v1/models/{model}:generateContent` (相容 `/v1beta/models/{model}:generateContent`)。[圖片生成 API](https://ai.google.dev/gemini-api/docs/image-generation?hl=zh-cn)

---

## 1. 提交生圖任務程式碼範例 (POST)

* **HTTP Method**: `POST`
* **請求路徑**: `https://{{domain}}/v1/images/generations`
* **驗證標頭**: `Authorization: Bearer sk-your_token`

### A. 經典文生圖（含比例與解析度控制）

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "陽光照耀下的日式庭園，櫻花飄落，清澈的池塘，極細緻光影效果，新海誠動畫風格",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. 圖生圖 (Image-to-Image) / 參考圖生圖

Gemini 影像引擎支援傳入網路直連圖片 URL 或 `data:image/png;base64,...` 資料，以執行圖生圖或多圖參考生成。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "將這隻貓在畫面中畫得更加科幻，加入發光的機械眼，賽博龐克寫實風",
    "image": "https://example.com/assets/my_cat.png",
    "ratio": "1:1",
    "resolution": "1k",
    "response_format": "url"
  }'
```

### C. 多圖參考生圖

傳入多張參考圖時，可用 `image_urls` 陣列（或 `image` 陣列）。適用於角色 + 場景、風格 + 主體等多素材融合。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "參考圖一角色外型與圖二咖啡廳場景，統一插畫風格，暖色自然光",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/cafe_scene.png"
    ],
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

也支援 Base64 混傳（與 URL 可組合成陣列）：

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "將圖一人物放入圖二背景，保持光影一致",
    "image": [
      "https://example.com/person.png",
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg..."
    ],
    "ratio": "1:1",
    "resolution": "1k"
  }'
```

### D. 搜尋增強生圖 (Search Grounding)

可開啟聯網搜尋，輔助檢索最新視覺資訊作畫。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "繪製一幅 2026 年最新款智慧型手機的概念設計圖，展現透明螢幕",
    "google_search": true,
    "google_image_search": true,
    "ratio": "16:9",
    "resolution": "1k"
  }'
```

### E. 官方原生 Gemini 格式生圖呼叫 (POST /v1/models/{model}:generateContent)

若您的用戶端程式（如 Google GenAI SDK、ComfyUI、工作流程外掛等）採用 Google 官方原生請求結構，直接以本平台 API 金鑰請求官方端點即可：

```bash
curl -X POST https://{{domain}}/v1/models/gemini-3-pro-image:generateContent \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [
          { "text": "陽光照耀下的日式庭園，櫻花飄落，極細緻光影效果，新海誠動畫風格" }
        ]
      }
    ],
    "generationConfig": {
      "imageConfig": {
        "aspectRatio": "16:9",
        "imageSize": "1K"
      },
      "responseModalities": [
        "IMAGE"
      ]
    }
  }'
```

---

## 2. 完整參數字典說明

| 參數 | 型別 | 必填 | 預設值 | 描述與限制 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **是** | - | 如 `gemini-3.1-flash-image-preview`。 |
| `prompt` | `string` | **是** | - | 畫面提示詞。 |
| `image` | `string / array` | 否 | - | 參考圖 URL 或 Base64（單張或陣列）。 |
| `image_urls` | `array` | 否 | - | 多圖參考 URL 陣列；與 `image` 二選一，多圖時推薦此欄位。 |
| `ratio` | `string` | 否 | `"1:1"` | 長寬比：`"1:1"` / `"3:4"` / `"4:3"` / `"9:16"` / `"16:9"`。優先於 `size`。 |
| `resolution` | `string` | 否 | `"1k"` | 解析度檔位：`"1k"` / `"2k"` / `"4k"`。優先於 `size`。 |
| `size` | `string` | 否 | - | 相容寫法：帶冒號（如 `"16:9"`）表示比例；不帶冒號（如 `"1k"`）表示解析度。**請勿傳 `"1024x1024"` 像素值**。 |
| `response_format` | `string` | 否 | `"url"` | `"url"` 或 `"b64_json"`。 |
| `n` | `integer` | 否 | `1` | 生成張數。 |
| `google_search` | `boolean` | 否 | `false` | `true` 開啟 / `false` 關閉 Google 聯網搜尋。 |
| `google_image_search` | `boolean` | 否 | `false` | `true` 開啟 / `false` 關閉圖片搜尋輔助。 |

---

## 3. 回傳結果範例 (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_gemini_garden.png"
    }
  ]
}
```
