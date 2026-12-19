# Руководство по нативному API Volcengine Ark

Если ваш клиент уже использует пути запросов Volcengine Ark, просто укажите эту платформу в качестве Base URL и используйте API-ключ платформы — переписывать тело запроса в формат OpenAI не требуется.

### 1. Нативный чат и ответы (Chat & Responses)
* **Эндпоинт чата**: `/api/v3/chat/completions`
* **Эндпоинт нативных ответов**: `/api/v3/responses`
* **Метод запроса**: `POST`

Поддерживается формат Request Payload от Volcengine Ark. Спецификацию параметров см. в [Официальной документации Volcengine Ark](https://www.volcengine.com/docs/82379/1298454). [API чата и ответов](https://www.volcengine.com/docs/82379/1298454)

### 2. Нативная генерация изображений (Image Generations)
* **Эндпоинт**: `/api/v3/images/generations`
* **Метод запроса**: `POST`

Рекомендуется быстрая версия `doubao-seedream-5-0-flash-260915` или высокоточная `doubao-seedream-5-0-pro-260628` (обе поддерживают высокую точность одиночных изображений, разделение на слои `layer_decomposition` и прозрачный канал `background`). **Примечание: и Flash, и Pro поддерживают только одиночные изображения; серийная генерация и `sequential_image_generation` строго запрещены (иначе возвращается ошибка)**; для серийной генерации используйте `doubao-seedream-5-0-260128`. Примеры тел запросов см. в разделе «Генерация изображений Seedream». [API генерации изображений](https://www.volcengine.com/docs/82379/1541523)

### 3. Нативные задачи генерации видео (Video Studio)
* **Отправка задачи**: `/api/v3/contents/generations/tasks` (`POST`)
* **Запрос статуса задачи**: `/api/v3/contents/generations/tasks/{task_id}` (`GET`)
* **Отмена/удаление задачи**: `/api/v3/contents/generations/tasks/{task_id}` (`DELETE`)
* **Список истории задач**: `/api/v3/contents/generations/tasks` (`GET`)

Рекомендуется `doubao-seedance-2-5`. Поле `role` в `content`: `first_frame` / `last_frame` / `reference_image` / `reference_video` / `reference_audio`. [API генерации видео](https://www.volcengine.com/docs/82379/1520757)

2.5: длительность `4`–`30` или `-1`; для мультимодальных задач используйте `omni_reference_task_type` (`auto`/`edit`/`extend`); `output_format` — `mp4`/`mov`. Редактирование требует `ratio=adaptive` и `duration=-1`; первый кадр / продление требуют `ratio=adaptive`. Примеры тел запросов по сценариям см. в статье «Генерация видео Seedance». Информация о версиях 2.0 и более ранних находится в конце той же статьи.

```json
{
  "model": "doubao-seedance-2-5",
  "content": [
    {"type": "text", "text": "Персонаж с референсного изображения идет по улице после дождя"},
    {"type": "image_url", "image_url": {"url": "https://example.com/ref.png"}, "role": "reference_image"}
  ],
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```

### 4. Синтез речи и генерация аудио (TTS & Audio)
* **Audio Gen 1.5 (синхр.)**: `/api/v3/contents/generations` (`POST`) — `doubao-seed-audio-1-5-261128` (Bearer); текст, референсы аудио/фото/видео, разделение дорожек (`separate_audio`), дубляж на 30 языков (`dubbing_video`); тарификация/мин по `usage.duration_ms` (4 тарифа, 0 при ошибке).
* **TTS 3.0 (поток JSONL)**: `/api/v3/text-to-speech/{voice_id}/streaming` (`POST`) — `doubao-seed-tts-3.0` (`X-Api-Key` / Bearer); голос 3.0 в пути, `instructions` и таймкоды; оплата по символам (иероглиф=2, прочие=1).
* **TTS 2.0 (SSE / Chunked)**: `/api/v3/tts/unidirectional/sse` · `/api/v3/tts/unidirectional` (`POST`) — авторизация `X-Api-Key`, модель через `X-Api-Resource-Id` или `model`; Base64 JSON-фреймы.
* **Audio Gen 1.0 (синхр.)**: `/api/v3/tts/create` (`POST`) — `seed-audio-1.0` (`X-Api-Key` / Bearer); указывать `references` по порядку как `@音频1`–`@音频3`, изображение несовместимо с аудио/голосом; оплата за секунды `original_duration`.

> [!TIP]
> Для бинарного аудио используйте `/v1/audio/speech`; полные примеры `curl`, параметры и правила `@音频N` — в **[Doubao Audio & TTS]({{doc:volc-audio}})**.

### 5. API мультимодальных эмбеддингов (Multimodal Embeddings)
* **Эндпоинт**: `/api/v3/embeddings/multimodal` (`POST`)

Полностью совместимо с нативным форматом Request Payload от Volcengine Ark для извлечения мультимодальных векторов признаков (текст и изображение), при этом шлюз выполняет точный раздельный биллинг для текстовых и графических токенов.

### 6. Нативные задачи генерации 3D (3D Generation)
* **Отправка / Запрос / Отмена**: нативные эндпоинты `/api/v3/contents/generations/tasks` (`POST`) и `/api/v3/contents/generations/tasks/{task_id}` (`GET`/`DELETE`) автоматически маршрутизируются по типу модели; OpenAI-совместимые пути — `/v1/3d/generations` и `/v1/3d/generations/{task_id}`.
* **Поддерживаемые модели**: `doubao-seed3d-2-0-260328` (одно фото в 3D), `hyper3d-gen2-260112` (текст / фото в 3D), `hitem3d-2-0-251223` (фото / многоракурс в 3D).
* **Основные параметры**: `file_format` (`glb` / `obj` / `usd` / `usdz`), `subdivision_level` (`low` / `medium` / `high`), `seed`, `callback_url`; готовый файл возвращается в `content.file_url`, тарификация ведётся по `usage.completion_tokens`.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "content": [
    {"type": "image_url", "image_url": {"url": "https://example.com/object.png"}}
  ],
  "subdivision_level": "medium",
  "file_format": "glb"
}
```

> [!TIP]
> Спецификацию OpenAI см. в **[Генерация 3D]({{doc:3d}})**, а примеры и полный справочник параметров Seed3D / Hyper3D / Hitem3D — в **[3D Volcengine]({{doc:volc-3d}})**.
