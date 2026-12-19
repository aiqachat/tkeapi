# Guía de la API nativa de Alibaba Bailian (DashScope)

Rutas compatibles de Alibaba Cloud Bailian. Para ver ejemplos compatibles con **OpenAI**, consulta **`wan-image` (generación de imágenes Qwen)**, **`wan-video` (generación de video Wan)** y **`happywan-video` (video HappyWan)**; aquí solo se listan las rutas nativas y otras capacidades. [API de generación de imágenes](https://help.aliyun.com/zh/model-studio/developer-reference/text-to-image-api-reference) | [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference) | [Wan 3.0 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference)

### 1. Rutas nativas de imagen / video
| Capacidad | Ruta |
| :--- | :--- |
| Envío de imagen | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Envío de video | `POST /api/v1/services/aigc/video-generation/video-synthesis` (`happywan` / `happywan-prime` / `wan3.0-video`) |
| Consulta de tarea | `GET /api/v1/tasks/{task_id}` |
| TTS / Audio Gen | `POST /api/v1/services/audio/tts/SpeechSynthesizer` (`qwen-audio-3.1-tts-flash` / `plus` / `next`) |

> Ejemplos `curl` completos, tabla de parámetros y catálogo de voces Qwen en **[Audio y TTS Qwen]({{doc:qwen-audio}})**.

Las tareas asíncronas requieren el encabezado `X-DashScope-Async: enable`. Los cuerpos de solicitud que contienen `input`/`parameters` se reenvían tal cual por el gateway.

### 2. Embeddings de texto y Rerank
* **Embeddings**: `/compatible-mode/v1/embeddings` (`POST`), p. ej., `text-embedding-v4`
* **Rerank**:
  * Ruta compatible: `/compatible-api/v1/reranks` (p. ej., qwen3-rerank)
  * Ruta nativa: `/api/v1/services/rerank/text-rerank/text-rerank` (p. ej., gte-rerank-v2)
