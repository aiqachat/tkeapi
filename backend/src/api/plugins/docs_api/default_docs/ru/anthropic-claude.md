# Руководство по нативному API Anthropic Claude

Путь, совместимый с Anthropic Messages. Можно отправлять нативные запросы Claude (например, `claude-3-5-sonnet-20241022`). [Официальная документация Messages API](https://docs.anthropic.com/en/api/messages)

### 1. Диалоговая генерация сообщений (Messages API)
* **Путь запроса**: `/v1/messages`
* **Метод запроса**: `POST`

#### Основные параметры запроса
* **model** (string, обязательный)
  Указывает имя модели Claude, например `claude-3-5-sonnet-20241022`.
* **messages** (array, обязательный)
  Массив истории сообщений диалога со структурой вида `[{"role": "user", "content": "Привет"}]`.
* **max_tokens** (integer, обязательный)
  Максимальное ограничение генерируемых токенов. Примечание: официальный протокол Anthropic требует обязательного указания этого параметра.
* **system** (string, необязательный)
  Системный промпт (System Prompt), используемый для задания роли и поведения модели.
* **stream** (boolean, необязательный)
  `true` потоковый вывод по частям (SSE) / `false` полный ответ сразу (по умолчанию `false`).
* **temperature** (number, необязательный)
  Температура сэмплирования в диапазоне от `0.0` до `1.0`.

#### Пример вызова (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Привет! Опиши свои ключевые особенности одним предложением."}
    ]
  }'
```

### 2. Способы аутентификации API
При вызове нативного API Claude шлюз поддерживает следующие два заголовка аутентификации:
1. **Единая аутентификация Bearer Token (рекомендуется)**:
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **Официальный заголовок Anthropic API Key**:
   ```http
   x-api-key: sk-your_token
   ```