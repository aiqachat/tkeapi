# 影片生成介面

OpenAI 相容非同步影片介面 `/v1/video/generations`。多數影片模型為非同步：先**提交任務**，再**輪詢結果**。

### 1. 提交影片任務
* **路徑**: `/v1/video/generations`
* **請求方式**: `POST`

#### 核心參數說明
| 參數名稱 | 型別 | 必填 | 說明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 是 | 影片生成模型名稱，如 `doubao-seedance-2-5`, `kling-v3-omni`, `happywan-prime`, `pixverse-v7-jm`, `wan3.0-video` (阿里百煉) |
| `prompt` | `string` | 是 | 描述影片動作（motion）與畫面的提示詞文字 |
| `negative_prompt` | `string` | 否 | 負向提示詞，用於規避不需要的畫面元素 |
| `images` / `image_urls` | `array` | 否 | 參考底圖物件/連結陣列（`image_urls` 與 `images` 效果完全相同）。支援 HTTP URL 或 Base64。單張通常作為首影格，雙張支援指定首尾影格，三張及以上用於多圖參考（可靈/火山等） |
| `videos` | `array` | 否 | 參考影片連結陣列，用於影片生成影片或影片控制（如可靈 Omni 影片參考/Bytefor 影片參考） |
| `audios` | `array` | 否 | 參考音訊連結陣列，用於提供配樂或參考音訊（如火山引擎（方舟）/Bytefor 等） |
| `files` | `array` | 否 | 參考檔案 URL（萬相等；預設 role `file`） |
| `links` | `array` | 否 | 參考網頁 URL（萬相等；預設 role `link`） |
| `resolution` | `string` | 否 | 解析度檔位：`480p` / `720p` / `1080p` / `2k` / `4k`（自動適配廠商規格） |
| `ratio` | `string` | 否 | 長寬比：`16:9` / `9:16` / `1:1` / `4:3` / `3:4` / `21:9` / `adaptive`（自適應；Seedance 2.5 首影格/編輯/延長須 `adaptive`） |
| `duration` | `integer` | 否 | 時長（整數秒，如 `5`、`10`；Seedance 2.5 支援 `4`–`30` 或 `-1` 智慧時長，2.0 為 `4`–`15` 或 `-1`） |
| `generate_audio` | `boolean` | 否 | `true` 生成音效配音 / `false` 靜音（未傳依模型預設） |
| `watermark` | `boolean` | 否 | `true` 加浮水印 / `false` 不加浮水印（預設 `false`；火山/百煉/可靈/MiniMax 等生效） |
| `web_search` | `boolean` | 否 | `true` 開啟 / `false` 關閉聯網搜尋（預設 `false`；火山等生效） |
| `seed` | `integer` | 否 | 亂數種子整數（如 `12345`，相同值可重現相近畫面；`-1` 或未傳為隨機） |

> 阿里萬相影片（`wan3.0-video`）及 `files`/`links` 詳見 **「萬相 影片生成」**；最新 **[HappyWan]({{doc:happywan-video}})**（`happywan` / `happywan-prime`）詳見 **「HappyWan 影片生成」** 文件；**[PixVerse V7]({{doc:pixverse-video}})**（`pixverse-v7-jm`）詳見 **「PixVerse影片生成」**。

#### 提交任務範例
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedance-2-5-260628",
    "prompt": "推開歐式古典大門，展現眼前的奇幻雲海城堡，空拍視角，4k 級細節",
    "resolution": "1080p",
    "duration": 5
  }'
```

#### 提交回應 (取得 Task ID)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

### 2. 輪詢取得任務結果
* **路徑**: `/v1/video/generations/{task_id}` 或 `/v1/tasks/{task_id}`
* **請求方式**: `GET`

#### 查詢回應範例 (生成成功)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```

### 3. 取消影片任務
* **路徑**: `/v1/video/generations/{task_id}` 或 `/v1/tasks/{task_id}`
* **請求方式**: `DELETE`
* **說明**: 取消尚未完成的任務。本站 ComfyUI：須節點確認已停止且尚未出片才會退還凍結預扣；若已經生成成功，取消失敗並照常扣費。火山引擎（方舟）請使用原生 `DELETE /api/v3/contents/generations/tasks/{task_id}`

```bash
curl -X DELETE https://{{domain}}/v1/video/generations/video_task_abc123xyz789 \
  -H "Authorization: Bearer sk-your_token"
```

### 4. 多模態圖片（images）指定圖片類型說明
在進行「圖片生成影片」或「多圖參考影片」時，閘道器提供了極具彈性的 OpenAI 相容多模態介面。您可以透過 `images`（或 `image_urls`）參數輸入單張或多張圖片，並支援以下兩種方式來指定圖片在影片生成中的角色（如首影格、尾影格、參考圖）：

#### ① 智慧數量推論模式（極簡模式）
如果您只傳入**純圖片 URL 字串清單**，閘道器將根據您傳入的圖片數量，自動智慧推論其類型：
* **僅傳入 1 張圖片**：系統自動將其識別為**影片首影格（First Frame / Start Frame）**。
* **剛好傳入 2 張圖片**：第一張圖自動識別為**影片首影格**，第二張圖自動識別為**影片尾影格（Last Frame / End Frame）**。
* **傳入 3 張及以上圖片**：全部自動識別為**多圖參考圖（Reference Image）**。

*呼叫範例：*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "畫面從第一張圖平滑過渡到第二張圖的古風場景",
  "images": [
    "https://example.com/first_frame.png",
    "https://example.com/last_frame.png"
  ]
}
```

#### ② 明確角色宣告模式（進階模式）
如果您想精確控制圖片的角色，或在只傳入 1 張圖片時將其指定為尾影格或參考圖，可以將陣列元素寫為**帶有 `role`（或 `type`）欄位的物件**：
* **首影格指定**：`"role": "first_frame"` 或 `"role": "first"`
* **中間影格指定**：`"role": "middle_frame"`（多關鍵影格生成模式，如 Kling 4.0）
* **尾影格指定**：`"role": "last_frame"`, `"role": "last"` 或 `"role": "tail"`（首選 `"last_frame"`）
* **參考圖指定**：`"role": "refer_image"` 或 `"role": "reference_image"`

*呼叫範例：*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "一隻奔跑的哈士奇",
  "images": [
    {
      "url": "https://example.com/dog_reference.png",
      "role": "reference_image"
    }
  ]
}
```
依上方角色約定傳入即可。