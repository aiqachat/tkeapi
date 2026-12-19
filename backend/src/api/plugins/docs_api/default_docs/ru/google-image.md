# Генерация изображений Gemini

Совместимость с OpenAI: `POST /v1/images/generations`. Официальный нативный путь: `POST /v1/models/{model}:generateContent` (совместим с `/v1beta/models/{model}:generateContent`). [API генерации изображений](https://ai.google.dev/gemini-api/docs/image-generation?hl=zh-cn)

---

## 1. Примеры кода для отправки задачи генерации изображения (POST)

* **HTTP Method**: `POST`
* **Путь запроса**: `https://{{domain}}/v1/images/generations`
* **Заголовок аутентификации**: `Authorization: Bearer sk-your_token`

### A. Классическая генерация по тексту (с управлением соотношением сторон и разрешением)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Залитый солнцем японский сад, опадающие лепестки сакуры, кристально чистый пруд, сверхдетализированный свет и тени, стиль аниме Макото Синкая",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Изображение в изображение (Image-to-Image) / генерация по референсу

Движок изображений Gemini поддерживает передачу прямых веб-ссылок на изображения (URL) или данных `data:image/png;base64,...` для генерации «изображение в изображение» и генерации по нескольким референсам.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Сделай этого кота в кадре более научно-фантастическим, добавь светящиеся механические глаза, реалистичный стиль киберпанка",
    "image": "https://example.com/assets/my_cat.png",
    "ratio": "1:1",
    "resolution": "1k",
    "response_format": "url"
  }'
```

### C. Генерация по нескольким референсным изображениям

При передаче нескольких референсных изображений используйте массив `image_urls` (или массив `image`). Подходит для объединения нескольких материалов: персонаж + сцена, стиль + объект и т. п.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Используй внешность персонажа с первого изображения и сцену кафе со второго изображения, единый стиль иллюстрации, тёплый естественный свет",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/cafe_scene.png"
    ],
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

Также поддерживается смешанная передача Base64 (можно объединять с URL в одном массиве):

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Помести человека с первого изображения на фон второго изображения, сохраняя единое освещение и тени",
    "image": [
      "https://example.com/person.png",
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg..."
    ],
    "ratio": "1:1",
    "resolution": "1k"
  }'
```

### D. Генерация изображений с опорой на веб-поиск (Search Grounding)

Можно включить веб-поиск для привлечения актуальной визуальной информации при генерации.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Создай концепт-дизайн новейшего флагманского смартфона 2026 года с прозрачным экраном",
    "google_search": true,
    "google_image_search": true,
    "ratio": "16:9",
    "resolution": "1k"
  }'
```

### E. Генерация изображений в официальном нативном формате Gemini (POST /v1/models/{model}:generateContent)

Если ваше клиентское приложение (например, Google GenAI SDK, ComfyUI, плагины рабочих процессов и т. д.) использует официальную нативную структуру запросов Google, просто вызывайте официальный эндпоинт с вашим API-ключом платформы:

```bash
curl -X POST https://{{domain}}/v1/models/gemini-3-pro-image:generateContent \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [
          { "text": "Залитый солнцем японский сад, опадающие лепестки сакуры, сверхдетализированный свет и тени, стиль аниме Макото Синкая" }
        ]
      }
    ],
    "generationConfig": {
      "imageConfig": {
        "aspectRatio": "16:9",
        "imageSize": "1K"
      },
      "responseModalities": [
        "IMAGE"
      ]
    }
  }'
```

---

## 2. Полный справочник параметров

| Параметр | Тип | Обязательный | По умолчанию | Описание и ограничения |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Да** | - | Например, `gemini-3.1-flash-image-preview`. |
| `prompt` | `string` | **Да** | - | Текстовый промпт изображения. |
| `image` | `string / array` | Нет | - | URL или Base64 референсного изображения (одно изображение или массив). |
| `image_urls` | `array` | Нет | - | Массив URL референсных изображений; альтернатива `image`, рекомендуется для нескольких изображений. |
| `ratio` | `string` | Нет | `"1:1"` | Соотношение сторон: `"1:1"` / `"3:4"` / `"4:3"` / `"9:16"` / `"16:9"`. Имеет приоритет над `size`. |
| `resolution` | `string` | Нет | `"1k"` | Уровень чёткости: `"1k"` / `"2k"` / `"4k"`. Имеет приоритет над `size`. |
| `size` | `string` | Нет | - | Совместимый параметр: с двоеточием (например, `"16:9"`) задаёт соотношение сторон; без двоеточия (например, `"1k"`) — разрешение. **Не передавайте значения в пикселях вроде `"1024x1024"`**. |
| `response_format` | `string` | Нет | `"url"` | `"url"` или `"b64_json"`. |
| `n` | `integer` | Нет | `1` | Количество генерируемых изображений. |
| `google_search` | `boolean` | Нет | `false` | `true` включить / `false` отключить веб-поиск Google. |
| `google_image_search` | `boolean` | Нет | `false` | `true` включить / `false` отключить вспомогательный поиск по изображениям. |

---

## 3. Пример ответа (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_gemini_garden.png"
    }
  ]
}
```
