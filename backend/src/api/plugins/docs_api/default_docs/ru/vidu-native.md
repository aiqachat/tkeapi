# Руководство по нативному протоколу Vidu

Если ваше клиентское приложение уже использует официальный SDK или нативный формат запросов Vidu, вы можете указать эту платформу в качестве Base URL и бесшовно обращаться к официальным эндпоинтам Vidu. [Центр документации для разработчиков Vidu](https://platform.vidu.cn/docs)

### 1. Эндпоинты видеомоделей (официальные нативные)
* **Текст в видео (Text-to-Video)**: `POST /ent/v2/text2video` (требуется модель с поддержкой text-to-video, например `viduq2`)
* **Изображение в видео (Image-to-Video)**: `POST /ent/v2/img2video` (поддерживается моделями `viduq4-preview`, `viduq2` и др.)
* **Начальный и конечный кадры в видео (Start-End-to-Video)**: `POST /ent/v2/start-end2video` (требуется модель с поддержкой начального/конечного кадров, например `viduq2`)
* **Референсы в видео (Reference-to-Video)**: `POST /ent/v2/reference2video` (поддерживается моделями с мультиреференсом/аудиореференсом, например `viduq4-preview`)
* **Запрос статуса задачи и опрос результатов**: `GET /ent/v2/tasks/{id}/creations`

### 2. Аутентификация и общие спецификации
* **Способ аутентификации**: передавайте Bearer-токен в HTTP-заголовке:
  ```http
  Authorization: Bearer sk-your_token_here
  ```
* **Ответ на создание задачи**: содержит `task_id`, тип задачи `type`, статус `state: "created"`, имя модели `model` и переданные параметры;
* **Ответ на опрос статуса**: содержит идентификатор задачи `id`, тип `type`, статус `state` (`"success"` / `"failed"` / `"processing"` / `"queueing"`), код ошибки `err_code` и массив результатов `creations` (с полями `id`, `url`, `cover_url` для каждого видео).

### 3. Примеры нативных запросов (Curl)

#### A. Создание задачи Image-to-Video (на примере viduq4-preview)
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Девушка на изображении поворачивает голову и нежно улыбается, легкий ветер развевает ее волосы, реалистичное кинематографическое освещение",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### B. Создание задачи Text-to-Video (требуются модели с поддержкой генерации из текста)
```bash
curl -X POST https://{{domain}}/ent/v2/text2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq2",
    "prompt": "Милый щенок сиба-ину радостно бежит по зеленому лугу под ярким солнцем, ультрареалистичное качество",
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### C. Опрос статуса задачи
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

### 4. Примечания по совместимости
* При использовании стандартных OpenAI-совместимых клиентов или SDK можно продолжать работать через `/v1/video/generations`.
* При использовании официального SDK или скриптов Vidu обращайтесь напрямую к `/ent/v2/*`.
* Оба протокольных входа используют единые права токенов, балансировку нагрузки между каналами и систему биллинга.
