# Видео MAGI-2

Аудиовизуальная модель `magi-2` от Sand.ai поддерживает **1080p, целочисленную длительность 4–30 с и синхронное аудио по умолчанию**, охватывая текст-в-видео, начальный/конечный кадры и мультимодальные референсы (изображения, видео, аудио).

* **OpenAI-совместимый**: создание `POST /v1/video/generations`, опрос `GET /v1/video/generations/{task_id}` (или `/v1/tasks/{task_id}`)
* **Нативный Sand.ai**: создание `POST /v2/generations`, опрос `GET /v2/generations/{id}`
* **Ark-совместимый**: создание `POST /compatible/ark/api/v3/contents/generations/tasks`, опрос `GET /compatible/ark/api/v3/contents/generations/tasks/{id}` (см. **[Нативный API MAGI-2]({{doc:magi-native}})**)

> [!NOTE]
> * **По умолчанию**: разрешение `1080p` (масштабируется по эквивалентной площади пикселей ≈ `1920×1080`); `duration` `4`–`30` с или `-1` авто (по умолчанию `5`); `generate_audio` / `generateAudio` = `true`.
> * **Медиа-ссылки**: только публичные `https://` URL (≤ 10 изображений, ≤ 5 видео до 30 с суммарно, ≤ 5 аудио до 30 с суммарно).
> * **Кадры vs Мульти-референс**: 1 изображение или `role: "first_frame"` / `"last_frame"` в `images` — управление кадрами; ≥ 2 обычных URL (или `role: "reference_image"`) — мульти-референс.
> * **Без `watermark`**: официальный протокол не принимает `watermark`; готовые задачи возвращают прямые ссылки без авторизации.

---

## 1. Создание задачи (POST)

* **POST**: `https://{{domain}}/v1/video/generations`
* **Заголовок авторизации**: `Authorization: Bearer sk-your_token_here`

### A. Текст в видео
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Дождливая ночная киберпанк-улица Токио, неоновые вывески отражаются в мокром асфальте, плавный наезд камеры под шум дождя и далёкого города",
    "duration": 5,
    "ratio": "16:9",
    "resolution": "1080p",
    "generate_audio": true
  }'
```

### B. Начальный / конечный кадр
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Плавный кинематографичный переход от тихой заснеженной вершины на рассвете к золотому морю облаков на закате, подъём камеры и лёгкий ветер",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "duration": 8,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

### C. Мультимодальный референс
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Сохранить внешность персонажа с референсных изображений и движение камеры из видео-референса, прогулка по деревянному настилу у моря под фоновую мелодию",
    "images": ["https://example.com/character_1.png", "https://example.com/scene_ref.png"],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/bgm_ref.mp3"],
    "duration": 10,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

---

## 2. Опрос результата (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/task_01jxyz... \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Справочник параметров

| OpenAI-совместимый | Нативный Sand.ai (`/v2/generations`) | Ark-совместимый (`/compatible/ark/...`) | Тип | Обязат. | По умолч. | Описание и ограничения |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `model` | `string` | **Да** | - | ID модели, например `magi-2`. |
| `prompt` | `parts[type="text"].text` | `content[type="text"].text` | `string` | Усл. | - | Описание сцены и движения (до 15 000 символов; обязательно для текст-в-видео, опционально в официальном Ark с медиа/кадрами, но часть ретрансляторов требует его). |
| `images` / `image_urls` | `parts[type="reference_image"].image.url` | `content[type="image_url"]` (`role: "first_frame" \| "last_frame" \| "reference_image"`) | `array` | Нет | - | URL или объекты `{url, role}` изображений (до 10; 1 = первый кадр, поддерживает `first_frame` / `last_frame` / `reference_image`, ≥ 2 обычных URL = мульти-референс). |
| `videos` | `parts[type="reference_video"].video.url` | `content[type="video_url"].video_url.url` | `array` | Нет | - | URL референсных видео (до 5; 2–30 с каждое, всего ≤ 30 с). |
| `audios` | `parts[type="reference_audio"].audio.url` | `content[type="audio_url"].audio_url.url` | `array` | Нет | - | URL референсных аудио (до 5; всего ≤ 30 с). |
| `duration` | `duration` | `duration` | `integer` | Нет | `5` | Длительность в секундах (целое `4`–`30` или `-1` автовыбор). |
| `ratio` | `aspectRatio` | `ratio` | `string` | Нет | `"16:9"` | Соотношение сторон: `"21:9"`, `"16:9"`, `"4:3"`, `"1:1"`, `"3:4"`, `"9:16"` или `"adaptive"` (нативно также `w:h`). |
| `resolution` | `resolution` | `resolution` | `string` | Нет | `"1080p"` | Разрешение (только `"1080p"`; расчёт по эквивалентной площади, напр. `21:9` ≈ `2206×946`). |
| `generate_audio` | `generateAudio` | `generate_audio` | `boolean` | Нет | `true` | `true` генерировать аудио / `false` без звука. |
| `enhance_prompt` | `enhancePrompt` | `enhance_prompt` | `boolean` | Нет | `false` | `true` включить / `false` отключить улучшение промпта. |
| `seed` | `seed` | `seed` | `integer` | Нет | `-1` | Seed генерации (`-1` случайно или `0`–`4294967295`). |
| - | - | `omni_reference_task_type` | `string` | Нет | - | Режим мультимодального референса (опционально в Ark, напр. `"auto"`). |
| `safety_identifier` | `safetyIdentifier` | `safety_identifier` | `string` | Нет | - | Идентификатор безопасности конечного пользователя (1–64 печатных ASCII без пробелов, возвращается дословно при опросе). |

---

## 4. Пример ответа

```json
{
  "id": "task_01jxyz1234567890",
  "object": "video.generation",
  "status": "completed",
  "created": 1796378400,
  "data": [{ "url": "https://cdn.example.com/videos/magi2_output.mp4" }]
}
```
