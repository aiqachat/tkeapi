# Generación de video MiniMax

Compatible con OpenAI: `POST /v1/video/generations`. Ruta nativa: `/v2/video_generation`. [API de generación de video](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

MiniMax H3 admite generación de texto a video, imagen a video con fotograma inicial y final, y generación de video con referencia multimodal de imagen/video/audio. Ahora admite dos modos de invocación:

- Compatible con OpenAI: enviar mediante `POST /v1/video/generations` y consultar mediante `GET /v1/video/generations/{task_id}`
- Nativo oficial de MiniMax: enviar mediante `POST /v2/video_generation` y consultar mediante `GET /v2/query/video_generation/{task_id}`

> **Modos mutuamente excluyentes**: No se pueden mezclar la generación por fotograma inicial/final (`first_frame`/`last_frame`) y la generación por referencia (`reference_image`/`reference_video`/`reference_audio`).

---

## 1. Integración compatible con OpenAI (POST)

* **HTTP Method**: `POST`
* **Ruta de solicitud**: `https://{{domain}}/v1/video/generations`
* **Encabezado de autenticación**: `Authorization: Bearer sk-your_token`

### A. Texto a video

Para texto a video, `ratio` es obligatorio y no puede ser `adaptive`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Tráiler épico de ópera espacial: una capitana permanece sola frente a la ventana de observación mientras la flota salta al hiperespacio, el puente tiembla y la dejan atrás",
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Imagen a video (fotograma inicial / fotograma inicial y final)

1 imagen se interpreta por defecto como fotograma inicial; 2 imágenes como fotograma inicial y final. También puedes especificar explícitamente `role`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "La cámara se acerca al personaje del fondo mientras el vapor del tazón de ramen se vuelve más denso, movimiento fluido y natural",
    "images": [
      "https://example.com/first_frame.png",
      "https://example.com/last_frame.png"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

Ejemplo con rol explícito:

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "La persona se gira lentamente y sonríe mientras la cámara avanza suavemente",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "resolution": "768P",
    "duration": 6
  }'
```

### C. Generación de video con referencia de múltiples imágenes

Usa `role: "reference_image"` (o el campo equivalente `type`). En el modo de referencia no se pueden enviar fotogramas iniciales o finales.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Usando la apariencia del personaje de la imagen 1 y el escenario de la cafetería de la imagen 2, movimiento suave de grúa mientras el personaje lleva un café y toma asiento",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/cafe.png", "role": "reference_image" }
    ],
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Referencia multimodal de imagen + video + audio

Requiere al menos una imagen de referencia o un video de referencia; no se admite enviar solo audio.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "El personaje dice: Sigue el viento y vive el momento. El timbre sigue el audio de referencia y el movimiento sigue el video de referencia",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": [
      "https://example.com/motion_ref.mp4"
    ],
    "audios": [
      "https://example.com/voice_ref.mp3"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

---

## 2. Resultado de consulta compatible con OpenAI (GET)

* **Ruta de solicitud**: `/v1/video/generations/{task_id}` o `/v1/tasks/{task_id}`

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Ejemplos de rutas nativas oficiales de MiniMax

Las rutas nativas son ideales para clientes ya integrados con el SDK oficial o los cuerpos de solicitud de MiniMax: simplemente reemplaza la Base URL y la autenticación sin necesidad de reescribir al formato compatible con OpenAI.

### A. Envío nativo de tarea

* **Ruta de solicitud**: `/v2/video_generation`

```bash
curl -X POST https://{{domain}}/v2/video_generation \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "content": [
      { "type": "text", "text": "Noche lluviosa con neones urbanos, la cámara avanza lentamente mientras la persona se gira para mirar al lente" },
      { "type": "image_url", "image_url": { "url": "https://example.com/first_frame.png" }, "role": "first_frame" }
    ],
    "resolution": "2K",
    "duration": 5,
    "aigc_watermark": true
  }'
```

### B. Consulta nativa de tarea

* **Ruta de solicitud**: `/v2/query/video_generation/{task_id}`

```bash
curl -X GET https://{{domain}}/v2/query/video_generation/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 4. Diccionario completo de parámetros

| Parámetro | Tipo | Obligatorio | Valor predeterminado | Descripción y restricciones |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Sí** | - | Modelo de video; actualmente `MiniMax-H3` en el canal V2 (consulta el nombre real publicado en la plataforma). |
| `prompt` | `string` | Obligatorio en compatible con OpenAI | - | Descripción de texto. Se utiliza al llamar mediante la ruta compatible con OpenAI. |
| `images` / `image_urls` | `array` | No | - | URLs de imágenes u objetos `{url, role}`. Por defecto: 1 → `first_frame`, 2 → fotograma inicial y final, 3+ → `reference_image`. Roles admitidos: `first_frame`/`last_frame`/`reference_image` (`type` es equivalente). Máximo 9 imágenes de referencia. |
| `videos` | `array` | No | - | URLs u objetos de video de referencia; por defecto `role=reference_video`, hasta 3 clips de ~2–15 s cada uno, duración total ≤15 s. |
| `audios` | `array` | No | - | Audio de referencia; por defecto `role=reference_audio`, hasta 3 pistas; no puede usarse como única referencia. |
| `content` | `array` | Recomendado en ruta nativa | - | Arreglo multimodal; si coexiste con campos planos, prevalece `content`. Ideal para la ruta nativa oficial de MiniMax. |
| `resolution` | `string` | **Sí*** | - | `768P` o `2K`. |
| `duration` | `integer` | **Sí*** | - | Duración en segundos; opciones `4`–`15`. |
| `ratio` | `string` | Condicional | - | Obligatorio y distinto de `adaptive` en texto a video: `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`. En imagen a video lo determina la imagen de entrada (`adaptive`). Opcional en generación por referencia, por defecto `adaptive`. |
| `watermark` / `aigc_watermark` | `boolean` | No | `false` | `true` con marca de agua / `false` sin marca de agua (ambos campos equivalentes). |
| `callback_url` | `string` | No | - | URL de callback para notificaciones de estado de la tarea. |

\* Pasa `resolution` / `duration` de forma explícita.

---

## 5. Ejemplo de respuesta

* **Respuesta al enviar la tarea**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Respuesta al consultar resultado (completado)**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/minimax_h3.mp4"
    }
  ]
}
```
