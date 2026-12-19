# Audio y TTS Qwen

Endpoints compatibles con OpenAI (audio binario) y nativos de Alibaba DashScope (JSON completo). [Documentación oficial](https://help.aliyun.com/zh/model-studio/qwen-tts)

## Referencia rápida de modelos y rutas

| Modelo | Capacidades | Compatible OpenAI (Binario) | Nativo DashScope (JSON) | Especificaciones | Facturación |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `qwen-audio-3.1-tts-flash` | TTS rápido, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Voces 3.1; `mp3`/`wav`/`pcm`; `16000`/`24000`/`48000` | Tokens entrada/salida |
| `qwen-audio-3.1-tts-plus` | TTS expresivo, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Igual arriba | Caracteres (no ASCII=2, ASCII=1) |
| `qwen-audio-3.1-tts-next` | Generación de audio (diálogos/SFX/ambiente estéreo/≤3 ref.) | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Sin voz fija; `wav`/`mp3`/`pcm`; `24000`/`48000`; 1/2ch | Tokens entrada/salida |

> [!TIP]
> Audio binario directo: `POST /v1/audio/speech`; JSON nativo (`request_id`/`output.audio`/`usage`) o SDK DashScope: `/api/v1/services/audio/tts/SpeechSynthesizer`. Auth: `Authorization: Bearer sk-your_token`.

---

## 1. Síntesis de voz 3.1 (`qwen-audio-3.1-tts-flash` / `plus`)

### Compatible OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": "Hola, bienvenido a Qwen TTS 3.1.",
    "voice": "longanhuan_v3.1",
    "response_format": "mp3",
    "sample_rate": 24000,
    "instructions": "Tono cálido y natural, ritmo moderado"
  }'
```
* Cambia a `qwen-audio-3.1-tts-plus` para mayor expresividad; sin `voice` o con voces OpenAI/Doubao usa `longanhuan_v3.1`; predeterminado `mp3`/`24000`.

### Nativo DashScope (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": { "text": "Hola, bienvenido a Qwen TTS 3.1.", "voice": "longanhuan_v3.1", "format": "mp3", "sample_rate": 24000, "instructions": "Tono cálido y natural, ritmo moderado" }
  }'
```
* Devuelve JSON nativo (`request_id`, `output.audio.url`/`data`, `usage`); `plus` prioriza `usage.characters` (no ASCII=**2**, ASCII=**1**).

---

## 2. Generación de audio (`qwen-audio-3.1-tts-next`)

Genera diálogos multi-hablante, ambiente estéreo y efectos (≤3 audios de referencia opcionales).

### Compatible OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": "Café bajo la lluvia, @voice1 dice con calidez: Cuánto tiempo. Entra un piano suave.",
    "audio_urls": ["https://example.com/voice.wav"],
    "response_format": "wav",
    "sample_rate": 48000,
    "channels": 2
  }'
```
* `audio_urls` opcional (≤3); predeterminado `wav`/`48000`/`channels: 2` (estéreo, `1` mono opcional).

### Nativo DashScope (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": {
      "text_prompt": "Calle lluviosa, @voice1 pregunta calmo: ¿Plan confirmado? @voice2 sonríe: Revisado, lanzamos mañana.",
      "references": [{ "audio_url": "https://example.com/a.wav" }, { "audio_url": "https://example.com/b.wav" }],
      "format": "wav", "sample_rate": 48000, "channels": 2
    }
  }'
```
* Convierte automáticamente `@音频1`–`@音频3` a `@voice1`–`@voice3` y antepone `@voiceN` si faltan menciones con audios de referencia.

---

## 3. Referencia rápida de voces

Solo para `flash`/`plus` (`next` guiado por prompt o `references`). El catálogo inferior abre **Qwen 3.1** por defecto (búsqueda, copia, preescucha).

| Categoría | Voces populares (clic para copiar) |
| :--- | :--- |
| **Chino femenino** | Longanhuan `longanhuan_v3.1` · Longanqian `longanqian_v3.1` · Longanlingxin `longanlingxin_v3.1` · Longanfengyue `longanfengyue_v3.1` · Longanyun `longanyun_v3.1` |
| **Chino masculino** | Xunanchuan `xunanchuan_v3.1` · Longanran `longanran_v3.1` · Longanyang `longanyang_v3.1` |
| **Inglés / Multilingüe** | Beth `beth_v3.1` · Betty `betty_v3.1` · Cally `cally_v3.1` |
