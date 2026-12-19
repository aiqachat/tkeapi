# 影像生成與編輯介面

OpenAI 相容生圖介面。依下方參數與範例呼叫即可。

### 1. 影像生成 (Image Generations)
* **路徑**: `/v1/images/generations`
* **請求方式**: `POST`

#### 主要請求參數說明
| 參數名稱 | 型別 | 必填 | 說明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 是 | 影像生成模型名稱，如 `gpt-image-2.5-flare` (OpenAI), `doubao-seedream-5-0-flash-260915` (火山引擎), `qwen-image-3.0-pro` (阿里千問) |
| `prompt` | `string` | 是 | 描述畫面的文字提示詞 |
| `n` | `integer` | 否 | 生成張數（預設 `1`。註：火山 Seedream 5.0 Flash / Pro 僅支援單圖 `n=1`，組圖需使用 `seedream-5.0-lite` 或 4.5） |
| `size` | `string` | 否 | 像素尺寸（如 `1024x1024`、`1536x1024`、`1024x1536`、`auto`），與 `resolution` 二選一 |
| `resolution` | `string` | 否 | 解析度檔位：`1k` / `2k` / `4k`（視模型支援），與 `size` 二選一 |
| `response_format` | `string` | 否 | `url`（預設，圖片連結）或 `b64_json`（Base64 編碼資料） |
| `output_format` | `string` | 否 | 圖片格式：`png` / `jpeg` / `webp` |
| `watermark` | `boolean` | 否 | `true` 加浮水印 / `false` 不加浮水印（未傳依模型預設） |
| `web_search` | `boolean` | 否 | `true` 開啟 / `false` 關閉聯網搜尋（預設 `false`；火山/Gemini 等生效） |
| `ratio` | `string` | 否 | 長寬比：`1:1` / `16:9` / `9:16` / `4:3` / `3:4` / `3:2` / `2:3` / `21:9`（Gemini/可靈等生效） |
| `image` | `string / array` | 否 | 圖生圖參考圖 URL 或 URL 陣列 (OpenAI 協定擴充，可傳入網路圖片連結，支援單張或多張) |
| `image_urls` | `array` | 否 | 圖生圖參考圖 URL 陣列。用於指定多個參考圖時使用，必須為陣列格式 |

> 阿里千問影像（`qwen-image-3.0-pro`）詳見 **[Qwen圖片生成]({{doc:wan-image}})**。

#### Curl 生圖呼叫範例 (文生圖)
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "一隻在太空中漂浮的太空人貓咪，寫實賽博龐克風格",
    "size": "1024x1024",
    "n": 1
  }'
```

#### 回傳範例 (直接回傳圖片 URL)
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_abc123.png"
    }
  ]
}
```

### 2. 影像編輯與局部重繪 (Image Edits)
* **路徑**: `/v1/images/edits`
* **請求方式**: `POST`

支援傳入底圖（Image）與遮罩圖層（Mask），配合提示詞進行局部擦除與重繪。相容以下兩種傳參方式：

#### A. 極簡 JSON 傳參方式 (直接傳網路圖片 URL)
這是閘道為簡化開發額外擴充的特性。您不需要處理繁瑣的 multipart 檔案串流上傳，可以直接在 JSON Payload 中傳入圖片的網路 URL。
*呼叫範例：*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/base_image.png",
    "mask": "https://example.com/assets/mask_image.png",
    "prompt": "在遮罩塗抹的區域加上一頂紅色針織帽，並保持與背景環境光影一致",
    "size": "1024x1024",
    "n": 1
  }'
```

#### B. OpenAI 標準 Form-Data 傳參方式 (上傳本機二進位檔案)
完全相容 OpenAI 官方原生規範，適用於用戶端直接上傳本機圖片的情境。
*呼叫範例：*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/base_image.png" \
  -F "mask=@/path/to/mask_image.png" \
  -F "prompt=在遮罩塗抹的區域加上一頂紅色針織帽，並保持與背景環境光影一致" \
  -F "size=1024x1024" \
  -F "n=1"
```

### 3. 圖生圖 (Image-to-Image) 與多圖參考生圖
可透過 `image` 或 `image_urls` 傳入參考圖進行圖生圖 / 多圖參考（`role` 與 `type` 等價）：

* **單圖圖生圖**（僅傳入 1 張圖片）：
  作為單圖參考進行圖生圖。
  *呼叫範例：*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "將這隻貓的毛髮顏色變成金黃色，寫實風格",
    "image": "https://example.com/assets/cat.png"
  }
  ```

* **多圖/主體參考生圖**（傳入多張圖片）：
  作為多圖參考 / 主體參考。
  *呼叫範例：*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "將圖一中的角色融入到圖二的賽博龐克街景中",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/background.png"
    ]
  }
  ```

* **顯式圖片角色聲明 (可選)**：
  如果您想精準指明圖片用途，可將元素傳入為帶 `role` 或等價 `type` 欄位的物件：
  *呼叫範例：*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "參考圖一人物重繪畫面",
    "image_urls": [
      {
        "url": "https://example.com/character.png",
        "type": "reference_image"
      }
    ]
  }
  ```
