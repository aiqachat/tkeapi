# Video HappyWan

Los modelos todo en uno de Alibaba Bailian `happywan` (estándar) y `happywan-prime` (rápido) soportan `480P`–`1080P`, hasta `45s` con audio, texto a video, fotogramas clave, referencia multimodal, edición y extensión. Ref. oficial: [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference).

- **Compatible con OpenAI (recomendado)**: Enviar `POST /v1/video/generations`; consultar `GET /v1/video/generations/{task_id}` (o `/v1/tasks/{task_id}`)
- **Passthrough nativo Bailian**: Enviar `POST /api/v1/services/aigc/video-generation/video-synthesis` (cabecera `X-DashScope-Async: enable`); consultar `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **Valores por defecto y límites**: `1080P`, `duration: -1` (adaptativo o `2`–`45`), `ratio: "adaptive"`, `audio: true` (mismo precio con/sin audio), `output_format: "mp4"`; límites: imágenes ≤ 50, videos ≤ 10, audios ≤ 10.
> - **Exclusión y mapeo de imagen única**: Fotogramas inicial/final (`first_frame` / `last_frame`) y referencias (`reference_*`) no se mezclan. Con videos/audios o `reference_task_type` (`reference` / `edit` / `extend`), una imagen única pasa a `reference_image`.

---

## 1. Integración compatible con OpenAI (POST)

### A. Texto a video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Un gatito corriendo sobre un tejado iluminado por la luna con luces de neón a lo lejos, plano cinematográfico",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. Fotogramas inicial/final (con último fotograma)
> 1 URL = `first_frame`, 2+ URLs = `reference_image`; especifica `role` para fotogramas inicial/final.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Cámara avanza desde un campo de flores hacia un atardecer dorado sobre nubes de montaña",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. Referencia multimodal (Imagen + Video + Audio)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Usa movimiento del video 1 con personaje de imagen 1 y escena de imagen 2, sincronizado con audio 1",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. Edición y extensión de video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Transforma el video 1 en stop-motion de plastilina conservando movimiento y audio original",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **Extensión**: cambia `reference_task_type` a `"extend"`, mantén `ratio: "adaptive"` y envía solo `videos`.

---

## 2. Consultar resultado (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Referencia de parámetros

| Parámetro | Tipo | Requerido | Predet. | Descripción |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Sí** | - | `happywan` (estándar) o `happywan-prime` (rápido) |
| `prompt` | `string` | No | - | Texto descriptivo (obligatorio sin `media`) |
| `images` / `image_urls` | `array` | No | - | URL o `{url, role}` (≤ 50; 1 URL = `first_frame`, 2+ = `reference_image`) |
| `videos` / `audios` | `array` | No | - | URLs de video / audio de referencia (≤ 10 c/u; `reference_video` / `reference_audio`) |
| `reference_task_type` | `string` | No | `"auto"` | `auto`, `reference`, `edit` (`duration=-1`, `ratio="adaptive"`), `extend` (`ratio="adaptive"`, solo `videos`) |
| `resolution` / `size` | `string` | No | `"1080P"` | `480P`, `720P`, `1080P` |
| `ratio` | `string` | No | `"adaptive"` | `adaptive`, `16:9`, `9:16`, `4:3`, `3:4`, `1:1`, `21:9` |
| `duration` | `integer` | No | `-1` | `-1` (adaptativo) o entero `2`–`45` s |
| `audio` / `generate_audio` | `boolean` | No | `true` | `true` generar audio / `false` sin audio (mismo precio) |
| `output_format` | `string` | No | `"mp4"` | `mp4` o `mov` |
| `return_last_frame` | `boolean` | No | `false` | `true` devolver URL JPEG del último fotograma / `false` no devolver |
| `watermark` / `seed` | `bool/int` | No | `false/-` | `watermark`: `true` con marca de agua / `false` sin ella; `seed`: entero de semilla aleatoria |

---

## 4. Passthrough nativo Bailian (Migración SDK)

Clientes DashScope SDK: **solo cambien Base URL a `https://{{domain}}`** con su token (consulta en `GET /api/v1/tasks/{task_id}`):

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "Escena de baile urbano con personaje de imagen 1 y movimiento del video 1",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. Ejemplos de respuesta

**Envío**: `{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**Completado**:
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

Las consultas asíncronas pueden devolver `"status": "failed"` incluso con HTTP 200; consulta [Códigos de error frecuentes del gateway y solución de problemas]({{error_codes_href}}).
