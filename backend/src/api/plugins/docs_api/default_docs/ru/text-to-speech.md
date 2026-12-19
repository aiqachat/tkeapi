# API синтеза речи (Text-to-Speech)

OpenAI-совместимая конечная точка синтеза речи: `POST /v1/audio/speech`.

### 1. Синтез речи
* **Путь**: `/v1/audio/speech`
* **Метод**: `POST`
* **Аутентификация**: `Authorization: Bearer sk-your_token`

#### Параметры запроса
| Параметр | Тип | Обязательно | Описание |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Да | Имя модели TTS, например `tts-1`, `tts-1-hd`, `gpt-4o-mini-tts` (также поддерживаются интегрированные аудиомодели других провайдеров) |
| `input` | `string` | Да | Текст для озвучивания; максимальная длина зависит от спецификации модели |
| `voice` | `string` | Да | Идентификатор голоса: стандартные голоса OpenAI (`alloy`, `echo`, `fable`, `onyx`, `nova`, `shimmer`, `ash`, `coral`, `sage`) либо ID голоса соответствующего провайдера |
| `response_format` | `string` | Нет | Формат выходного аудио: `mp3` (по умолчанию), `opus`, `aac`, `flac`, `wav`, `pcm` |
| `speed` | `number` | Нет | Скорость речи (стандартный диапазон OpenAI `0.25`–`4.0`, по умолчанию `1.0`) |
| `instructions` | `string` | Нет | Необязательно: инструкции стиля и интонации на естественном языке (для поддерживаемых моделей, например `gpt-4o-mini-tts`) |

#### Пример вызова
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -o output.mp3 \
  -d '{
    "model": "tts-1",
    "input": "Здравствуйте, добро пожаловать в единый сервис синтеза речи.",
    "voice": "alloy",
    "response_format": "mp3",
    "speed": 1.0
  }'
```

> [!NOTE]
> Конечная точка возвращает необработанный бинарный аудиопоток (`Content-Type`: `audio/mpeg` или соответствующий MIME-тип), который можно сразу сохранить в аудиофайл.

> [!TIP]
> Примеры и параметры аудиомоделей Doubao (`doubao-seed-audio-1-5-261128`, `doubao-seed-tts-3.0`, `seed-tts-2.0`, `seed-audio-1.0`) — в **[Doubao Audio & TTS]({{doc:volc-audio}})**.
> Примеры и параметры аудиомоделей Qwen (`qwen-audio-3.1-tts-flash`, `plus`, `next`) — в **[Аудио и TTS Qwen]({{doc:qwen-audio}})**.
