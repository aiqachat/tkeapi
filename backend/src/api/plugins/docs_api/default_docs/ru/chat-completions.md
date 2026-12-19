# Эндпоинты чата и ответов (Chat & Responses)

OpenAI-совместимый интерфейс чата. Подключайтесь по приведённым ниже примерам с вашим API-ключом платформы.

### 1. Интерфейс диалога чата (Chat Completions)
* **Путь**: `/v1/chat/completions`
* **Метод запроса**: `POST`

#### Основные параметры запроса
| Параметр | Тип | Обязательный | Описание |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Да | Имя целевой модели, например `gpt-4o`, `claude-3-5-sonnet-20241022`, `gemini-1.5-pro` |
| `messages` | `array` | Да | Массив истории сообщений диалога, например `[{"role": "user", "content": "Привет"}]` |
| `stream` | `boolean` | Нет | `true` потоковый вывод по частям (SSE) / `false` полный ответ сразу (по умолчанию `false`) |
| `temperature` | `number` | Нет | Температура сэмплирования (0~2): чем выше значение, тем выше случайность; рекомендуется `0.7` ~ `1.0` |
| `max_tokens` | `integer` | Нет | Максимальное ограничение количества токенов, генерируемых моделью |
| `tools` | `array` | Нет | Список инструментов (Function Calling), доступных модели для вызова |

#### Пример вызова из терминала (Curl)
```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "system", "content": "You are a helpful assistant."},
      {"role": "user", "content": "Пожалуйста, объясни, что такое квантовая запутанность."}
    ],
    "stream": false
  }'
```

### 2. Интерфейс Responses
* **Путь**: `/v1/responses`
* **Метод запроса**: `POST`

> [!NOTE]
> Если клиент уже использует формат тела запроса Responses, вызывайте `/v1/responses`. Биллинг, квоты и учёт логов расхода продолжают действовать.

#### Пример запроса
```json
{
  "model": "gpt-4o",
  "input": [
    {"role": "user", "content": "Содержимое сквозного запроса"}
  ],
  "stream": false
} 
```