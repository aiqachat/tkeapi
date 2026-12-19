# 阿里百炼 (DashScope) 原生接口说明

阿里云百炼兼容路径。OpenAI 兼容示例见 **`wan-image`（Qwen图片生成）**、**`wan-video`（WAN视频生成）**、**`happywan-video`（HappyWan视频生成）**；此处仅列原生路径与其它能力。[图片生成 API](https://help.aliyun.com/zh/model-studio/developer-reference/text-to-image-api-reference) | [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference) | [万相视频 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference)

### 1. 图像 / 视频原生路径
| 能力 | 路径 |
| :--- | :--- |
| 图像提交 | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| 视频提交 | `POST /api/v1/services/aigc/video-generation/video-synthesis`（`happywan` / `happywan-prime` / `wan3.0-video`） |
| 任务查询 | `GET /api/v1/tasks/{task_id}` |
| 语音合成 / 音频生成 | `POST /api/v1/services/audio/tts/SpeechSynthesizer`（`qwen-audio-3.1-tts-flash` / `plus` / `next`） |

> 语音合成与音频生成完整 `curl` 示例、参数表及音色库见 **[千问语音与音频]({{doc:qwen-audio}})**。

异步任务需请求头 `X-DashScope-Async: enable`。请求体含 `input`/`parameters` 时网关原样透传。

### 2. 文本向量化 (Embeddings) 与 Rerank
* **向量化**: `/compatible-mode/v1/embeddings` (`POST`)，如 `text-embedding-v4`
* **重排**:
  * 兼容路径: `/compatible-api/v1/reranks`（如 qwen3-rerank）
  * 原生路径: `/api/v1/services/rerank/text-rerank/text-rerank`（如 gte-rerank-v2）
