# Руководство по нативному протоколу Kling AI

Официальные нативные пути протокола Kling. Вызывайте с помощью вашего API-ключа платформы. [API генерации изображений](https://klingai.com/document-api/apiReference/model/OmniImage) | [API генерации видео](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. Эндпоинты видеомоделей (официальные нативные)
* **Текст в видео**: `/text-to-video/{model_id}` (`POST`)
* **Изображение в видео**: `/image-to-video/{model_id}` (`POST`)
* **Omni-видео по референсу**: `/omni-video/{model_id}` (`POST`)
* **Черновик в финал**: `/draft-to-video/{model_id}` (`POST`)
* **Запрос статуса задачи**: `/tasks?task_ids={task_id}` (`GET`)

*Примечание: эндпоинт запроса поддерживает проверку статуса одной или нескольких задач через query-параметр URL `task_ids`.*

### 2. Нативные примеры Kling 4.5 (`kling-4.5`)
Поддерживает текст в видео, первый/последний кадры и апскейл черновика (`1080p` финал, `480p` черновик без параметра `draft`, `4`–`45` с, соотношения `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`; без референсных фото/видео/аудио). OpenAI см. в [Генерация видео Kling]({{doc:kling-video}}).

* **Текст в видео** (`POST /text-to-video/kling-4.5`; `resolution: "480p"` создаёт черновик):
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **Изображение в видео / Первый и последний кадры** (`POST /image-to-video/kling-4.5`; `prompt` внутри `contents`, без `aspect_ratio`):
```bash
curl -X POST https://{{domain}}/image-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      { "type": "prompt", "text": "A person walks naturally into a garden with soft light" },
      { "type": "first_frame", "url": "https://example.com/first.png" },
      { "type": "last_frame", "url": "https://example.com/last.png" }
    ],
    "settings": { "duration": 5, "resolution": "1080p" }
  }'
```

* **Черновик в финал (`1080p`)** (`POST /draft-to-video/kling-4.5`; `draft_id` из `/tasks` `data[0].outputs[0].id` или `id` задачи):
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **Запрос статуса задачи** (`GET /tasks?task_ids={task_id}`, возвращает формат Kling `code: 0`, `data[0].outputs[]`, `usage.output_duration`):
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. Эндпоинты моделей изображений
* **Стандартная генерация (текст/изображение в изображение)**: `/v1/images/generations` (`POST`)
* **Генерация по нескольким изображениям**: `/v1/images/multi-image2image` (`POST`)
* **Генерация изображений Omni**: `/v1/images/omni-image` (`POST`)
* **Запрос статуса задачи**: `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. Ссылки на официальную документацию Kling
Подробную схему тела запроса (например, управление камерой `camera_control`, соотношение сторон `aspect_ratio`, начальный и конечный кадры и т. д.) см. в официальной документации:
* [Официальная спецификация Kling 4.5 Текст в видео](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [Официальная спецификация Kling 4.5 Изображение в видео](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [Официальная спецификация Kling 4.5 Черновик в видео](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [Официальная спецификация Kling OmniVideo](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [Официальная спецификация Kling OmniImage](https://klingai.com/document-api/apiReference/model/OmniImage)