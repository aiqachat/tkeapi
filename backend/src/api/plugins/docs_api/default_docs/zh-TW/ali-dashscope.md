# 阿里百煉 (DashScope) 原生介面說明

阿里雲百煉相容路徑。OpenAI 相容範例請見 **`wan-image`（Qwen 圖片生成）**、**`wan-video`（WAN 影片生成）**、**`happywan-video`（HappyWan 影片生成）**；此處僅列出原生路徑與其他能力。[圖片生成 API](https://help.aliyun.com/zh/model-studio/developer-reference/text-to-image-api-reference) | [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference) | [萬相影片 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference)

### 1. 影像 / 影片原生路徑
| 能力 | 路徑 |
| :--- | :--- |
| 影像提交 | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| 影片提交 | `POST /api/v1/services/aigc/video-generation/video-synthesis`（`happywan` / `happywan-prime` / `wan3.0-video`） |
| 任務查詢 | `GET /api/v1/tasks/{task_id}` |
| 語音合成 / 音訊生成 | `POST /api/v1/services/audio/tts/SpeechSynthesizer`（`qwen-audio-3.1-tts-flash` / `plus` / `next`） |

> 語音合成與音訊生成完整 `curl` 範例、參數表與音色庫見 **[千問語音與音訊]({{doc:qwen-audio}})**。

非同步任務需請求標頭 `X-DashScope-Async: enable`。請求主體含 `input`/`parameters` 時閘道原樣透傳。

### 2. 文字向量化 (Embeddings) 與 Rerank
* **向量化**: `/compatible-mode/v1/embeddings` (`POST`)，如 `text-embedding-v4`
* **重排序**:
  * 相容路徑: `/compatible-api/v1/reranks`（如 qwen3-rerank）
  * 原生路徑: `/api/v1/services/rerank/text-rerank/text-rerank`（如 gte-rerank-v2）
