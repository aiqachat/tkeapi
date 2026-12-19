# Диалоговое дополнение (Chat)

Совместимость с OpenAI: `POST /v1/chat/completions`. Единый доступ к ведущим большим языковым моделям.

* **Путь**: `https://{{domain}}/v1/chat/completions`
* **Аутентификация**: `Authorization: Bearer sk-your_token_here`

При мультимодальном вводе замените `content` со строки на массив; значение `type` для каждого фрагмента см. в примерах ниже. Поддержка изображений, аудио и видео зависит от выбранной модели.

---

## 1. Только текст

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "user", "content": "Привет! Представься одним предложением."}
    ],
    "stream": false
  }'
```

---

## 2. Мультимодальность: изображение + текст

`type: image_url`, где `url` поддерживает HTTP(S) или `data:image/...;base64,...`.

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "Что изображено на этой картинке? Кратко опиши." },
          {
            "type": "image_url",
            "image_url": { "url": "https://example.com/cat.jpg" }
          }
        ]
      }
    ]
  }'
```

При передаче нескольких изображений добавьте дополнительные блоки `image_url`.

---

## 3. Мультимодальность: аудио + текст

Два распространённых формата (выбирайте в зависимости от возможностей модели):

**A. Формат OpenAI `input_audio` (base64)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o-audio-preview",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "О чём говорится в этой аудиозаписи? Подведи итог на русском языке." },
          {
            "type": "input_audio",
            "input_audio": {
              "data": "<base64-audio>",
              "format": "wav"
            }
          }
        ]
      }
    ]
  }'
```

**B. Формат URL `audio_url` (поддерживается на некоторых каналах)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-audio-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "Пожалуйста, расшифруй и кратко перескажи эту аудиозапись." },
          {
            "type": "audio_url",
            "audio_url": { "url": "https://example.com/sample.wav" }
          }
        ]
      }
    ]
  }'
```

> Преобразование текста в речь (TTS) выполняется через отдельный эндпоинт `POST /v1/audio/speech` и не относится к мультимодальности `messages` чата.

---

## 4. Мультимодальность: видео + текст (для части моделей)

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-video-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "Кратко опиши основное содержание этого видео." },
          {
            "type": "video_url",
            "video_url": { "url": "https://example.com/demo.mp4" }
          }
        ]
      }
    ]
  }'
```

---

## 5. Основные параметры

| Параметр | Тип | Обязательный | Описание |
| :--- | :--- | :--- | :--- |
| `model` | string | Да | ID модели |
| `messages` | array | Да | `content`: строка или `[text / image_url / input_audio / audio_url / video_url]` |
| `stream` | boolean | Нет | `true` потоковый ответ (SSE) / `false` полный ответ сразу (по умолчанию `false`) |
| `temperature` | number | Нет | 0~2 |
| `max_tokens` | integer | Нет | Максимальное число токенов ответа |

SDK: официальный `openai` с `base_url="https://{{domain}}/v1"` и токеном этой платформы в `api_key`.
