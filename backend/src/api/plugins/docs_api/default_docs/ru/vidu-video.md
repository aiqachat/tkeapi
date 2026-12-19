# Генерация видео Vidu

Флагманская видеомодель Vidu `viduq4-preview` специализируется на высококачественной генерации **видео из изображения (по первому кадру) и генерации по нескольким референсам объектов и аудио (reference2video)**.

Платформа полностью поддерживает оба протокола доступа:
* **OpenAI-совместимый протокол**: отправка `POST /v1/video/generations`, запрос статуса `GET /v1/video/generations/{task_id}`;
* **Нативный протокол Vidu**: отправка `POST /ent/v2/img2video`, `POST /ent/v2/reference2video`, запрос статуса `GET /ent/v2/tasks/{id}/creations`.

> [!NOTE]
> **Границы возможностей модели**:
> Модель `viduq4-preview` предназначена для высококачественной генерации из изображения и по референсам объектов, и **не поддерживает генерацию исключительно из текста (text2video) и генерацию по первому и последнему кадрам (start-end2video)**.
> * При отправке запроса необходимо указать минимум 1 референсное изображение в `images`;
> * Если требуется генерация из текста или управление переходами между первым и последним кадрами, выберите соответствующую модель Vidu с поддержкой этих функций (например, `viduq2`) и вызовите соответствующий эндпоинт (`POST /ent/v2/text2video` или `POST /ent/v2/start-end2video`).

---

## 1. Примеры запросов на генерацию видео (POST)

* **HTTP Method**: `POST`
* **Заголовок авторизации**: `Authorization: Bearer sk-your_token_here`
* **Content-Type**: `application/json`

### A. Классическая генерация видео из изображения (по первому кадру)
Передайте 1 изображение в качестве первого кадра — модель создаст естественное и реалистичное движение и перемещение камеры в соответствии с текстовым промптом.

**Запрос через OpenAI-совместимый интерфейс:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Девушка на изображении поворачивает голову и улыбается, легкий ветер развевает волосы, колышутся тени деревьев, кинематографическое освещение и естественные движения",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5,
    "generate_audio": true
  }'
```

**Запрос через нативный эндпоинт Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Девушка на изображении поворачивает голову и улыбается, легкий ветер развевает волосы, колышутся тени деревьев, кинематографическое освещение и естественные движения",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "duration": 5,
    "audio": true
  }'
```

### B. Генерация по нескольким референсам объектов и с аудиовходом (reference2video)
Передайте одно или несколько референсных изображений объектов/персонажей, а также ссылки на референсное аудио через `audios` (OpenAI-совместимый формат) или `sounds` (нативный формат Vidu), чтобы задать движения и звуковую атмосферу видео.

**Запрос через OpenAI-совместимый интерфейс:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Персонаж с первого изображения исполняет танец с мечом в древнем бамбуковом лесу, точные и изящные движения в ритме фоновой музыки",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "audios": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p"
  }'
```

**Запрос через нативный эндпоинт Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/reference2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Персонаж с первого изображения исполняет танец с мечом в древнем бамбуковом лесу, точные и изящные движения в ритме фоновой музыки",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "sounds": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p",
    "off_peak": true
  }'
```

---

## 2. Опрос результата задачи (GET)

* **Официальный нативный эндпоинт запроса статуса**: `/ent/v2/tasks/{id}/creations`
* **OpenAI-совместимый эндпоинт запроса статуса**: `/v1/video/generations/{task_id}` или `/v1/tasks/{task_id}`

### Пример запроса
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Полный справочник параметров

| Параметр OpenAI | Официальный параметр Vidu | Тип | Обязательно | По умолчанию | Описание и ограничения |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `string` | **Да** | - | Имя модели генерации видео, например `viduq4-preview`. |
| `images` / `image_urls` | `images` | `array` | **Да** | - | Массив URL изображений: 1 для первого кадра (`img2video`), 1 или более для референсов объектов (`reference2video`). (Примечание: `viduq4-preview` не поддерживает начальный и конечный кадры). |
| `prompt` | `prompt` | `string` | Нет | - | Текстовое описание движений и работы камеры. |
| `audios` | `sounds` | `array` | Нет | - | Массив URL референсного аудио (доступно только в `reference2video`). |
| `resolution` | `resolution` | `string` | Нет | `"540p"` | Разрешение видео: `"540p"`, `"720p"`, `"1080p"`. |
| `ratio` | `aspect_ratio` | `string` | Нет | `"16:9"` | Соотношение сторон: `"16:9"`, `"9:16"`, `"1:1"`. |
| `duration` | `duration` | `integer` | Нет | `5` | Длительность видео в секундах (поддерживается 3, 5, 8 и др.). |
| `generate_audio` | `audio` | `boolean` | Нет | `false` | `true` со звуком и музыкой / `false` без звука. |
| - | `off_peak` | `boolean` | Нет | `false` | `true` генерация в непиковое время (дешевле) / `false` обычная очередь с приоритетом. |
| `seed` | `seed` | `integer` | Нет | - | Целочисленный seed (`0` или не передавать — случайно; одинаковое значение воспроизводит результат). |

---

## 4. Примеры ответа (200 OK)

* **Ответ на нативную отправку задачи (POST)**:
```json
{
  "task_id": "1250000000-vidu999",
  "type": "img2video",
  "state": "created",
  "model": "viduq4-preview",
  "prompt": "Девушка на изображении поворачивает голову и улыбается...",
  "duration": 5,
  "created_at": "2026-10-12T11:24:00.000Z"
}
```

* **Ответ на нативный опрос задачи (генерация завершена) (GET)**:
```json
{
  "id": "1250000000-vidu999",
  "type": "img2video",
  "state": "success",
  "err_code": "",
  "err_msg": "",
  "creations": [
    {
      "id": "1250000000-vidu999_0",
      "url": "https://example.com/output/vidu_video.mp4",
      "cover_url": "https://example.com/output/vidu_cover.jpg"
    }
  ]
}
```
