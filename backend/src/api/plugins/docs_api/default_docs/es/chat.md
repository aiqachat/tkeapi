# Completado de chat (Chat)

Compatible con OpenAI: `POST /v1/chat/completions`. Acceso unificado a los principales modelos de lenguaje.

* **Ruta**: `https://{{domain}}/v1/chat/completions`
* **Autenticación**: `Authorization: Bearer sk-your_token_here`

Para entradas multimodales, cambia `content` de cadena a arreglo; consulta el `type` de cada parte en los ejemplos siguientes. El soporte de imágenes, audio o video depende del modelo seleccionado.

---

## 1. Solo texto

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "user", "content": "Hola, preséntate en una oración."}
    ],
    "stream": false
  }'
```

---

## 2. Multimodal: imagen + texto

`type: image_url`; `url` admite HTTP(S) o `data:image/...;base64,...`.

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "¿Qué hay en esta imagen? Explica brevemente." },
          {
            "type": "image_url",
            "image_url": { "url": "https://example.com/cat.jpg" }
          }
        ]
      }
    ]
  }'
```

Para múltiples imágenes, añade más partes `image_url`.

---

## 3. Multimodal: audio + texto

Dos formatos habituales (elige según la capacidad del modelo):

**A. Estilo OpenAI `input_audio` (base64)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o-audio-preview",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "¿Qué dice este audio? Resúmelo en español." },
          {
            "type": "input_audio",
            "input_audio": {
              "data": "<base64-audio>",
              "format": "wav"
            }
          }
        ]
      }
    ]
  }'
```

**B. Estilo URL `audio_url` (admitido por algunos canales)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-audio-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "Por favor, transcribe y resume este audio." },
          {
            "type": "audio_url",
            "audio_url": { "url": "https://example.com/sample.wav" }
          }
        ]
      }
    ]
  }'
```

> Para texto a voz (TTS), utiliza el endpoint dedicado `POST /v1/audio/speech`; no forma parte de la multimodalidad de `messages` del chat.

---

## 4. Multimodal: video + texto (modelos seleccionados)

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-video-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "Resume el contenido principal de este video." },
          {
            "type": "video_url",
            "video_url": { "url": "https://example.com/demo.mp4" }
          }
        ]
      }
    ]
  }'
```

---

## 5. Parámetros comunes

| Parámetro | Tipo | Obligatorio | Descripción |
| :--- | :--- | :--- | :--- |
| `model` | string | Sí | ID del modelo |
| `messages` | array | Sí | `content`: cadena o `[text / image_url / input_audio / audio_url / video_url]` |
| `stream` | boolean | No | `true` streaming (SSE) / `false` de una vez (predeterminado `false`) |
| `temperature` | number | No | 0~2 |
| `max_tokens` | integer | No | Longitud máxima de generación |

SDK: oficial `openai`, `base_url="https://{{domain}}/v1"`, y el Token de esta plataforma como `api_key`.
