# Alibaba Bailian (DashScope) Native API-Anleitung

Alibaba Bailian-kompatible Pfade. OpenAI-kompatible Beispiele finden Sie unter **`wan-image` (Qwen-Bilderzeugung)**, **`wan-video` (Wan-Videoerzeugung)** und **`happywan-video` (HappyWan-Video)**; diese Seite führt ausschließlich native Pfade und weitere Funktionen auf. [Bilderzeugungs-API](https://help.aliyun.com/zh/model-studio/developer-reference/text-to-image-api-reference) | [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference) | [Wan 3.0 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference)

### 1. Native Bild- / Videopfade
| Funktion | Pfad |
| :--- | :--- |
| Bild einreichen | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Video einreichen | `POST /api/v1/services/aigc/video-generation/video-synthesis` (`happywan` / `happywan-prime` / `wan3.0-video`) |
| Aufgabenabfrage | `GET /api/v1/tasks/{task_id}` |
| TTS / Audio-Gen | `POST /api/v1/services/audio/tts/SpeechSynthesizer` (`qwen-audio-3.1-tts-flash` / `plus` / `next`) |

> Vollständige `curl`-Beispiele, Parametertabellen und Stimmenkatalog für Qwen-Audio siehe **[Qwen Audio & TTS]({{doc:qwen-audio}})**.

Asynchrone Aufgaben erfordern den Request-Header `X-DashScope-Async: enable`. Request-Bodys mit `input`/`parameters` werden vom Gateway unverändert weitergeleitet.

### 2. Text-Embeddings und Rerank
* **Embeddings**: `/compatible-mode/v1/embeddings` (`POST`), z. B. `text-embedding-v4`
* **Rerank**:
  * Kompatibler Pfad: `/compatible-api/v1/reranks` (z. B. qwen3-rerank)
  * Nativer Pfad: `/api/v1/services/rerank/text-rerank/text-rerank` (z. B. gte-rerank-v2)
