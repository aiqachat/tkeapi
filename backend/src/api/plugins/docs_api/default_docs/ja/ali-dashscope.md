# Alibaba Bailian (DashScope) ネイティブ API ガイド

Alibaba Cloud Bailian 互換パス。OpenAI 互換の例は **`wan-image`（Qwen 画像生成）**、**`wan-video`（WAN 動画生成）**、**`happywan-video`（HappyWan 動画生成）** を参照してください。ここではネイティブパスとその他の機能のみを記載します。[画像生成 API](https://help.aliyun.com/zh/model-studio/developer-reference/text-to-image-api-reference) | [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference) | [Wan 3.0 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference)

### 1. 画像 / 動画ネイティブパス
| 機能 | パス |
| :--- | :--- |
| 画像送信 | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| 動画送信 | `POST /api/v1/services/aigc/video-generation/video-synthesis`（`happywan` / `happywan-prime` / `wan3.0-video`） |
| タスク照会 | `GET /api/v1/tasks/{task_id}` |
| 音声合成 / 音声生成 | `POST /api/v1/services/audio/tts/SpeechSynthesizer`（`qwen-audio-3.1-tts-flash` / `plus` / `next`） |

> 音声合成・オーディオ生成の詳細な `curl` 例・パラメータ表・音色カタログは **[Qwen 音声合成・オーディオ]({{doc:qwen-audio}})** を参照。

非同期タスクにはリクエストヘッダー `X-DashScope-Async: enable` が必要です。リクエストボディに `input`/`parameters` が含まれる場合、ゲートウェイはそのまま透過転送します。

### 2. テキスト埋め込み (Embeddings) と Rerank
* **埋め込み (Embeddings)**: `/compatible-mode/v1/embeddings` (`POST`)、例：`text-embedding-v4`
* **リランク (Rerank)**:
  * 互換パス: `/compatible-api/v1/reranks`（例：qwen3-rerank）
  * ネイティブパス: `/api/v1/services/rerank/text-rerank/text-rerank`（例：gte-rerank-v2）
