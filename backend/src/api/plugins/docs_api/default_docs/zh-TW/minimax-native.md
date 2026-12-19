# MiniMax 影片原生介面說明

若用戶端已使用 MiniMax 官方影片請求主體，可直接將 Base URL 改為本平台，並繼續使用 MiniMax 的原生路徑與欄位。[影片生成 API](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

### 1. 提交影片任務
* **路徑**: `/v2/video_generation`
* **請求方式**: `POST`

支援官方 `content` 多模態陣列，以及 `resolution`、`ratio`、`duration`、`callback_url`、`aigc_watermark` 等原生欄位。

### 2. 查詢任務狀態
* **路徑**: `/v2/query/video_generation/{task_id}`
* **請求方式**: `GET`

### 3. 相容性說明
* 若您使用 OpenAI SDK，請繼續走 `/v1/video/generations`
* 若您已串接 MiniMax 官方 SDK / 請求主體，直接走 `/v2/video_generation`
* 兩種入口共用同一套 API 金鑰、計費與呼叫日誌