# Audio y TTS Doubao

Admite rutas compatibles con OpenAI (audio binario) y nativas de Volcengine (JSONL/SSE/JSON). [Docs Audio 1.5](https://docs.volcengine.com/docs/ark/generate-audio-api?lang=zh) · [Docs 3.0](https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh) · [Docs 2.0](https://www.volcengine.com/docs/6561/1598757)

## Modelos y rutas

| Modelo | Capacidades | OpenAI (Binario) | Nativo Volcengine | Voces / Formato / Velocidad | Facturación |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `doubao-seed-audio-1-5-261128` (Rec. Audio Gen) | ≤6 min, ref. audio/imagen/video, separación de pistas (≤6), doblaje 30 idiomas | `POST /v1/audio/speech` | `POST /api/v3/contents/generations` (JSON) | 2.0 `speaker://` (≤6); `wav`/`mp3`/`pcm`/`ogg_opus`; `-50`–`100` | `usage.duration_ms` (4 tarifas/min) |
| `doubao-seed-tts-3.0` (Rec.) | 100+ idiomas/dialectos, emoción, `instructions`, marcas de tiempo | `POST /v1/audio/speech` | `POST /api/v3/text-to-speech/{voice_id}/streaming` (JSONL) | **Solo 3.0**; `mp3`/`ogg_opus`/`pcm`; `0.5`–`2.0` | Caracteres (Han=2, resto=1) |
| `seed-tts-2.0` | Multilingüe clásico, SSE/Chunked, `mix_speaker` | `POST /v1/audio/speech` | `POST /api/v3/tts/unidirectional/sse` (SSE)<br>`POST /api/v3/tts/unidirectional` (Chunked) | Voces 2.0; `mp3`/`wav`/`pcm`/`ogg_opus`; `-50`–`100` | `usage.text_words` |
| `seed-audio-1.0` | Diálogos/SFX/ambiente (≤120s), ref. imagen/audio | `POST /v1/audio/speech` | `POST /api/v3/tts/create` (JSON) | `speaker` 2.0 opc. (citar `@音频N`); igual | Segundos `original_duration` |

> [!TIP]
> Use `POST /v1/audio/speech` para audio binario directo; `/api/v3/...` para SDK Volcengine, `alignment` o JSON nativo. Auth: `Authorization: Bearer sk-...` o `X-Api-Key: sk-...` (`X-Api-Key` preferido en 2.0 nativo).

---

## 1. Generación de Audio 1.5 (`doubao-seed-audio-1-5-261128`)

Endpoint síncrono de Volcengine Ark para **texto a audio, referencia multimodal (audio/imagen/video), separación de pistas (≤6) y doblaje de video (30 idiomas)** (hasta 6 min, 10.000 caracteres).

### Llamada rápida compatible con OpenAI (`POST /v1/audio/speech`)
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
* `voice` antepone auto `speaker://`; admite en plano `image_url` (≤1), `audio_urls` (≤6), `video_url` (≤1), `watermark` (`true` con marca de agua / `false` sin ella, predet. `false`). Predet. `wav` / `44100` Hz (`40000` eliminado; `ogg_opus` solo `48000`).

### Volcengine Ark Nativo (`POST /api/v3/contents/generations`)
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
* Facturación por `usage.duration_ms` (redondeo hacia arriba por segundo a minutos; sin efecto de velocidad; 0 en error): Texto/Ref sin video `1.00`, Ref con video `6.00`, Doblaje `4.00`, Separación `0.35` CNY/min. URLs válidas 24h.

---

## 2. Doubao Seed TTS 3.0 (`doubao-seed-tts-3.0`)

### Compatible OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "doubao-seed-tts-3.0",
    "input": "Hola, bienvenido a Doubao Seed TTS 3.0.",
    "voice": "multi_female_tuanzi_v3_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 1.0,
    "instructions": "suave y natural"
  }'
```
* Notas compat: `wav`→`mp3`, `pcm` sin `bit_rate`, `instructions` cadena/arreglo; campos de `output_format`/`voice_settings` y `session_id`/`pronunciation_dictionary`/`watermark`/`text_normalization`/`enable_markdown_filter`/`silence_duration` se admiten en plano.

### Nativo (`POST /api/v3/text-to-speech/{voice_id}/streaming`)
```bash
curl -X POST https://{{domain}}/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "text": "Hola, bienvenido a Doubao Seed TTS 3.0.",
    "model_id": "doubao-seed-tts-3.0",
    "language_code": "auto",
    "output_format": { "format": "mp3", "sample_rate": 24000, "bit_rate": 64000 },
    "voice_settings": { "speed": 1.0, "volume": 1.0, "pitch": 0, "instructions": ["suave y natural"] },
    "enable_subtitle": true
  }'
```
* Reenvía flujo JSONL (`ready`/`audio` Base64/`alignment`/`final`); `{"event":"error",...}` reembolsa automáticamente a coste cero.

| Parámetro | Req. | Descripción |
| :--- | :--- | :--- |
| `voice_id` (ruta)/`voice` | **Sí** | ID voz 3.0 o clonada (1.0/2.0 no soportadas) |
| `text` / `input` | **Sí*** | Texto (≤10 000 car., emoción); excluyente con `ssml` en nativo |
| `ssml` | No | SSML en ruta nativa (excluyente con `text`) |
| `model_id` / `model` | No* | Requerido en `/v1/audio/speech` (`doubao-seed-tts-3.0`); opcional en nativo (mismo valor) |
| `language_code` | No | Idioma/dialecto, predet. `auto` (ej. `zh-CN-x-sichuan`) |
| `output_format` | No | `format` (`mp3`/`ogg_opus`/`pcm`), `sample_rate` (`48000` `ogg_opus`, predet. `24000`), `bit_rate` (`64000`/`160000`) |
| `voice_settings` | No | `speed`/`volume` (`0.5`–`2.0`), `pitch` (`-12`–`12`), `instructions` (arreglo), `similarity_boost`, `dialect_boost` |
| `enable_subtitle` | No | `true` emitir marcas de tiempo `alignment` / `false` no emitir (predet. `false`, solo JSONL nativo) |

> [!NOTE]
> **Conteo 3.0**: Han/Kanji = **2**, resto = **1**. Ej.: `你好，world!` = **11**, `日本のアニメ` = **8**.

---

## 3. Doubao TTS 2.0 (`seed-tts-2.0`)

### Compatible OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "seed-tts-2.0",
    "input": "Hola, bienvenido a Doubao TTS 2.0.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 0
  }'
```
* `speed` mapea a `audio_params.speech_rate` (`-50`–`100`, `0` normal, `100`=2x, `-50`=0.5x); `mix_speaker` soportado.

### Nativo (`SSE` / `Chunked`)
* **Rutas**: `POST /api/v3/tts/unidirectional/sse` (SSE) o `/api/v3/tts/unidirectional` (Chunked); modelo vía `X-Api-Resource-Id` o `model`.
```bash
curl -X POST https://{{domain}}/api/v3/tts/unidirectional/sse \
  -H "X-Api-Key: sk-your_token" \
  -H "X-Api-Resource-Id: seed-tts-2.0" \
  -H "Content-Type: application/json" \
  -d '{
    "user": { "uid": "demo_user" },
    "req_params": {
      "text": "Hola, bienvenido a Doubao TTS 2.0.",
      "speaker": "zh_female_vv_uranus_bigtts",
      "audio_params": { "format": "mp3", "sample_rate": 24000, "speech_rate": 0 }
    }
  }'
```
* Reenvía tramas JSON (`code: 0/3000` Base64 `data`, `code: 20000000` fin con `usage.text_words`).

---

## 4. Generación de Audio 1.0 (`seed-audio-1.0`)

Diálogos, SFX o ambiente (≤120s), facturado por segundos `original_duration` (independiente de `speech_rate`).

### Compatible OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.mp3 \
  -d '{
    "model": "seed-audio-1.0",
    "input": "Personaje A (voz suave) 声音@音频1\nBajo lluvia nocturna, A susurra: Por fin llegamos.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 44100,
    "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0
  }'
```
* Notas compat: `voice` opcional; `image_url` (≤1) o `audio_urls` (≤3), imagen excluyente con voz/audio (`400`).

### Nativo (`POST /api/v3/tts/create`)
```bash
curl -X POST https://{{domain}}/api/v3/tts/create \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "seed-audio-1.0",
    "text_prompt": "Personaje A (voz suave) 声音@音频1\nBajo lluvia nocturna, A susurra: Por fin llegamos.",
    "references": [{ "speaker": "zh_female_vv_uranus_bigtts" }],
    "audio_config": { "format": "mp3", "sample_rate": 44100, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
  }'
```

| Parámetro | Req. | Descripción |
| :--- | :--- | :--- |
| `model` | **Sí** | `seed-audio-1.0` (o encabezado `X-Api-Resource-Id`) |
| `text_prompt` | **Sí** | Prompt (≤3000 car.); **citar cada `speaker`/audio de `references` en orden como `@音频1`–`@音频3`** |
| `references` | No | `{"speaker":"..."}`, `{"image_url":"..."}` (`image_bytes`, ≤1), `{"audio_url":"..."}` (`audio_data`, ≤3); **imagen excluyente con `speaker`/audio** (`400`) |
| `audio_config` | No | `format` (`mp3`/`wav`/`pcm`/`ogg_opus`), `sample_rate` (`48000` `ogg_opus`, `40000` `wav`/`pcm`, `44100` `mp3`), `speech_rate`/`loudness_rate` (`-50`–`100`), `pitch_rate` (`-12`–`12`) |

* Reenvía JSON nativo (`audio` Base64 y/o `url` temporal, `original_duration`, `duration`).

### Atención: Vincular `references` con `@音频N` (Multi-locutor)
Enviar `speaker`/audio sin citar `@音频N` provoca `55001309: audio generate internal error`; cite 1 a 1 en orden:
```json
{
  "model": "seed-audio-1.0",
  "text_prompt": "Locutor A (hombre voz grave) 声音@音频1, Locutor B (hombre voz rasposa) 声音@音频2\nVibra un teléfono bajo lluvia suave. A pregunta: \"¿Confirmaste la propuesta?\" B responde: \"Listo para mañana.\" Pasos ligeros.",
  "references": [{ "speaker": "zh_male_example_speaker_1" }, { "speaker": "zh_male_example_speaker_2" }],
  "audio_config": { "format": "mp3", "sample_rate": 48000, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
}
```

---

## 5. Referencia rápida de voces

Voces 3.0 y 1.0/2.0 son incompatibles (admite IDs clonados). Busque, copie y escuche todas las voces abajo.

| Modelo | Voces populares |
| :--- | :--- |
| **TTS 3.0 (ZH)** | Tuanzi `multi_female_tuanzi_v3_uranus_bigtts` · Xiaotian `multi_male_taocheng_v3_uranus_bigtts` · Yunzhou `multi_male_m191_v3_uranus_bigtts` |
| **TTS 3.0 (Dialecto/EN)** | Cantonés `multi_male_cantonesemalevoicedb_3_v3_uranus_bigtts` · Sichuan `multi_female_sichuandialectfemalevoicedb_3_v3_uranus_bigtts` · Jamie `multi_male_jamie_v3_uranus_bigtts` |
| **TTS 2.0 / Audio 1.0 / 1.5** | Vivi `zh_female_vv_uranus_bigtts` · Xiaohe `zh_female_xiaohe_uranus_bigtts` · Ahu `zh_male_wennuanahu_uranus_bigtts` · Xiaoming `zh_male_jieshuoxiaoming_uranus_bigtts` |
