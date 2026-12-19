# Справочник открытых эндпоинтов

Используйте API-ключ платформы для вызова следующих эндпоинтов:

### 1. Маршруты протокола OpenAI
| Название эндпоинта | Путь (Path) | Метод | Тип протокола |
| :--- | :--- | :--- | :--- |
| Диалог чата OpenAI | `/v1/chat/completions` | `POST` | Совместимый с OpenAI |
| Responses | `/v1/responses` | `POST` | Совместимый с OpenAI |
| Эмбеддинги (Embeddings) | `/v1/embeddings` | `POST` | Совместимый с OpenAI |
| Генерация изображений (Text2Image) | `/v1/images/generations` | `POST` | Совместимый с OpenAI |
| Редактирование изображений (Image Edit) | `/v1/images/edits` | `POST` | Совместимый с OpenAI |
| Отправка асинхронной видеозадачи | `/v1/video/generations` | `POST` | Совместимый с OpenAI |
| Запрос статуса асинхронной видеозадачи | `/v1/video/generations/{task_id}` | `GET` | Совместимый с OpenAI |
| Отмена асинхронной видеозадачи | `/v1/video/generations/{task_id}` | `DELETE` | Совместимый с OpenAI |
| Отправка асинхронной 3D-задачи | `/v1/3d/generations` | `POST` | Совместимый с OpenAI |
| Запрос статуса асинхронной 3D-задачи | `/v1/3d/generations/{task_id}` | `GET` | Совместимый с OpenAI |
| Отмена асинхронной 3D-задачи | `/v1/3d/generations/{task_id}` | `DELETE` | Совместимый с OpenAI |
| Синтез речи (Text-to-Speech) | `/v1/audio/speech` | `POST` | Совместимый с OpenAI |
| Запрос доступной квоты токена | `/v1/balance` | `GET` | Данные аккаунта |
| Current Token Logs | `/v1/logs` | `GET` | Basic API |
| Список доступных моделей | `/v1/models` | `GET` | Данные аккаунта |

### 2. Маршруты Volcengine Ark (Volcengine)
| Название эндпоинта | Путь (Path) | Метод | Тип протокола |
| :--- | :--- | :--- | :--- |
| Диалог чата (OpenAI-совместимый) | `/api/v3/chat/completions` | `POST` | Volcengine Ark |
| Нативный Responses | `/api/v3/responses` | `POST` | Volcengine Ark |
| Мультимодальные эмбеддинги | `/api/v3/embeddings/multimodal` | `POST` | Volcengine Ark |
| Генерация изображений (Generations) | `/api/v3/images/generations` | `POST` | Volcengine Ark |
| Генерация аудио 1.5 (Seed Audio 1.5 Sync) | `/api/v3/contents/generations` | `POST` | Volcengine Ark |
| Отправка асинхронной задачи видео / 3D | `/api/v3/contents/generations/tasks` | `POST` | Volcengine Ark |
| Запрос статуса асинхронной задачи видео / 3D | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | Volcengine Ark |
| Отмена асинхронной задачи видео / 3D | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | Volcengine Ark |
| Синтез речи 3.0 (JSONL-поток) | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | Volcengine Ark |
| Синтез речи (текстовый поток SSE) | `/api/v3/tts/unidirectional/sse` | `POST` | Volcengine Ark |
| Синтез речи (бинарный Chunked) | `/api/v3/tts/unidirectional` | `POST` | Volcengine Ark |
| Генерация аудио (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | Volcengine Ark |
| Улучшение качества видео (Standard/Pro) | `/api/v1/tools/enhance-video` | `POST` | Volcengine MediaKit |
| Улучшение качества видео (Fast) | `/api/v1/tools/enhance-video-fast` | `POST` | Volcengine MediaKit |
| Улучшение качества видео (Generative) | `/api/v1/tools/enhance-video-generative` | `POST` | Volcengine MediaKit |
| Удаление субтитров с видео | `/api/v1/tools/erase-video-subtitle` | `POST` | Volcengine MediaKit |
| Запрос статуса медиазадачи | `/api/v1/tasks/{task_id}` | `GET` | Volcengine MediaKit |

### 3. Нативные маршруты других провайдеров
| Провайдер | Название эндпоинта | Путь (Path) | Метод |
| :--- | :--- | :--- | :--- |
| Alibaba Bailian | Генерация видео Wan (отправка) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| Alibaba Bailian | Генерация изображений Wan (отправка) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| Alibaba Bailian | Запрос асинхронной задачи (общий) | `/api/v1/tasks/{task_id}` | `GET` |
| Alibaba Bailian | Текстовые эмбеддинги | `/compatible-mode/v1/embeddings` | `POST` |
| Alibaba Bailian | Ранжирование документов (Rerank) | `/compatible-api/v1/reranks` | `POST` |
| Alibaba Bailian | TTS / Генерация аудио (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| Kling AI | Текст в видео (официальный нативный) | `/text-to-video/{model_id}` | `POST` |
| Kling AI | Изображение в видео (официальный нативный) | `/image-to-video/{model_id}` | `POST` |
| Kling AI | Omni Video (официальный нативный) | `/omni-video/{model_id}` | `POST` |
| Kling AI | Черновик в финал (официальный нативный) | `/draft-to-video/{model_id}` | `POST` |
| Kling AI | Запрос статуса задачи (официальный нативный) | `/tasks` | `GET` |
| Google | Генерация контента Gemini (официальный нативный) | `/v1/models/{model}:generateContent` | `POST` |
| Google | Потоковая генерация Gemini (официальный нативный) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | Генерация контента Gemini (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | Потоковая генерация Gemini (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini Interactions (официальный нативный) | `/v1/interactions` | `POST` |
| Google | Gemini Interactions (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | Нативные сообщения Claude | `/v1/messages` | `POST` |
| MiniMax | Совместимые с Anthropic Messages | `/anthropic/v1/messages` | `POST` |
| Vidu | Текст в видео (официальный нативный) | `/ent/v2/text2video` | `POST` |
| Vidu | Изображение в видео (официальный нативный) | `/ent/v2/img2video` | `POST` |
| Vidu | Видео по начальному и конечному кадру (официальный нативный) | `/ent/v2/start-end2video` | `POST` |
| Vidu | Видео по референсу (официальный нативный) | `/ent/v2/reference2video` | `POST` |
| Vidu | Запрос статуса задачи (официальный нативный) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | Генерация видео (официальный нативный) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | Запрос статуса задачи (официальный нативный) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | Генерация видео (Ark-совместимый) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | Запрос статуса задачи (Ark-совместимый) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |