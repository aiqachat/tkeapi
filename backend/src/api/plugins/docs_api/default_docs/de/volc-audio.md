# Doubao Audio & TTS

Unterstützt OpenAI-kompatible (Binär-Audio) und native Volcengine-Routen (JSONL/SSE/JSON). [Audio-1.5-Doku](https://docs.volcengine.com/docs/ark/generate-audio-api?lang=zh) · [Doku 3.0](https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh) · [Doku 2.0](https://www.volcengine.com/docs/6561/1598757)

## Modell- & Routenübersicht

| Modell | Funktionen | OpenAI (Binär) | Nativ Volcengine | Stimmen / Format / Tempo | Abrechnung |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `doubao-seed-audio-1-5-261128` (Empf. Audio-Gen) | ≤6 Min. Generierung, Audio/Bild/Video-Ref, Stem-Trennung (≤6 Spuren), 30-Sprachen-Dubbing | `POST /v1/audio/speech` | `POST /api/v3/contents/generations` (JSON) | 2.0 `speaker://` (≤6); `wav`/`mp3`/`pcm`/`ogg_opus`; `-50`–`100` | `usage.duration_ms` (4 Aufgabentarife/Min.) |
| `doubao-seed-tts-3.0` (Empf.) | 100+ Sprachen/Dialekte, Emotions-Tags, `instructions`, Zeitstempel | `POST /v1/audio/speech` | `POST /api/v3/text-to-speech/{voice_id}/streaming` (JSONL) | **Nur 3.0**; `mp3`/`ogg_opus`/`pcm`; `0.5`–`2.0` | Eingabezeichen (Han=2, sonst=1) |
| `seed-tts-2.0` | Klassisches TTS, SSE/Chunked, `mix_speaker` | `POST /v1/audio/speech` | `POST /api/v3/tts/unidirectional/sse` (SSE)<br>`POST /api/v3/tts/unidirectional` (Chunked) | 2.0-Stimmen; `mp3`/`wav`/`pcm`/`ogg_opus`; `-50`–`100` | Upstream `usage.text_words` |
| `seed-audio-1.0` | Dialoge/SFX/Ambient (≤120s), Bild-/Audio-Ref | `POST /v1/audio/speech` | `POST /api/v3/tts/create` (JSON) | Opt. 2.0-`speaker` (`@音频N` Pflicht); gleich | Upstream `original_duration` Sek. |

> [!TIP]
> `POST /v1/audio/speech` liefert sofort abspielbares Audio; `/api/v3/...` für Volcengine-SDKs, `alignment` oder Roh-JSON. Auth: `Authorization: Bearer sk-...` oder `X-Api-Key: sk-...` (2.0 nativ bevorzugt `X-Api-Key`).

---

## 1. Audio-Generierung 1.5 (`doubao-seed-audio-1-5-261128`)

Synchroner Volcengine-Ark-Endpunkt für **Text-zu-Audio, multimodale Referenz (Audio/Bild/Video), Stem-Trennung (≤6 Spuren) und Video-Synchronisation (30 Sprachen)** (bis 6 Min., 10.000 Zeichen).

### OpenAI-kompatibler Schnellaufruf (`POST /v1/audio/speech`)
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
* `voice` ergänzt automatisch `speaker://`; unterstützt flach `image_url` (≤1), `audio_urls` (≤6), `video_url` (≤1), `watermark` (`true` mit Wasserzeichen / `false` ohne, Standard `false`). Standard `wav` / `44100` Hz (`40000` entfernt; `ogg_opus` nur `48000`).

### Volcengine-Ark-Nativ (`POST /api/v3/contents/generations`)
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
* Abrechnung nach `usage.duration_ms` (auf ganze Sekunden aufgerundet, pro Minute; `speech_rate` ohne Einfluss; 0 bei Fehler): Text/Ref ohne Video `1.00`, Video-Ref `6.00`, Video-Dubbing `4.00`, Stem-Trennung `0.35` CNY/Min. URLs 24h gültig.

---

## 2. Doubao Seed TTS 3.0 (`doubao-seed-tts-3.0`)

### OpenAI-kompatibel (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "doubao-seed-tts-3.0",
    "input": "Hallo, willkommen bei Doubao Seed TTS 3.0.",
    "voice": "multi_female_tuanzi_v3_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 1.0,
    "instructions": "sanft und natürlich"
  }'
```
* Hinweis: `wav`→`mp3`, `pcm` ohne `bit_rate`, `instructions` String/Array; `output_format`/`voice_settings`-Felder sowie `session_id`/`pronunciation_dictionary`/`watermark`/`text_normalization`/`enable_markdown_filter`/`silence_duration` flach nutzbar.

### Nativ (`POST /api/v3/text-to-speech/{voice_id}/streaming`)
```bash
curl -X POST https://{{domain}}/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "text": "Hallo, willkommen bei Doubao Seed TTS 3.0.",
    "model_id": "doubao-seed-tts-3.0",
    "language_code": "auto",
    "output_format": { "format": "mp3", "sample_rate": 24000, "bit_rate": 64000 },
    "voice_settings": { "speed": 1.0, "volume": 1.0, "pitch": 0, "instructions": ["sanft und natürlich"] },
    "enable_subtitle": true
  }'
```
* Reicht JSONL-Events (`ready`/`audio` Base64/`alignment`/`final`) durch; `{"event":"error",...}` im Stream wird automatisch zu 0 Kosten erstattet.

| Parameter | Pflicht | Beschreibung |
| :--- | :--- | :--- |
| `voice_id` (Pfad)/`voice` | **Ja** | 3.0-Stimme oder Klon-ID (1.0/2.0 nicht unterstützt) |
| `text` / `input` | **Ja*** | Text (≤10.000 Zeichen, Emotions-Tags); nativ exklusiv zu `ssml` |
| `ssml` | Nein | SSML auf nativer Route (exklusiv zu `text`) |
| `model_id` / `model` | Nein* | Pflicht auf `/v1/audio/speech` (`doubao-seed-tts-3.0`); nativ optional (gleicher Standard) |
| `language_code` | Nein | Sprache/Dialekt, Standard `auto` (z. B. `zh-CN-x-sichuan`) |
| `output_format` | Nein | `format` (`mp3`/`ogg_opus`/`pcm`), `sample_rate` (`48000` bei `ogg_opus`, sonst `24000`), `bit_rate` (`64000`/`160000`) |
| `voice_settings` | Nein | `speed`/`volume` (`0.5`–`2.0`), `pitch` (`-12`–`12`), `instructions` (Array), `similarity_boost`, `dialect_boost` |
| `enable_subtitle` | Nein | `true` `alignment`-Zeitstempel ausgeben / `false` nicht ausgeben (Standard `false`, nur nativ JSONL) |

> [!NOTE]
> **3.0-Zeichenzählung**: Han/Kanji = **2**, sonst = **1**. Beispiel: `你好，world!` = **11**, `日本のアニメ` = **8**.

---

## 3. Doubao TTS 2.0 (`seed-tts-2.0`)

### OpenAI-kompatibel (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "seed-tts-2.0",
    "input": "Hallo, willkommen bei Doubao TTS 2.0.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 0
  }'
```
* `speed` entspricht `audio_params.speech_rate` (`-50`–`100`, `0` normal, `100`=2x, `-50`=0.5x); `mix_speaker` unterstützt.

### Nativ (`SSE` / `Chunked`)
* **Pfade**: `POST /api/v3/tts/unidirectional/sse` (SSE) oder `/api/v3/tts/unidirectional` (Chunked); Modell über `X-Api-Resource-Id` oder `model`.
```bash
curl -X POST https://{{domain}}/api/v3/tts/unidirectional/sse \
  -H "X-Api-Key: sk-your_token" \
  -H "X-Api-Resource-Id: seed-tts-2.0" \
  -H "Content-Type: application/json" \
  -d '{
    "user": { "uid": "demo_user" },
    "req_params": {
      "text": "Hallo, willkommen bei Doubao TTS 2.0.",
      "speaker": "zh_female_vv_uranus_bigtts",
      "audio_params": { "format": "mp3", "sample_rate": 24000, "speech_rate": 0 }
    }
  }'
```
* Reicht native JSON-Frames durch (`code: 0/3000` Base64 `data`, `code: 20000000` Ende mit `usage.text_words`).

---

## 4. Audio-Generierung 1.0 (`seed-audio-1.0`)

Dialoge, Soundeffekte oder Umgebungsgeräusche (≤120s), Abrechnung nach `original_duration`-Sekunden (unabhängig von `speech_rate`).

### OpenAI-kompatibel (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.mp3 \
  -d '{
    "model": "seed-audio-1.0",
    "input": "Sprecherin A (sanft) 声音@音频1\nIm Mitternachtsregen flüstert A: Endlich da.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 44100,
    "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0
  }'
```
* Hinweis: `voice` optional; `image_url` (≤1) oder `audio_urls` (≤3), Bild exklusiv zu Stimme/Audio (`400`).

### Nativ (`POST /api/v3/tts/create`)
```bash
curl -X POST https://{{domain}}/api/v3/tts/create \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "seed-audio-1.0",
    "text_prompt": "Sprecherin A (sanft) 声音@音频1\nIm Mitternachtsregen flüstert A: Endlich da.",
    "references": [{ "speaker": "zh_female_vv_uranus_bigtts" }],
    "audio_config": { "format": "mp3", "sample_rate": 44100, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
  }'
```

| Parameter | Pflicht | Beschreibung |
| :--- | :--- | :--- |
| `model` | **Ja** | `seed-audio-1.0` (oder Header `X-Api-Resource-Id`) |
| `text_prompt` | **Ja** | Prompt (≤3000 Zeichen); **alle `speaker`/Audio-Refs in `references` der Reihe nach als `@音频1`–`@音频3` zitieren** |
| `references` | Nein | `{"speaker":"..."}`, `{"image_url":"..."}` (`image_bytes`, ≤1), `{"audio_url":"..."}` (`audio_data`, ≤3); **Bild exklusiv zu `speaker`/Audio** (`400`) |
| `audio_config` | Nein | `format` (`mp3`/`wav`/`pcm`/`ogg_opus`), `sample_rate` (`48000` `ogg_opus`, `40000` `wav`/`pcm`, `44100` `mp3`), `speech_rate`/`loudness_rate` (`-50`–`100`), `pitch_rate` (`-12`–`12`) |

* Reicht Roh-JSON durch (`audio` Base64 und/oder temp. `url`, `original_duration`, `duration`).

### Hinweis: `references` mit `@音频N` binden (Mehrsprecher)
`speaker`/Audio ohne `@音频N` führt zu `55001309: audio generate internal error`; 1:1 in Array-Reihenfolge zitieren:
```json
{
  "model": "seed-audio-1.0",
  "text_prompt": "Sprecher A (tiefe Männerstimme) 声音@音频1, Sprecher B (leicht raue Männerstimme) 声音@音频2\nTelefon vibriert bei Regen. A fragt: \"Entwurf bestätigt?\" B antwortet: \"Geprüft und bereit.\" Leichte Schritte.",
  "references": [{ "speaker": "zh_male_example_speaker_1" }, { "speaker": "zh_male_example_speaker_2" }],
  "audio_config": { "format": "mp3", "sample_rate": 48000, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
}
```

---

## 5. Stimmen-Kurzübersicht

3.0- und 1.0/2.0-Stimmen sind inkompatibel (Klon-IDs unterstützt). Alle Stimmen unten durchsuchen, kopieren und anhören.

| Modell | Beliebte Stimmen |
| :--- | :--- |
| **TTS 3.0 (ZH)** | Tuanzi `multi_female_tuanzi_v3_uranus_bigtts` · Xiaotian `multi_male_taocheng_v3_uranus_bigtts` · Yunzhou `multi_male_m191_v3_uranus_bigtts` |
| **TTS 3.0 (Dialekt/EN)** | Kantonesisch `multi_male_cantonesemalevoicedb_3_v3_uranus_bigtts` · Sichuan `multi_female_sichuandialectfemalevoicedb_3_v3_uranus_bigtts` · Jamie `multi_male_jamie_v3_uranus_bigtts` |
| **TTS 2.0 / Audio 1.0 / 1.5** | Vivi `zh_female_vv_uranus_bigtts` · Xiaohe `zh_female_xiaohe_uranus_bigtts` · Ahu `zh_male_wennuanahu_uranus_bigtts` · Xiaoming `zh_male_jieshuoxiaoming_uranus_bigtts` |
