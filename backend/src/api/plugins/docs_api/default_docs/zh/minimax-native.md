# MiniMax 视频原生接口说明

若客户端已使用 MiniMax 官方视频请求体，可直接把 Base URL 改为本平台，并继续使用 MiniMax 的原生路径与字段。[视频生成 API](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

### 1. 提交视频任务
* **路径**: `/v2/video_generation`
* **请求方式**: `POST`

支持官方 `content` 多模态数组，以及 `resolution`、`ratio`、`duration`、`callback_url`、`aigc_watermark` 等原生字段。

### 2. 查询任务状态
* **路径**: `/v2/query/video_generation/{task_id}`
* **请求方式**: `GET`

### 3. 兼容说明
* 若您使用 OpenAI SDK，继续走 `/v1/video/generations`
* 若您已接入 MiniMax 官方 SDK / 请求体，直接走 `/v2/video_generation`
* 两种入口共用同一套 API 密钥、计费与调用日志