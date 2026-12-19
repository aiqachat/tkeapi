# Руководство по нативному API Google Gemini

Если вы используете Google SDK или формат запросов Gemini, обращайтесь по приведённым ниже путям с вашим API-ключом платформы. [Официальная документация Gemini API](https://ai.google.dev/gemini-api/docs/generate-content/image-generation?hl=zh-cn)

### 1. Генерация текста (Non-stream)
* **Официальный нативный путь**: `/v1/models/{model}:generateContent` (совместим с `/v1beta/models/{model}:generateContent`)
* **Метод запроса**: `POST`

### 2. Потоковая генерация (Streaming)
* **Официальный нативный путь**: `/v1/models/{model}:streamGenerateContent` (совместим с `/v1beta/models/{model}:streamGenerateContent`)
* **Метод запроса**: `POST`

#### Пример основного тела запроса (Payload)
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [
        {
          "text": "Выступи в роли моего личного тревел-ассистента и составь 3-дневный маршрут по Киото для любования сакурой."
        }
      ]
    }
  ],
  "systemInstruction": {
    "parts": [
      {
        "text": "Ты профессиональный планировщик путешествий с дружелюбным и остроумным тоном."
      }
    ]
  },
  "generationConfig": {
    "temperature": 0.4,
    "maxOutputTokens": 2000,
    "responseMimeType": "text/plain"
  }
}
```

### 3. Единый интерфейс взаимодействия Interactions (v1 / v1beta)
* **Официальный нативный путь**: `/v1/interactions` (совместим с `/v1beta/interactions`)
* **Метод запроса**: `POST`

Единый интерфейс Interactions для Google Gemini, позволяющий напрямую задавать `model` (или `agent`) и `input` (текст, мультимодальные данные или многошаговый диалог), с поддержкой нативных параметров `system_instruction`, `tools`, `response_format` и других.

#### Пример основного тела запроса (Payload)
```json
{
  "model": "gemini-2.5-flash",
  "input": "Пожалуйста, помоги мне составить 3-дневный маршрут по Киото для любования сакурой.",
  "system_instruction": "Ты профессиональный планировщик путешествий с дружелюбным и остроумным тоном.",
  "stream": false
}
```

#### Способы аутентификации (один из трёх)
* Стандартный заголовок: `Authorization: Bearer sk-your_token`
* Заголовок Google: `X-Goog-Api-Key: sk-your_token`
* Параметр строки запроса URL: `?key=sk-your_token`