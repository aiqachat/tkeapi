# Генерация изображений Kling

Совместимость с OpenAI: `POST /v1/images/generations`. Нативные пути: `/v1/images/generations`, `/v1/images/omni-image`.

---

## 1. Примеры кода для отправки задачи генерации изображения (POST)

* **HTTP Method**: `POST`
* **Путь запроса**: `https://{{domain}}/v1/images/generations`
* **Заголовок аутентификации**: `Authorization: Bearer sk-your_token`

### A. Классическая генерация по тексту (с управлением пропорциями и негативным промптом)

Управлять результатом генерации можно с помощью соотношения сторон, разрешения и негативного промпта.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Оживлённая городская улица дождливой ночью, неоновые огни отражаются на мокрой мостовой, реалистичный научно-фантастический стиль, кинематографичное слабое освещение, разрешение 4K",
    "negative_prompt": "низкое качество, размытие, искажённая анатомия, деформация, уродливо",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Изображение в изображение и множественный референс объекта (Image-to-Image / Subject Image)

Передайте `image` / `image_urls` для генерации image-to-image или референса объекта (1 изображение — image-to-image, несколько — референс объекта).
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Перерисуй дизайн мультяшного персонажа с первого изображения и органично впиши его в фон, сохранив позу без изменений",
    "image_urls": [
      "https://example.com/assets/cartoon_char.png",
      "https://example.com/assets/background_scene.png"
    ],
    "ratio": "3:4",
    "n": 1
  }'
```

---

## 2. Полный справочник параметров

| Параметр | Тип | Обязательный | По умолчанию | Описание и ограничения |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Да** | - | Модель генерации изображений, например `kling-v3-omni`. |
| `prompt` | `string` | **Да** | - | Текстовый промпт с описанием сцены, до 2000 символов. |
| `negative_prompt` | `string` | Нет | - | Негативный промпт. |
| `ratio` / `aspect_ratio` | `string` | Нет | `"1:1"` | Соотношение сторон. Варианты: `"1:1"`, `"16:9"`, `"9:16"`, `"4:3"`, `"3:4"`. |
| `resolution` / `size` | `string` | Нет | `"1k"` | Уровень чёткости: `"1k"` / `"2k"`. |
| `image` | `string / array` | Нет | - | URL референсного изображения (строка или массив). |
| `image_urls` | `array` | Нет | - | Массив URL референсных изображений. |
| `n` | `integer` | Нет | `1` | Количество генерируемых изображений, обычно `1`–`4`. |
| `watermark` | `boolean` | Нет | `false` | `true` с водяным знаком / `false` без водяного знака. |
| `response_format` | `string` | Нет | `"url"` | `"url"` или `"b64_json"`. |

---

## 3. Пример ответа (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_kling_city.png"
    }
  ]
}
```
