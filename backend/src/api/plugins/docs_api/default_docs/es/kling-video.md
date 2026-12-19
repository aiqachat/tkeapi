# Generación de video Kling

Compatible con OpenAI: `POST /v1/video/generations`. Rutas nativas (3.0 / 4.0 / 4.5 / Omni): `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}` (ver [Guía del protocolo nativo de Kling AI]({{doc:kling-ai}})).

* **Envío**: `POST /v1/video/generations` o rutas nativas `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}`
* **Consulta**: Rutas compatibles `GET /v1/video/generations/{task_id}` o `/v1/tasks/{task_id}`; ruta nativa `GET /tasks?task_ids=${task_id}`

---

## 1. Ejemplos de código para enviar tareas de generación de video (POST)

* **HTTP Method**: `POST`
* **Ruta de solicitud**: `https://{{domain}}/v1/video/generations`
* **Encabezado de autenticación**: `Authorization: Bearer sk-your_token`

### A. Texto a video clásico
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Noche lluviosa bajo luces de neón de una ciudad bulliciosa, un peatón con paraguas camina lentamente por calles encharcadas, estilo cinematográfico realista, luces y sombras moteadas",
    "negative_prompt": "imagen borrosa, baja calidad, extremidades distorsionadas, marca de agua",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Imagen a video clásico (control de fotograma inicial y final)
Pasa 2 URLs de imagen: la primera como fotograma inicial y la segunda como fotograma final, para generar una transición fluida entre ambas.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Transición fluida de la persona sonriendo en la primera imagen a la expresión de sorpresa en la segunda imagen, movimiento realista y natural",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### C. Referencia fusionada de múltiples imágenes (exclusivo de Kling-v3-omni)
`kling-v3-omni` admite referencia de múltiples imágenes. Usa objetos para especificar un `role` para cada imagen (como `first_frame`, `reference_image`).
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Tomando como referencia a la protagonista de la imagen 1 y la escena de la cafetería vintage de la imagen 2, genera una toma suave con grúa de cámara",
    "images": [
      {
        "url": "https://example.com/character.png",
        "role": "first_frame"
      },
      {
        "url": "https://example.com/coffee_shop.png",
        "role": "reference_image"
      }
    ],
    "duration": 5
  }'
```

### D. Generación multimodal mixta con referencia de imagen + referencia de video (exclusivo de Kling-v3-omni)
Puedes pasar simultáneamente imágenes y videos como referencia. Usa `role` (o su equivalente `type`) para especificar con mayor precisión el propósito de la imagen.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Usa a la persona de la imagen 1 como protagonista, replicando con precisión los movimientos de Tai Chi del video 2, movimiento fluido, estilo realista en alta definición",
    "images": [
      {
        "url": "https://example.com/my_character.png",
        "role": "reference_image"
      }
    ],
    "videos": [
      "https://example.com/taichi_motion.mp4"
    ],
    "duration": 5
  }'
```

### E. Kling 4.5 (`kling-4.5`)
Admite texto a video, fotograma inicial/final, borrador `480p` y escalado `1080p` (`4`–`45`s; no admite imágenes/videos/audio de referencia):

* **Texto / Fotograma inicial-final (`1080p`; omite `images` en texto; 1 imagen = inicial, 2 = inicial y final)**:
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "images": ["https://example.com/first.png", "https://example.com/last.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

* **Borrador `480p` y escalado `1080p`** (`resolution: "480p"` activa `draft: true` automáticamente, `draft: true` explícito sigue siendo compatible; envía `draft_id` o `draft_task_id` con `id` de tarea o `/tasks` `outputs[0].id` al escalar):
```bash
# 1) Generar borrador 480p (basta con resolution: "480p")
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in",
    "resolution": "480p",
    "ratio": "16:9",
    "duration": 5
  }'

# 2) Escalar borrador draft_id a 1080p (también admite draft_task_id)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "draft_id": "video_task_xyz789",
    "resolution": "1080p"
  }'
```

---

## 2. Sondeo para obtener resultados de tarea (GET)

* **Ruta de solicitud**: `/v1/video/generations/{task_id}` o `/v1/tasks/{task_id}`
* **Ejemplo de llamada**:
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Diccionario completo de parámetros

| Parámetro compatible con OpenAI | Tipo | Obligatorio | Predeterminado | Descripción y restricciones |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Sí** | - | Nombre del modelo de video, p. ej., `kling-v3-omni`, `kling-4.5`. |
| `prompt` | `string` | **Sí** | - | Descripción del movimiento en la escena, hasta 2,000 caracteres. |
| `negative_prompt` | `string` | No | - | Prompt negativo para evitar elementos visuales o defectos de calidad no deseados. |
| `images` / `image_urls` | `array` | No | - | Arreglo de URLs u objetos `{url, role/type}` (1 = inicial, 2 = inicial y final). v3 admite `first_frame` / `middle_frame` / `last_frame` / `refer_image`; `kling-4.5` solo inicial/final (sin imágenes de referencia). |
| `videos` | `array` | No | - | **(Exclusivo de v3-omni)** Arreglo de URLs u objetos de referencia de video. |
| `resolution` | `string` | No | `"720p"` | Resolución: v3 `"720p"`, `"1080p"`, `"4k"`; `kling-4.5` final `"1080p"`, `"480p"` activa automáticamente modo borrador. |
| `ratio` | `string` | No | `"16:9"` | Relación de aspecto: `"16:9"`, `"9:16"`, `"1:1"` (`kling-4.5` también admite `"21:9"`, `"4:3"`, `"3:4"`). |
| `duration` | `integer` | No | `5` | Duración (segundos enteros: v3 `3`–`15`, `kling-4.5` `4`–`45`). |
| `draft` | `boolean` | No | `false` | **(kling-4.5 opcional)** Se activa automáticamente con `"480p"`, `true` explícito sigue compatible; omitir al escalar. |
| `draft_id` / `draft_task_id` | `string` | No | - | **(kling-4.5)** ID del borrador para escalar a `1080p` (`draft_id` oficial, compatible `draft_task_id`; admite `id` o `/tasks` `outputs[0].id`; omitir `duration`, `ratio`, `draft`, `generate_audio`). |
| `generate_audio` | `boolean` | No | `false` | `true` generar efectos de sonido acordes / `false` sin audio. |
| `camera_control` | `object` | No | - | Control de movimiento de cámara. Puede incluir `pan`, `tilt`, `zoom`, `roll`, etc. |

---

## 4. Ejemplos de respuesta (200 OK)

* **Respuesta al enviar la tarea**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Respuesta al consultar resultado (completado)**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```
