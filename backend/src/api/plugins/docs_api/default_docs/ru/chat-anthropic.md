# Сообщения диалога (Anthropic)

Совместимый с Anthropic путь: `POST /v1/messages`. Подходит для проектов, использующих Anthropic SDK или нативный протокол. [Messages API](https://docs.anthropic.com/en/api/messages)

* **Путь**: `https://{{domain}}/v1/messages`
* **Аутентификация**: `x-api-key: sk-your_token_here`
* **Обязательный Header**: `anthropic-version: 2023-06-01`
* **`max_tokens`**: обязательный параметр

При мультимодальном вводе `content` передаётся в виде массива; для изображений используется `type: image`, **поддерживается только base64** (`source.type = base64`), URL-источники не поддерживаются.

---

## 1. Только текст

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Привет! Представься одним предложением."}
    ]
  }'
```

---

## 2. Мультимодальность: изображение + текст (Base64)

Поле `data` должно содержать **чистый base64** (без префикса `data:image/...;base64,`).

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/jpeg",
              "data": "<raw-base64>"
            }
          },
          { "type": "text", "text": "Что изображено на этой картинке? Кратко опиши." }
        ]
      }
    ]
  }'
```

`media_type`: `image/jpeg`, `image/png`, `image/gif`, `image/webp`.

---

## 3. Мультимодальность: сравнение нескольких изображений

Добавьте ещё несколько блоков `image` в формате base64, а затем блок `text`:

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-a>"
            }
          },
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-b>"
            }
          },
          { "type": "text", "text": "Сравни различия между этими двумя изображениями." }
        ]
      }
    ]
  }'
```

---

## 4. Основные параметры

| Параметр | Тип | Обязательный | Описание |
| :--- | :--- | :--- | :--- |
| `model` | string | Да | ID модели Claude |
| `messages` | array | Да | `content`: строка или `[text / image(base64)]` |
| `max_tokens` | integer | Да | Максимальное число токенов ответа |
| `stream` | boolean | Нет | `true` потоковый ответ (SSE) / `false` полный ответ сразу (по умолчанию `false`) |
| `temperature` | number | Нет | 0~1 |
| `system` | string | Нет | Системный промпт (поле верхнего уровня, не внутри messages) |

SDK: официальный `anthropic` с `base_url="https://{{domain}}"` (префикс `/v1` добавляется автоматически) и токеном этой платформы в `api_key`.

> Для OpenAI-совместимого чата (`/v1/chat/completions`) см. пункт меню **«Чат (Chat)»**.
