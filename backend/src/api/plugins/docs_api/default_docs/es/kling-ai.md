# Guía del protocolo nativo de Kling AI (Kling)

Rutas del protocolo nativo oficial de Kling. Invócalas usando la clave API de esta plataforma. [API de generación de imágenes](https://klingai.com/document-api/apiReference/model/OmniImage) | [API de generación de video](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. Endpoints de modelos de video (nativo oficial)
* **Texto a video**: `/text-to-video/{model_id}` (`POST`)
* **Imagen a video**: `/image-to-video/{model_id}` (`POST`)
* **Video a video con referencia Omni**: `/omni-video/{model_id}` (`POST`)
* **Borrador a video final**: `/draft-to-video/{model_id}` (`POST`)
* **Consulta de estado de tarea**: `/tasks?task_ids={task_id}` (`GET`)

*Nota: El endpoint de consulta admite consultar el estado de una o varias tareas mediante el parámetro de consulta URL `task_ids`.*

### 2. Ejemplos nativos de Kling 4.5 (`kling-4.5`)
Admite texto a video, fotograma inicial/final y escalado de borrador (`1080p` final, borrador `480p` sin parámetro `draft`, `4`–`45`s, proporciones `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`; sin imágenes/videos/audio de referencia). Ver OpenAI en [Generación de video Kling]({{doc:kling-video}}).

* **Texto a video** (`POST /text-to-video/kling-4.5`; `resolution: "480p"` genera un borrador):
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **Imagen a video / Fotogramas inicial y final** (`POST /image-to-video/kling-4.5`; `prompt` dentro de `contents`, sin `aspect_ratio`):
```bash
curl -X POST https://{{domain}}/image-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      { "type": "prompt", "text": "A person walks naturally into a garden with soft light" },
      { "type": "first_frame", "url": "https://example.com/first.png" },
      { "type": "last_frame", "url": "https://example.com/last.png" }
    ],
    "settings": { "duration": 5, "resolution": "1080p" }
  }'
```

* **Borrador a video final (`1080p`)** (`POST /draft-to-video/kling-4.5`; `draft_id` obtenido de `/tasks` `data[0].outputs[0].id` o `id` de tarea):
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **Consultar estado** (`GET /tasks?task_ids={task_id}`, devuelve el formato Kling `code: 0`, `data[0].outputs[]`, `usage.output_duration`):
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. Endpoints de modelos de imagen
* **Texto/imagen a imagen estándar**: `/v1/images/generations` (`POST`)
* **Múltiples imágenes a imagen**: `/v1/images/multi-image2image` (`POST`)
* **Generación de imágenes Omni**: `/v1/images/omni-image` (`POST`)
* **Consulta de estado de tarea**: `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. Referencias a la documentación oficial de Kling
Para conocer los esquemas detallados del payload de solicitud (como control de cámara `camera_control`, control de proporción `aspect_ratio`, imágenes de fotograma inicial y final, etc.), consulta las especificaciones oficiales. Puedes ir directamente a las guías oficiales aquí:
* [Especificación oficial Kling 4.5 Texto a video](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [Especificación oficial Kling 4.5 Imagen a video](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [Especificación oficial Kling 4.5 Borrador a video](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [Especificación oficial de Kling OmniVideo](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [Especificación oficial de Kling OmniImage](https://klingai.com/document-api/apiReference/model/OmniImage)