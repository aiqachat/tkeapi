# Video PixVerse V7

El modelo de video PixVerse V7 (`pixverse-v7-jm`) admite texto a video, imagen a video desde primer fotograma y referencia multimodal (imagen / video / audio) mediante el protocolo asíncrono compatible con OpenAI.

- **Compatible con OpenAI**: Enviar mediante `POST /v1/video/generations`, consultar mediante `GET /v1/video/generations/{task_id}` (o `GET /v1/tasks/{task_id}`)

> [!NOTE]
> - **Valores predeterminados y rangos**: Predeterminado `resolution: "720p"` (`480p`, `720p`, `1080p`, `2k`; **no admite `4k`**), `ratio: "16:9"` (`16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3`; **no admite `adaptive`**) y `duration: 5` (`4`–`60` segundos enteros).
> - **Restricciones de modo y medios**: **No admite fotograma final (`last_frame`)**. El modo primer fotograma solo permite 1 imagen y no puede mezclarse con material de referencia. En `images`, 1 URL simple toma `first_frame` y 2+ URL simples o peticiones con `videos`/`audios` toman `reference_image` (para una sola imagen de referencia sin video ni audio, envía `{ "url": "...", "role": "reference_image" }` explícitamente). Total de archivos de referencia ≤ 40 (imágenes ≤ 30; videos ≤ 5 de 3–30 s cada uno y ≤ 30 s en total; audios ≤ 5 de 3–30 s cada uno y < 30 s en total; no se permite audio solo). Las URL públicas deben permitir descarga directa sin autenticación.
> - **Facturación y retención**: Se factura por `(duración de salida + duración total de videos de referencia) × tarifa de resolución` (primer fotograma, imágenes y audio de referencia sin costo). Al incluir `videos`, el objeto `usage` completado devuelve `input_video_duration`, `output_video_duration` y `duration` total. Los enlaces de resultado son válidos hasta 72 horas; descárgalos pronto.

---

## 1. Enviar tarea de generación de video (POST)

### A. Texto a video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Atardecer junto al mar, olas rompiendo contra las rocas, paneo lento lateral, iluminación cinematográfica",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Imagen a video (primer fotograma)
> Solo admite 1 imagen de primer fotograma y no puede combinarse con imágenes de referencia, videos o audio (no admite `last_frame`).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "El personaje se da la vuelta y camina hacia la cámara con luz natural de día",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. Referencia multimodal (Imagen + Video + Audio)
> El audio no puede enviarse solo; debe combinarse con `images` o `videos`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Usa el personaje de la imagen de referencia, sigue el movimiento de cámara del video de referencia y el ritmo del audio en una calle nocturna bajo la lluvia",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. Consultar resultado de la tarea (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Referencia de parámetros

| Parámetro | Tipo | Requerido | Predeterminado | Descripción |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Sí** | - | ID del modelo, p. ej. `pixverse-v7-jm` |
| `prompt` | `string` | **Sí** | - | Texto del prompt (hasta 20,000 caracteres) |
| `images` / `image_urls` | `array` | No | - | Primer fotograma (1) o imágenes de referencia (≤ 30, URL pública o Base64); 1 URL toma `first_frame`, 2+ o con `videos`/`audios` toma `reference_image`; especifica `role: "reference_image"` para una única imagen de referencia; no admite `last_frame` |
| `videos` | `array` | No | - | URL HTTP/HTTPS públicas de videos de referencia (≤ 5 clips, 3–30 s cada uno, ≤ 30 s total) |
| `audios` | `array` | No | - | URL HTTP/HTTPS públicas de audio de referencia (≤ 5 pistas, 3–30 s cada una, < 30 s total; requiere `images` o `videos`, sin costo) |
| `resolution` | `string` | No | `"720p"` | Resolución: `480p`, `720p`, `1080p`, `2k` (no admite `4k`) |
| `ratio` | `string` | No | `"16:9"` | Relación de aspecto: `16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3` (no admite `adaptive`) |
| `duration` | `integer` | No | `5` | Duración de salida en segundos enteros (`4`–`60`) |
| `callback_url` | `string` | No | - | URL webhook de finalización asíncrona (HTTPS accesible públicamente) |

---

## 4. Ejemplos de respuesta

**Envío**: `{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**Completado** (p. ej., 8 s de salida + 6 s de video de referencia):
```json
{
  "id": "vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b",
  "object": "video.generation",
  "status": "completed",
  "created": 1783819200,
  "data": [{ "url": "https://example.com/output/pixverse_v7.mp4" }],
  "usage": {
    "SR": 720,
    "ratio": "9:16",
    "input_video_duration": 6,
    "output_video_duration": 8,
    "duration": 14
  }
}
```

Las consultas asíncronas pueden devolver `"status": "failed"` incluso con HTTP 200; consulta [Códigos de error frecuentes del gateway y solución de problemas]({{error_codes_href}}).