# Panduan API Asal Alibaba Bailian (DashScope)

Laluan serasi Alibaba Bailian. Untuk contoh serasi **OpenAI**, lihat **`wan-image` (Penjanaan Imej Qwen)**, **`wan-video` (Penjanaan Video Wan)** dan **`happywan-video` (Video HappyWan)**; halaman ini hanya menyenaraikan laluan asal dan keupayaan lain. [API Penjanaan Imej](https://help.aliyun.com/zh/model-studio/developer-reference/text-to-image-api-reference) | [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference) | [Wan 3.0 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference)

### 1. Laluan Asal Imej / Video
| Keupayaan | Laluan |
| :--- | :--- |
| Serahan Imej | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Serahan Video | `POST /api/v1/services/aigc/video-generation/video-synthesis` (`happywan` / `happywan-prime` / `wan3.0-video`) |
| Pertanyaan Tugas | `GET /api/v1/tasks/{task_id}` |
| TTS / Jana Audio | `POST /api/v1/services/audio/tts/SpeechSynthesizer` (`qwen-audio-3.1-tts-flash` / `plus` / `next`) |

> Contoh `curl` penuh, jadual parameter dan katalog suara Qwen di **[Audio & TTS Qwen]({{doc:qwen-audio}})**.

Tugas tak segerak memerlukan pengepala `X-DashScope-Async: enable`. Badan permintaan yang mengandungi `input`/`parameters` akan dimajukan seadanya oleh gerbang.

### 2. Pembenaman Teks (Embeddings) & Rerank
* **Embeddings**: `/compatible-mode/v1/embeddings` (`POST`), cth. `text-embedding-v4`
* **Rerank**:
  * Laluan serasi: `/compatible-api/v1/reranks` (cth. qwen3-rerank)
  * Laluan asal: `/api/v1/services/rerank/text-rerank/text-rerank` (cth. gte-rerank-v2)
