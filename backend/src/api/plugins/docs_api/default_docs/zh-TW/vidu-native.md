# Vidu 官方原生協定說明

若用戶端已使用 Vidu 官方 SDK 或原生請求酬載，可直接將 Base URL 指向本平台，並使用 Vidu 官方原生路徑與欄位無縫呼叫。[Vidu 開發者文件中心](https://platform.vidu.cn/docs)

### 1. 影片模型介面 (官方原生)
* **文字生成影片 (Text-to-Video)**: `POST /ent/v2/text2video`（須選用支援文字生成影片的模型，如 `viduq2`）
* **圖片生成影片 (Image-to-Video)**: `POST /ent/v2/img2video`（支援 `viduq4-preview`、`viduq2` 等）
* **首尾影格生成影片 (Start-End-to-Video)**: `POST /ent/v2/start-end2video`（須選用支援首尾影格的模型，如 `viduq2`）
* **參考生成影片 (Reference-to-Video)**: `POST /ent/v2/reference2video`（支援 `viduq4-preview` 等多主體/音訊參考模型）
* **任務狀態查詢與結果輪詢**: `GET /ent/v2/tasks/{id}/creations`

### 2. 驗證與通用說明
* **驗證方式**: 統一在請求標頭中攜帶 Bearer 權杖：
  ```http
  Authorization: Bearer sk-your_token_here
  ```
* **建立任務回應**: 包含任務編號 `task_id`、任務類型 `type`、狀態 `state: "created"`、模型名稱 `model` 及提交參數；
* **查詢輪詢回應**: 包含任務 ID `id`、任務類型 `type`、任務狀態 `state`（`"success"` / `"failed"` / `"processing"` / `"queueing"`）、錯誤碼 `err_code` 及生成清單 `creations`（含各生成影片的 `id`、`url`、`cover_url`）。

### 3. 原生呼叫範例 (Curl)

#### A. 提交圖片生成影片任務 (以 viduq4-preview 為例)
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "畫面中的女孩轉頭微笑，微風吹拂髮絲，動作逼真寫實",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### B. 提交文字生成影片任務 (須使用支援文字生成影片的模型)
```bash
curl -X POST https://{{domain}}/ent/v2/text2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq2",
    "prompt": "在微風吹拂的青青草原上，一隻可愛的小柴犬快樂地奔跑，陽光燦爛，超清畫質",
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### C. 輪詢任務狀態
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

### 4. 相容性說明
* 若您使用通用標準應用程式或 OpenAI SDK，可繼續走 `/v1/video/generations`；
* 若您已串接 Vidu 官方 SDK 或官方格式腳本，直接走 `/ent/v2/*`；
* 兩種協定入口共用同一套 API 金鑰與計費體系。
