# Генерация видео MiniMax

Совместимость с OpenAI: `POST /v1/video/generations`. Нативный путь: `/v2/video_generation`. [API генерации видео](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

MiniMax H3 поддерживает генерацию видео из текста, по начальному и конечному кадрам, а также мультимодальную генерацию по референсам (изображения/видео/аудио). Доступны два режима вызова:

- Совместимый с OpenAI: отправка через `POST /v1/video/generations`, опрос через `GET /v1/video/generations/{task_id}`
- Нативный MiniMax: отправка через `POST /v2/video_generation`, опрос через `GET /v2/query/video_generation/{task_id}`

> **Взаимоисключающие режимы**: Генерацию по первому/последнему кадру (`first_frame`/`last_frame`) и генерацию по референсам (`reference_image`/`reference_video`/`reference_audio`) нельзя смешивать в одном запросе.

---

## 1. Интеграция в формате OpenAI (POST)

* **HTTP Method**: `POST`
* **Путь запроса**: `https://{{domain}}/v1/video/generations`
* **Заголовок аутентификации**: `Authorization: Bearer sk-your_token`

### A. Текст в видео (Text-to-Video)

Для генерации из текста параметр `ratio` обязателен и не может принимать значение `adaptive`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Трейлер эпической космической оперы: женщина-капитан стоит одна перед обзорным окном, флот уходит в гиперпрыжок, мостик содрогается, она остается позади",
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Изображение в видео (Первый кадр / Первый и последний кадры)

1 изображение по умолчанию используется как первый кадр; 2 изображения — как первый и последний кадры. Также можно явно указать `role`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Камера наезжает на фигуру на заднем плане, от миски с раменом поднимается густой пар, движения плавные и естественные",
    "images": [
      "https://example.com/first_frame.png",
      "https://example.com/last_frame.png"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

Пример с явным указанием роли:

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Персонаж медленно поворачивается и улыбается, камера слегка приближается",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "resolution": "768P",
    "duration": 6
  }'
```

### C. Генерация видео по нескольким изображениям

Используйте `role: "reference_image"` (или эквивалентное поле `type`). В режиме референсов нельзя одновременно передавать первый и последний кадры.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Используя внешность персонажа с первого изображения и интерьер кафе со второго изображения, плавное движение операторского крана, персонаж несет кофе и садится за столик",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/cafe.png", "role": "reference_image" }
    ],
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Мультимодальный референс: изображение + видео + аудио

Требуется хотя бы одно референсное изображение или референсное видео; передача только аудио не поддерживается.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Персонаж говорит: Следуй за ветром, живи в моменте. Тембр соответствует референсному аудио, движения следуют за референсным видео",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": [
      "https://example.com/motion_ref.mp4"
    ],
    "audios": [
      "https://example.com/voice_ref.mp3"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

---

## 2. Результат опроса в формате OpenAI (GET)

* **Путь запроса**: `/v1/video/generations/{task_id}` или `/v1/tasks/{task_id}`

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Примеры нативных маршрутов MiniMax

Нативные маршруты идеально подходят для клиентов, уже интегрированных с официальным SDK / форматом запросов MiniMax — достаточно заменить Base URL и заголовок авторизации без переписывания запросов под формат OpenAI.

### A. Нативная отправка задачи

* **Путь запроса**: `/v2/video_generation`

```bash
curl -X POST https://{{domain}}/v2/video_generation \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "content": [
      { "type": "text", "text": "Дождливая неоновая ночь в городе, камера медленно приближается, человек поворачивается и смотрит в объектив" },
      { "type": "image_url", "image_url": { "url": "https://example.com/first_frame.png" }, "role": "first_frame" }
    ],
    "resolution": "2K",
    "duration": 5,
    "aigc_watermark": true
  }'
```

### B. Нативный запрос статуса задачи

* **Путь запроса**: `/v2/query/video_generation/{task_id}`

```bash
curl -X GET https://{{domain}}/v2/query/video_generation/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 4. Полный словарь параметров

| Параметр | Тип | Обязательно | По умолчанию | Описание и ограничения |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Да** | - | Модель генерации видео; для канала V2 сейчас `MiniMax-H3` (ориентируйтесь на фактическое имя модели на платформе). |
| `prompt` | `string` | Обязательно для OpenAI-совместимого режима | - | Текстовое описание. Используется при вызове через OpenAI-совместимый маршрут. |
| `images` / `image_urls` | `array` | Нет | - | URL изображений или `{url, role}`. По умолчанию: 1 → `first_frame`, 2 → первый/последний кадры, 3+ → `reference_image`. Доступные роли: `first_frame`/`last_frame`/`reference_image` (`type` эквивалентно). До 9 референсных изображений. |
| `videos` | `array` | Нет | - | Массив URL или объектов референсных видео; по умолчанию `role=reference_video`, до 3 клипов, ~2–15 с на клип, суммарная длительность ≤15 с. |
| `audios` | `array` | Нет | - | Референсное аудио; по умолчанию `role=reference_audio`, до 3 фрагментов; нельзя использовать в качестве единственного референса. |
| `content` | `array` | Рекомендуется для нативного режима | - | Мультимодальный массив; имеет приоритет над плоскими полями при одновременном наличии. Оптимально для нативного маршрута MiniMax. |
| `resolution` | `string` | **Да*** | - | `768P` или `2K`. |
| `duration` | `integer` | **Да*** | - | Длительность видео в секундах, от `4` до `15`. |
| `ratio` | `string` | Условно | - | Обязательно и отлично от `adaptive` для text-to-video: `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`. Для image-to-video определяется входным изображением (`adaptive`). Опционально для reference-to-video, по умолчанию `adaptive`. |
| `watermark` / `aigc_watermark` | `boolean` | Нет | `false` | `true` с водяным знаком / `false` без (поля эквивалентны). |
| `callback_url` | `string` | Нет | - | URL обратного вызова (webhook) для уведомления о статусе задачи. |

\* Передавайте `resolution` / `duration` явно.

---

## 5. Пример ответа

* **Ответ на отправку задачи**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Ответ на запрос результата (завершено)**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/minimax_h3.mp4"
    }
  ]
}
```
