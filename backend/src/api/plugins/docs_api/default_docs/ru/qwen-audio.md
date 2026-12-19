# Аудио и TTS Qwen

OpenAI-совместимый (бинарный аудиопоток) и нативный Alibaba DashScope (полный JSON). [Официальная документация](https://help.aliyun.com/zh/model-studio/qwen-tts)

## Справочник моделей и маршрутов

| Модель | Возможности | OpenAI-совместимый (Бинарный) | Нативный DashScope (JSON) | Параметры | Тарификация |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `qwen-audio-3.1-tts-flash` | Быстрый TTS, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Голоса 3.1; `mp3`/`wav`/`pcm`; `16000`/`24000`/`48000` | Вх./вых. токены |
| `qwen-audio-3.1-tts-plus` | Выразительный TTS, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | То же | Символы (не-ASCII=2, ASCII=1) |
| `qwen-audio-3.1-tts-next` | Генерация аудиосцен (диалоги/SFX/стерео/≤3 реф.) | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Без фикс. голоса; `wav`/`mp3`/`pcm`; `24000`/`48000`; 1/2 кан. | Вх./вых. токены |

> [!TIP]
> Прямой аудиофайл: `POST /v1/audio/speech`; нативный JSON (`request_id`/`output.audio`/`usage`) или DashScope SDK: `/api/v1/services/audio/tts/SpeechSynthesizer`. Авторизация: `Authorization: Bearer sk-your_token`.

---

## 1. Синтез речи 3.1 (`qwen-audio-3.1-tts-flash` / `plus`)

### OpenAI-совместимый (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": "Здравствуйте, добро пожаловать в Qwen TTS 3.1.",
    "voice": "longanhuan_v3.1",
    "response_format": "mp3",
    "sample_rate": 24000,
    "instructions": "Тёплый естественный тон, умеренный темп"
  }'
```
* Замените на `qwen-audio-3.1-tts-plus` для выразительной версии; без `voice` или с голосами OpenAI/Doubao подставляется `longanhuan_v3.1`; по умолчанию `mp3`/`24000`.

### Нативный DashScope (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": { "text": "Здравствуйте, добро пожаловать в Qwen TTS 3.1.", "voice": "longanhuan_v3.1", "format": "mp3", "sample_rate": 24000, "instructions": "Тёплый естественный тон, умеренный темп" }
  }'
```
* Передаёт нативный JSON (`request_id`, `output.audio.url`/`data`, `usage`); `plus` берёт `usage.characters` (не-ASCII=**2**, ASCII=**1**).

---

## 2. Генерация аудио (`qwen-audio-3.1-tts-next`)

Генерирует диалоги с несколькими дикторами, стерео-атмосферу и звуковые эффекты (≤3 референсных аудио).

### OpenAI-совместимый (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": "Дождливое ночное кафе, @voice1 тепло говорит: Давно не виделись. Звучит мягкое пианино.",
    "audio_urls": ["https://example.com/voice.wav"],
    "response_format": "wav",
    "sample_rate": 48000,
    "channels": 2
  }'
```
* `audio_urls` опционально (≤3); по умолчанию `wav`/`48000`/`channels: 2` (стерео, можно `1` моно).

### Нативный DashScope (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": {
      "text_prompt": "Дождливая улица, @voice1 спокойно спрашивает: План утверждён? @voice2 улыбается: Проверено, стартуем завтра.",
      "references": [{ "audio_url": "https://example.com/a.wav" }, { "audio_url": "https://example.com/b.wav" }],
      "format": "wav", "sample_rate": 48000, "channels": 2
    }
  }'
```
* Автоматически преобразует `@音频1`–`@音频3` в `@voice1`–`@voice3` и добавляет `@voiceN` в начало при передаче референсов без тегов.

---

## 3. Справочник голосов

Только для `flash`/`plus` (`next` управляется промптом или `references`). Каталог ниже открывает **Qwen 3.1** по умолчанию (поиск, копирование, прослушивание).

| Категория | Популярные голоса (нажмите для копирования) |
| :--- | :--- |
| **Китайский (жен.)** | Longanhuan `longanhuan_v3.1` · Longanqian `longanqian_v3.1` · Longanlingxin `longanlingxin_v3.1` · Longanfengyue `longanfengyue_v3.1` · Longanyun `longanyun_v3.1` |
| **Китайский (муж.)** | Xunanchuan `xunanchuan_v3.1` · Longanran `longanran_v3.1` · Longanyang `longanyang_v3.1` |
| **Английский / Мультияз.** | Beth `beth_v3.1` · Betty `betty_v3.1` · Cally `cally_v3.1` |
