# Генерация изображений Qwen

Совместимость с OpenAI: `POST /v1/images/generations`. Нативный путь: `/api/v1/services/aigc/multimodal-generation/generation`. [API генерации изображений](https://help.aliyun.com/zh/model-studio/qwen-image-generation-and-editing-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_2_0_0.4ef45598uDMl78)

> Точные ID моделей уточняйте в разделе платформы «Список открытых моделей». На пути, совместимом с OpenAI, используйте **`prompt` + `image` / `image_urls`**; параметры `messages`, `style` и `quality` не поддерживаются.

---

## 1. Интеграция в формате OpenAI (POST)

* **Путь**: `https://{{domain}}/v1/images/generations`
* **Аутентификация**: `Authorization: Bearer sk-your_token`

### A. Текст в изображение (Text-to-Image)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Ночной киберпанк-город, неоновые отражения, ультрачеткий фотореализм, кинематографическая композиция",
    "size": "1024*1024",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Одиночный референс / Изображение в изображение

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Персонаж с референсного изображения стоит у окна библиотеки и смотрит вдаль, кинематографический естественный свет",
    "image": "https://example.com/assets/character_face.jpg",
    "size": "1024*1024",
    "n": 1
  }'
```

### C. Генерация по нескольким референсным изображениям

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Используя внешность персонажа с первого изображения и атмосферу сцены со второго изображения, единый иллюстративный стиль, теплый естественный свет",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/scene.png"
    ],
    "size": "1280*720",
    "n": 2
  }'
```

### D. Негативный промпт

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Ночной киберпанк-город, неоновые отражения, ультрачеткий фотореализм",
    "negative_prompt": "размытость, низкое качество, деформация, водяной знак",
    "size": "1024*1024",
    "n": 1
  }'
```

---

## 2. Словарь параметров для OpenAI-совместимого режима

| Параметр | Тип | Обязательный | Описание |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Да | Например, `qwen-image-3.0-pro` |
| `prompt` | `string` | Да | Описание изображения |
| `negative_prompt` | `string` | Нет | Негативный промпт |
| `image` | `string / array` | Нет | URL референсного изображения; одиночная строка или массив URL |
| `image_urls` | `array` | Нет | Массив URL для мультиреференса (эквивалентен массиву `image`; используйте любой из них) |
| `size` | `string` | Нет | Например, `1024*1024`, `1280*720`; формат `1024x1024` автоматически преобразуется в `*` |
| `n` | `integer` | Нет | Количество генерируемых изображений, по умолчанию `1` |
| `response_format` | `string` | Нет | `url` (по умолчанию, ссылка на изображение) или `b64_json` (кодировка Base64) |

---

## 3. Нативные маршруты Alibaba Bailian (кратко)

| Возможность | Путь |
| :--- | :--- |
| Отправка задачи генерации изображения | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Асинхронный запрос | `GET /api/v1/tasks/{task_id}` |

Запросы, уже содержащие официальную структуру `input` / `parameters`, пробрасываются без изменений; для асинхронных задач требуется заголовок `X-DashScope-Async: enable`.

---

## 4. Пример ответа (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/qwen_img_1.png" },
    { "url": "https://example.com/output/qwen_img_2.png" }
  ]
}
```
