# Видео HappyWan

Универсальные модели Alibaba Bailian `happywan` (стандарт) и `happywan-prime` (быстрая) поддерживают `480P`–`1080P`, до `45s` со звуком, текст в видео, ключевые кадры, мультимодальный референс, редактирование и продление. Официально: [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference).

- **OpenAI-совместимый API (рекомендуется)**: Отправка `POST /v1/video/generations`; опрос `GET /v1/video/generations/{task_id}` (или `/v1/tasks/{task_id}`)
- **Нативный passthrough Bailian**: Отправка `POST /api/v1/services/aigc/video-generation/video-synthesis` (заголовок `X-DashScope-Async: enable`); опрос `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **По умолчанию и лимиты**: `1080P`, `duration: -1` (адаптивно или `2`–`45`), `ratio: "adaptive"`, `audio: true` (цена со звуком и без одинакова), `output_format: "mp4"`; лимиты: изображения ≤ 50, видео ≤ 10, аудио ≤ 10.
> - **Исключения и одно изображение**: Начальный/конечный кадры (`first_frame` / `last_frame`) и референсы (`reference_*`) нельзя смешивать. При наличии видео/аудио или `reference_task_type` (`reference` / `edit` / `extend`) одно фото становится `reference_image`.

---

## 1. OpenAI-совместимая интеграция (POST)

### A. Текст в видео
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Котёнок бежит по освещённой луной крыше, вдалеке мерцает неон, кинематографичный план",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. Ключевые кадры (с возвратом последнего кадра)
> 1 URL = `first_frame`, 2+ URL = `reference_image`; для начального/конечного кадров укажите `role`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Плавный наезд камеры от цветочного поля к золотому закату над горными облаками",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. Мультимодальный референс (Изображение + Видео + Аудио)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Движение из видео 1 с персонажем изображения 1 в сцене изображения 2 под ритм аудио 1",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. Редактирование и продление видео
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Преобразовать видео 1 в пластилиновую анимацию, сохранив движения и оригинальный звук",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **Продление**: установите `reference_task_type: "extend"`, сохраните `ratio: "adaptive"` и передайте только `videos`.

---

## 2. Опрос результата (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Справочник параметров

| Параметр | Тип | Обяз. | По умолч. | Описание |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Да** | - | `happywan` (стандарт) или `happywan-prime` (быстрая) |
| `prompt` | `string` | Нет | - | Текстовый промпт (обязателен без `media`) |
| `images` / `image_urls` | `array` | Нет | - | URL или `{url, role}` (≤ 50; 1 URL = `first_frame`, 2+ = `reference_image`) |
| `videos` / `audios` | `array` | Нет | - | URL референс-видео / аудио (по ≤ 10; `reference_video` / `reference_audio`) |
| `reference_task_type` | `string` | Нет | `"auto"` | `auto`, `reference`, `edit` (`duration=-1`, `ratio="adaptive"`), `extend` (`ratio="adaptive"`, только `videos`) |
| `resolution` / `size` | `string` | Нет | `"1080P"` | `480P`, `720P`, `1080P` |
| `ratio` | `string` | Нет | `"adaptive"` | `adaptive`, `16:9`, `9:16`, `4:3`, `3:4`, `1:1`, `21:9` |
| `duration` | `integer` | Нет | `-1` | `-1` (адаптивно) или целое `2`–`45` с |
| `audio` / `generate_audio` | `boolean` | Нет | `true` | `true` со звуком / `false` без звука (цена одинакова) |
| `output_format` | `string` | Нет | `"mp4"` | `mp4` или `mov` |
| `return_last_frame` | `boolean` | Нет | `false` | `true` вернуть JPEG-ссылку последнего кадра / `false` не возвращать |
| `watermark` / `seed` | `bool/int` | Нет | `false/-` | `watermark`: `true` с водяным знаком / `false` без; `seed`: целое число (seed) |

---

## 4. Нативный passthrough Bailian (Миграция SDK)

Клиентам DashScope SDK **достаточно заменить Base URL на `https://{{domain}}`** и указать токен (опрос: `GET /api/v1/tasks/{task_id}`):

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "Сцена уличного танца с персонажем изображения 1 и движениями из видео 1",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. Примеры ответов

**Отправка**: `{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**Завершено**:
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

При асинхронном опросе даже при HTTP 200 может возвращаться `"status": "failed"`; подробнее см. [Коды ошибок шлюза и устранение неполадок]({{error_codes_href}}).
