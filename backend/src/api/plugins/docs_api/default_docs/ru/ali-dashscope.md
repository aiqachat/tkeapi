# Руководство по нативному API Alibaba Bailian (DashScope)

Пути совместимости Alibaba Bailian. Примеры для **OpenAI-совместимого API** см. в статьях **`wan-image` (генерация изображений Qwen)**, **`wan-video` (генерация видео Wan)** и **`happywan-video` (видео HappyWan)**; здесь приведены только нативные пути и прочие возможности. [API генерации изображений](https://help.aliyun.com/zh/model-studio/developer-reference/text-to-image-api-reference) | [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference) | [Wan 3.0 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference)

### 1. Нативные пути для изображений / видео
| Возможность | Путь |
| :--- | :--- |
| Отправка задачи генерации изображения | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Отправка задачи генерации видео | `POST /api/v1/services/aigc/video-generation/video-synthesis` (`happywan` / `happywan-prime` / `wan3.0-video`) |
| Запрос статуса задачи | `GET /api/v1/tasks/{task_id}` |
| TTS / Генерация аудио | `POST /api/v1/services/audio/tts/SpeechSynthesizer` (`qwen-audio-3.1-tts-flash` / `plus` / `next`) |

> Полные примеры `curl`, таблицы параметров и каталог голосов Qwen — в **[Аудио и TTS Qwen]({{doc:qwen-audio}})**.

Для асинхронных задач требуется заголовок `X-DashScope-Async: enable`. Тело запроса с полями `input`/`parameters` проксируется шлюзом без изменений.

### 2. Текстовые эмбеддинги (Embeddings) и Rerank
* **Эмбеддинги**: `/compatible-mode/v1/embeddings` (`POST`), например `text-embedding-v4`
* **Ранжирование (Rerank)**:
  * Совместимый путь: `/compatible-api/v1/reranks` (например, qwen3-rerank)
  * Нативный путь: `/api/v1/services/rerank/text-rerank/text-rerank` (например, gte-rerank-v2)
