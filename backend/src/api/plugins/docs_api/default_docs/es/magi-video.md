# Video MAGI-2

El modelo audiovisual `magi-2` de Sand.ai ofrece **salida 1080p, duraciones enteras de 4 a 30 s y audio sincronizado por defecto**, cubriendo texto a video, fotograma inicial/final y referencia multimodal (imágenes, videos, audio).

* **Compatible con OpenAI**: Crear `POST /v1/video/generations`, consultar `GET /v1/video/generations/{task_id}` (o `/v1/tasks/{task_id}`)
* **Nativo de Sand.ai**: Crear `POST /v2/generations`, consultar `GET /v2/generations/{id}`
* **Compatible con Ark**: Crear `POST /compatible/ark/api/v3/contents/generations/tasks`, consultar `GET /compatible/ark/api/v3/contents/generations/tasks/{id}` (ver **[MAGI-2 Nativo]({{doc:magi-native}})**)

> [!NOTE]
> * **Valores por defecto**: Resolución fija `1080p` (escalada por área de píxeles equivalente ≈ `1920×1080`); `duration` entera `4`–`30` s o `-1` adaptativo (por defecto `5`); `generate_audio` / `generateAudio` en `true` por defecto.
> * **URLs de medios**: Solo URLs `https://` públicas (≤ 10 imágenes, ≤ 5 videos ≤ 30 s total, ≤ 5 audios ≤ 30 s total).
> * **Fotogramas vs. Multi-imagen**: Pase 1 imagen o `role: "first_frame"` / `"last_frame"` en `images` para control de fotogramas; ≥ 2 URLs simples (o `role: "reference_image"`) activa referencia multi-imagen.
> * **No enviar `watermark`**: El protocolo oficial rechaza `watermark`; al finalizar se devuelven URLs directas sin autenticación.

---

## 1. Enviar tarea (POST)

* **POST**: `https://{{domain}}/v1/video/generations`
* **Cabecera de autenticación**: `Authorization: Bearer sk-your_token_here`

### A. Texto a video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Calle ciberpunk de Tokio bajo lluvia nocturna, neones reflejados en el asfalto mojado, cámara avanzando lentamente con sonido de lluvia y tráfico lejano",
    "duration": 5,
    "ratio": "16:9",
    "resolution": "1080p",
    "generate_audio": true
  }'
```

### B. Fotograma inicial / final
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Transición cinematográfica suave de una cima nevada al amanecer a un mar de nubes doradas al atardecer, cámara ascendiendo suavemente con brisa",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "duration": 8,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

### C. Referencia multimodal
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Mantener el aspecto del personaje de las imágenes y el movimiento de cámara del video de referencia caminando por un paseo marítimo de madera con la melodía ambiental",
    "images": ["https://example.com/character_1.png", "https://example.com/scene_ref.png"],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/bgm_ref.mp3"],
    "duration": 10,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

---

## 2. Consultar resultado (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/task_01jxyz... \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Diccionario de parámetros

| Compatible OpenAI | Nativo Sand.ai (`/v2/generations`) | Compatible Ark (`/compatible/ark/...`) | Tipo | Obligatorio | Por defecto | Descripción y límites |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `model` | `string` | **Sí** | - | ID del modelo, p. ej., `magi-2`. |
| `prompt` | `parts[type="text"].text` | `content[type="text"].text` | `string` | Cond. | - | Descripción de escena y movimiento (máx. 15.000 caracteres; obligatorio en texto a video, opcional en Ark oficial con medios/fotogramas, aunque algunos relays aún lo exigen). |
| `images` / `image_urls` | `parts[type="reference_image"].image.url` | `content[type="image_url"]` (`role: "first_frame" \| "last_frame" \| "reference_image"`) | `array` | No | - | URLs o objetos `{url, role}` de imagen (máx. 10; 1 = fotograma inicial, admite `first_frame` / `last_frame` / `reference_image`, ≥ 2 URLs simples = multi-referencia). |
| `videos` | `parts[type="reference_video"].video.url` | `content[type="video_url"].video_url.url` | `array` | No | - | URLs de videos de referencia (máx. 5; 2–30 s c/u, total ≤ 30 s). |
| `audios` | `parts[type="reference_audio"].audio.url` | `content[type="audio_url"].audio_url.url` | `array` | No | - | URLs de audio de referencia (máx. 5; total ≤ 30 s). |
| `duration` | `duration` | `duration` | `integer` | No | `5` | Duración en segundos (entero `4`–`30` o `-1` adaptativo). |
| `ratio` | `aspectRatio` | `ratio` | `string` | No | `"16:9"` | Relación de aspecto: `"21:9"`, `"16:9"`, `"4:3"`, `"1:1"`, `"3:4"`, `"9:16"` o `"adaptive"` (nativo también admite `w:h`). |
| `resolution` | `resolution` | `resolution` | `string` | No | `"1080p"` | Resolución de salida (solo `"1080p"`; calculada por área equivalente, p. ej. `21:9` ≈ `2206×946`). |
| `generate_audio` | `generateAudio` | `generate_audio` | `boolean` | No | `true` | `true` generar audio / `false` sin audio. |
| `enhance_prompt` | `enhancePrompt` | `enhance_prompt` | `boolean` | No | `false` | `true` activar / `false` desactivar mejora del prompt. |
| `seed` | `seed` | `seed` | `integer` | No | `-1` | Semilla aleatoria (`-1` aleatorio o `0`–`4294967295`). |
| - | - | `omni_reference_task_type` | `string` | No | - | Modo de referencia multimodal (opcional en Ark, p. ej. `"auto"`). |
| `safety_identifier` | `safetyIdentifier` | `safety_identifier` | `string` | No | - | Identificador de seguridad del usuario final (1–64 caracteres ASCII imprimibles sin espacios, devuelto igual al consultar). |

---

## 4. Ejemplo de respuesta

```json
{
  "id": "task_01jxyz1234567890",
  "object": "video.generation",
  "status": "completed",
  "created": 1796378400,
  "data": [{ "url": "https://cdn.example.com/videos/magi2_output.mp4" }]
}
```
