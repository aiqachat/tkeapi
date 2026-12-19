# Qwen Audio & TTS

OpenAI-kompatible (Binär-Audio) und native Alibaba-DashScope-Endpunkte (JSON-Passthrough). [Offizielle Doku](https://help.aliyun.com/zh/model-studio/qwen-tts)

## Modell- & Routenübersicht

| Modell | Fähigkeiten | OpenAI-kompatibel (Binär) | DashScope Nativ (JSON) | Spezifikation | Abrechnung |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `qwen-audio-3.1-tts-flash` | Schnelles TTS, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | 3.1-Stimmen; `mp3`/`wav`/`pcm`; `16000`/`24000`/`48000` | Ein-/Ausgabe-Tokens |
| `qwen-audio-3.1-tts-plus` | Ausdrucksstarkes TTS, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Wie oben | Zeichen (Nicht-ASCII=2, ASCII=1) |
| `qwen-audio-3.1-tts-next` | Szenen-Audio (Dialoge/SFX/Stereo-Ambiente/≤3 Ref.-Audios) | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Keine feste Stimme; `wav`/`mp3`/`pcm`; `24000`/`48000`; 1/2ch | Ein-/Ausgabe-Tokens |

> [!TIP]
> Binär-Audio direkt: `POST /v1/audio/speech`; natives JSON (`request_id`/`output.audio`/`usage`) oder DashScope-SDK: `/api/v1/services/audio/tts/SpeechSynthesizer`. Auth: `Authorization: Bearer sk-your_token`.

---

## 1. Sprachsynthese 3.1 (`qwen-audio-3.1-tts-flash` / `plus`)

### OpenAI-kompatibel (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": "Hallo, willkommen bei Qwen TTS 3.1.",
    "voice": "longanhuan_v3.1",
    "response_format": "mp3",
    "sample_rate": 24000,
    "instructions": "Warm und natürlich, angenehmes Tempo"
  }'
```
* Für ausdrucksstarke Synthese `qwen-audio-3.1-tts-plus` nutzen; fehlende oder OpenAI/Doubao-Stimmen fallen auf `longanhuan_v3.1` zurück; Standard `mp3`/`24000`.

### DashScope Nativ (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": { "text": "Hallo, willkommen bei Qwen TTS 3.1.", "voice": "longanhuan_v3.1", "format": "mp3", "sample_rate": 24000, "instructions": "Warm und natürlich, angenehmes Tempo" }
  }'
```
* Gibt natives JSON zurück (`request_id`, `output.audio.url`/`data`, `usage`); `plus` nutzt bevorzugt `usage.characters` (Nicht-ASCII=**2**, ASCII=**1**).

---

## 2. Audiogenerierung (`qwen-audio-3.1-tts-next`)

Erzeugt Dialoge mit mehreren Sprechern, Stereo-Ambiente und Soundeffekte (≤3 optionale Referenzaudios).

### OpenAI-kompatibel (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": "Regnerisches Nachtcafé, @voice1 sagt warm: Lange nicht gesehen. Sanftes Klavier setzt ein.",
    "audio_urls": ["https://example.com/voice.wav"],
    "response_format": "wav",
    "sample_rate": 48000,
    "channels": 2
  }'
```
* `audio_urls` optional (≤3); Standard `wav`/`48000`/`channels: 2` (Stereo, `1` Mono möglich).

### DashScope Nativ (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": {
      "text_prompt": "Regenstraße, @voice1 fragt ruhig: Plan bestätigt? @voice2 lächelt: Geprüft, morgen geht es los.",
      "references": [{ "audio_url": "https://example.com/a.wav" }, { "audio_url": "https://example.com/b.wav" }],
      "format": "wav", "sample_rate": 48000, "channels": 2
    }
  }'
```
* Wandelt `@音频1`–`@音频3` automatisch in `@voice1`–`@voice3` um und ergänzt fehlende `@voiceN`-Tags bei übergebenen Referenzaudios.

---

## 3. Stimmenübersicht

Nur für `flash`/`plus` (`next` wird per Prompt oder `references` gesteuert). Katalog unten zeigt **Qwen 3.1** als Standard (Suche, Kopieren, Hörprobe).

| Kategorie | Beliebte Stimmen (Klick zum Kopieren) |
| :--- | :--- |
| **Chinesisch (weiblich)** | Longanhuan `longanhuan_v3.1` · Longanqian `longanqian_v3.1` · Longanlingxin `longanlingxin_v3.1` · Longanfengyue `longanfengyue_v3.1` · Longanyun `longanyun_v3.1` |
| **Chinesisch (männlich)** | Xunanchuan `xunanchuan_v3.1` · Longanran `longanran_v3.1` · Longanyang `longanyang_v3.1` |
| **Englisch / Mehrsprachig** | Beth `beth_v3.1` · Betty `betty_v3.1` · Cally `cally_v3.1` |
