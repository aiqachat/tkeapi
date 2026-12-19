# Аудио и TTS Doubao

Поддерживаются OpenAI-совместимые (бинарное аудио) и нативные маршруты Volcengine (JSONL/SSE/JSON). [Документация Audio 1.5](https://docs.volcengine.com/docs/ark/generate-audio-api?lang=zh) · [Док. 3.0](https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh) · [Док. 2.0](https://www.volcengine.com/docs/6561/1598757)

## Модели и маршруты

| Модель | Возможности | OpenAI (Бинарный) | Нативный Volcengine | Голоса / Формат / Скорость | Тарификация |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `doubao-seed-audio-1-5-261128` (Рек. Audio Gen) | ≤6 мин, аудио/фото/видео-реф, разделение дорожек (≤6), дубляж на 30 языков | `POST /v1/audio/speech` | `POST /api/v3/contents/generations` (JSON) | 2.0 `speaker://` (≤6); `wav`/`mp3`/`pcm`/`ogg_opus`; `-50`–`100` | `usage.duration_ms` (4 тарифа/мин) |
| `doubao-seed-tts-3.0` (Рек.) | 100+ языков/диалектов, эмоции, `instructions`, таймкоды | `POST /v1/audio/speech` | `POST /api/v3/text-to-speech/{voice_id}/streaming` (JSONL) | **Только 3.0**; `mp3`/`ogg_opus`/`pcm`; `0.5`–`2.0` | Символы (иероглиф=2, пр.=1) |
| `seed-tts-2.0` | Классический TTS, SSE/Chunked, `mix_speaker` | `POST /v1/audio/speech` | `POST /api/v3/tts/unidirectional/sse` (SSE)<br>`POST /api/v3/tts/unidirectional` (Chunked) | Голоса 2.0; `mp3`/`wav`/`pcm`/`ogg_opus`; `-50`–`100` | `usage.text_words` |
| `seed-audio-1.0` | Диалоги/SFX/фон (≤120с), референс фото/аудио | `POST /v1/audio/speech` | `POST /api/v3/tts/create` (JSON) | Опц. `speaker` 2.0 (`@音频N` обяз.); то же | Секунды `original_duration` |

> [!TIP]
> Для готового аудиофайла используйте `POST /v1/audio/speech`; для SDK Volcengine, таймкодов `alignment` или сырого JSON — `/api/v3/...`. Аутентификация: `Authorization: Bearer sk-...` или `X-Api-Key: sk-...` (для 2.0 нативного предпочтителен `X-Api-Key`).

---

## 1. Генерация аудио 1.5 (`doubao-seed-audio-1-5-261128`)

Синхронный эндпоинт Volcengine Ark для **текст-в-аудио, мультимодальной генерации (аудио/изображение/видео), разделения дорожек (≤6) и дубляжа видео (30 языков)** (до 6 мин, до 10 000 символов).

### Быстрый OpenAI-совместимый вызов (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "input": "Female narrator (@音频1): [0.5s:5.0s] Welcome to Doubao Seed Audio 1.5.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "wav",
    "sample_rate": 44100,
    "watermark": false
  }'
```
* `voice` auto-prefixes `speaker://`; flat `image_url` (≤1), `audio_urls` (≤6), `video_url` (≤1), `watermark` (`true` с водяным знаком / `false` без, по умолчанию `false`) supported. Default `wav` / `44100` Hz (`40000` removed; `ogg_opus` only `48000`).

### Volcengine Ark Native (`POST /api/v3/contents/generations`)
```bash
# Multimodal ref (reference_audio / reference_image / reference_video), Stem Separation (role: "separate_audio"), or Video Dubbing (role: "dubbing_video" + dubbing_config)
curl -X POST https://{{domain}}/api/v3/contents/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "content": [
      { "type": "text", "text": "Use @音频1 voice with gentle rain ambience: We finally arrived." },
      { "type": "audio_url", "audio_url": { "url": "speaker://zh_female_vv_uranus_bigtts" }, "role": "reference_audio" },
      { "type": "video_url", "video_url": { "url": "https://example.com/scene.mp4" }, "role": "reference_video" }
    ],
    "output_format": "wav",
    "audio_config": { "sample_rate": 44100 },
    "include": ["video_url", "subtitles.srt"]
  }'
```
* Тарификация по `usage.duration_ms` (округление вверх до целых секунд, в минутах; скорость не влияет; при ошибке 0): Текст/Реф без видео `1.00`, Видео-реф `6.00`, Дубляж `4.00`, Разделение `0.35` CNY/мин. URL действительны 24ч.

---

## 2. Doubao Seed TTS 3.0 (`doubao-seed-tts-3.0`)

### OpenAI-совместимый (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "doubao-seed-tts-3.0",
    "input": "Здравствуйте, добро пожаловать в Doubao Seed TTS 3.0.",
    "voice": "multi_female_tuanzi_v3_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 1.0,
    "instructions": "мягко и естественно"
  }'
```
* Прим.: `wav`→`mp3`, `pcm` без `bit_rate`, `instructions` строка/массив; поля `output_format`/`voice_settings` и `session_id`/`pronunciation_dictionary`/`watermark`/`text_normalization`/`enable_markdown_filter`/`silence_duration` передаются в корне.

### Нативный (`POST /api/v3/text-to-speech/{voice_id}/streaming`)
```bash
curl -X POST https://{{domain}}/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "text": "Здравствуйте, добро пожаловать в Doubao Seed TTS 3.0.",
    "model_id": "doubao-seed-tts-3.0",
    "language_code": "auto",
    "output_format": { "format": "mp3", "sample_rate": 24000, "bit_rate": 64000 },
    "voice_settings": { "speed": 1.0, "volume": 1.0, "pitch": 0, "instructions": ["мягко и естественно"] },
    "enable_subtitle": true
  }'
```
* Передаёт поток JSONL (`ready`/`audio` Base64/`alignment`/`final`); при `{"event":"error",...}` в потоке автовозврат 0 ₽.

| Параметр | Обяз. | Описание |
| :--- | :--- | :--- |
| `voice_id` (путь)/`voice` | **Да** | ID голоса 3.0 или клона (1.0/2.0 не поддерживаются) |
| `text` / `input` | **Да*** | Текст (≤10 000 симв., теги эмоций); на нативном взаимоисключим с `ssml` |
| `ssml` | Нет | SSML на нативном маршруте (взаимоисключим с `text`) |
| `model_id` / `model` | Нет* | Обязателен на `/v1/audio/speech` (`doubao-seed-tts-3.0`); на нативном опционален (то же по умолч.) |
| `language_code` | Нет | Язык/диалект, по умолч. `auto` (напр. `zh-CN-x-sichuan`) |
| `output_format` | Нет | `format` (`mp3`/`ogg_opus`/`pcm`), `sample_rate` (`48000` для `ogg_opus`, иначе `24000`), `bit_rate` (`64000`/`160000`) |
| `voice_settings` | Нет | `speed`/`volume` (`0.5`–`2.0`), `pitch` (`-12`–`12`), `instructions` (массив), `similarity_boost`, `dialect_boost` |
| `enable_subtitle` | Нет | `true` выводить таймкоды `alignment` / `false` не выводить (по умолч. `false`, только нативный JSONL) |

> [!NOTE]
> **Подсчёт 3.0**: иероглифы = **2**, прочее = **1**. Пример: `你好，world!` = **11**, `日本のアニメ` = **8**.

---

## 3. Doubao TTS 2.0 (`seed-tts-2.0`)

### OpenAI-совместимый (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "seed-tts-2.0",
    "input": "Здравствуйте, добро пожаловать в Doubao TTS 2.0.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 0
  }'
```
* `speed` передаётся в `audio_params.speech_rate` (`-50`–`100`, `0` норма, `100`=2x, `-50`=0.5x); поддерживается `mix_speaker`.

### Нативный (`SSE` / `Chunked`)
* **Пути**: `POST /api/v3/tts/unidirectional/sse` (SSE) или `/api/v3/tts/unidirectional` (Chunked); модель через `X-Api-Resource-Id` или `model`.
```bash
curl -X POST https://{{domain}}/api/v3/tts/unidirectional/sse \
  -H "X-Api-Key: sk-your_token" \
  -H "X-Api-Resource-Id: seed-tts-2.0" \
  -H "Content-Type: application/json" \
  -d '{
    "user": { "uid": "demo_user" },
    "req_params": {
      "text": "Здравствуйте, добро пожаловать в Doubao TTS 2.0.",
      "speaker": "zh_female_vv_uranus_bigtts",
      "audio_params": { "format": "mp3", "sample_rate": 24000, "speech_rate": 0 }
    }
  }'
```
* Передаёт нативные JSON-фреймы (`code: 0/3000` Base64 `data`, `code: 20000000` конец + `usage.text_words`).

---

## 4. Генерация аудио 1.0 (`seed-audio-1.0`)

Диалоги, эффекты или фон (≤120с), тарификация по секундам `original_duration` (не зависит от `speech_rate`).

### OpenAI-совместимый (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.mp3 \
  -d '{
    "model": "seed-audio-1.0",
    "input": "Персонаж А (мягкий женский) 声音@音频1\nПод ночной дождь А шепчет: Мы наконец на месте.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 44100,
    "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0
  }'
```
* Прим.: `voice` опционален; `image_url` (≤1) или `audio_urls` (≤3), фото несовместимо с голосом/аудио (`400`).

### Нативный (`POST /api/v3/tts/create`)
```bash
curl -X POST https://{{domain}}/api/v3/tts/create \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "seed-audio-1.0",
    "text_prompt": "Персонаж А (мягкий женский) 声音@音频1\nПод ночной дождь А шепчет: Мы наконец на месте.",
    "references": [{ "speaker": "zh_female_vv_uranus_bigtts" }],
    "audio_config": { "format": "mp3", "sample_rate": 44100, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
  }'
```

| Параметр | Обяз. | Описание |
| :--- | :--- | :--- |
| `model` | **Да** | `seed-audio-1.0` (или заголовок `X-Api-Resource-Id`) |
| `text_prompt` | **Да** | Промпт (≤3000 симв.); **все `speaker`/аудио из `references` указать по порядку как `@音频1`–`@音频3`** |
| `references` | Нет | `{"speaker":"..."}`, `{"image_url":"..."}` (`image_bytes`, ≤1), `{"audio_url":"..."}` (`audio_data`, ≤3); **фото несовместимо с `speaker`/аудио** (`400`) |
| `audio_config` | Нет | `format` (`mp3`/`wav`/`pcm`/`ogg_opus`), `sample_rate` (`48000` `ogg_opus`, `40000` `wav`/`pcm`, `44100` `mp3`), `speech_rate`/`loudness_rate` (`-50`–`100`), `pitch_rate` (`-12`–`12`) |

* Передаёт нативный JSON (`audio` Base64 и/или временный `url`, `original_duration`, `duration`).

### Важно: привязка `references` через `@音频N` (2 голоса)
Передача `speaker`/аудио без `@音频N` вызывает `55001309: audio generate internal error`; укажите 1-к-1 по порядку:
```json
{
  "model": "seed-audio-1.0",
  "text_prompt": "Спикер А (низкий мужской) 声音@音频1, Спикер Б (слегка хриплый мужской) 声音@音频2\nВибрация телефона под дождь. А: \"Предложение утверждено?\" Б: \"Всё готово на завтра.\" Тихие шаги.",
  "references": [{ "speaker": "zh_male_example_speaker_1" }, { "speaker": "zh_male_example_speaker_2" }],
  "audio_config": { "format": "mp3", "sample_rate": 48000, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
}
```

---

## 5. Краткий справочник голосов

Голоса 3.0 и 1.0/2.0 несовместимы (поддерживаются ID клонирования). Полный поиск, копирование и прослушивание — ниже.

| Модель | Популярные голоса |
| :--- | :--- |
| **TTS 3.0 (ZH)** | Tuanzi `multi_female_tuanzi_v3_uranus_bigtts` · Xiaotian `multi_male_taocheng_v3_uranus_bigtts` · Yunzhou `multi_male_m191_v3_uranus_bigtts` |
| **TTS 3.0 (Диалект/EN)** | Кантонский `multi_male_cantonesemalevoicedb_3_v3_uranus_bigtts` · Сычуань `multi_female_sichuandialectfemalevoicedb_3_v3_uranus_bigtts` · Jamie `multi_male_jamie_v3_uranus_bigtts` |
| **TTS 2.0 / Аудио 1.0 / 1.5** | Vivi `zh_female_vv_uranus_bigtts` · Xiaohe `zh_female_xiaohe_uranus_bigtts` · Ahu `zh_male_wennuanahu_uranus_bigtts` · Xiaoming `zh_male_jieshuoxiaoming_uranus_bigtts` |
