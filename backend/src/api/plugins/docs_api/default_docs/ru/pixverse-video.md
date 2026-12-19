# Видео PixVerse V7

Видеомодель PixVerse V7 (`pixverse-v7-jm`) поддерживает генерацию текст-в-видео, изображение-в-видео по первому кадру и мультимодальную генерацию по референсам (изображения / видео / аудио) по асинхронному OpenAI-совместимому протоколу.

- **OpenAI-совместимый протокол**: отправка через `POST /v1/video/generations`, опрос через `GET /v1/video/generations/{task_id}` (или `GET /v1/tasks/{task_id}`)

> [!NOTE]
> - **Параметры по умолчанию и диапазоны**: по умолчанию `resolution: "720p"` (`480p`, `720p`, `1080p`, `2k`; **`4k` не поддерживается**), `ratio: "16:9"` (`16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3`; **`adaptive` не поддерживается**) и `duration: 5` (`4`–`60` целых секунд).
> - **Ограничения режимов и медиа**: **конечный кадр (`last_frame`) не поддерживается**. Режим первого кадра принимает только 1 изображение и несовместим с референсными материалами. В `images` 1 обычный URL считается `first_frame`, а 2+ URL или запрос с `videos`/`audios` — `reference_image` (для одного референсного фото без видео/аудио передайте `{ "url": "...", "role": "reference_image" }` явно). Всего референсных материалов ≤ 40 (изображений ≤ 30; видео ≤ 5 по 3–30 с, суммарно ≤ 30 с; аудио ≤ 5 по 3–30 с, суммарно < 30 с; передавать только аудио нельзя). Публичные URL должны скачиваться напрямую без авторизации.
> - **Тарификация и срок хранения**: оплачивается по формуле `(длительность результата + суммарная длительность референсных видео) × тариф разрешения` (первый кадр, референсные изображения и аудио не тарифицируются). При наличии `videos` в `usage` возвращаются `input_video_duration`, `output_video_duration` и суммарная `duration`. Ссылки на результат действуют до 72 часов — скачивайте их своевременно.

---

## 1. Отправка задачи генерации видео (POST)

### A. Текст в видео
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Закат у моря, волны разбиваются о прибрежные скалы, медленная боковая панорама, кинематографичный свет",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Изображение в видео (первый кадр)
> Поддерживается только 1 изображение первого кадра; нельзя смешивать с референсными фото, видео или аудио (`last_frame` не поддерживается).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Персонаж поворачивается и идёт к камере при естественном дневном свете",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. Мультимодальный референс (Изображение + Видео + Аудио)
> Нельзя передавать аудио отдельно — его нужно сочетать с `images` или `videos`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Использовать персонажа с референсного изображения, повторить движение камеры из референсного видео и ритм аудио на дождливой ночной улице",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. Опрос результата задачи (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Справочник параметров

| Параметр | Тип | Обяз. | По умолчанию | Описание |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Да** | - | ID модели, например `pixverse-v7-jm` |
| `prompt` | `string` | **Да** | - | Текст промпта (до 20 000 символов) |
| `images` / `image_urls` | `array` | Нет | - | Первый кадр (1) или референсные изображения (≤ 30, публичный URL или Base64); 1 URL по умолчанию `first_frame`, 2+ или с `videos`/`audios` — `reference_image`; для одного референсного фото явно укажите `role: "reference_image"`; `last_frame` не поддерживается |
| `videos` | `array` | Нет | - | Публичные HTTP/HTTPS URL референсных видео (≤ 5 роликов, 3–30 с каждый, всего ≤ 30 с) |
| `audios` | `array` | Нет | - | Публичные HTTP/HTTPS URL референсных аудио (≤ 5 треков, 3–30 с каждый, всего < 30 с; обязательно с `images` или `videos`, не тарифицируется) |
| `resolution` | `string` | Нет | `"720p"` | Разрешение: `480p`, `720p`, `1080p`, `2k` (`4k` не поддерживается) |
| `ratio` | `string` | Нет | `"16:9"` | Соотношение сторон: `16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3` (`adaptive` не поддерживается) |
| `duration` | `integer` | Нет | `5` | Длительность результата в целых секундах (`4`–`60`) |
| `callback_url` | `string` | Нет | - | Callback URL для асинхронного уведомления (публично доступный HTTPS) |

---

## 4. Примеры ответа

**Отправка**: `{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**Завершено** (напр., результат 8 с + референсное видео 6 с):
```json
{
  "id": "vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b",
  "object": "video.generation",
  "status": "completed",
  "created": 1783819200,
  "data": [{ "url": "https://example.com/output/pixverse_v7.mp4" }],
  "usage": {
    "SR": 720,
    "ratio": "9:16",
    "input_video_duration": 6,
    "output_video_duration": 8,
    "duration": 14
  }
}
```

При асинхронном опросе даже при HTTP 200 может возвращаться `"status": "failed"`; подробнее см. [Коды ошибок шлюза и устранение неполадок]({{error_codes_href}}).