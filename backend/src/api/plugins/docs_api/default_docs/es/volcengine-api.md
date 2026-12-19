# Guía de la API nativa de Volcengine Ark

Si tu cliente ya utiliza las rutas de solicitud de Volcengine Ark, apunta la Base URL a esta plataforma y usa tu API Key de la plataforma; no hace falta reescribir las cargas útiles al formato de OpenAI.

### 1. Chat y respuestas nativas (Chat & Responses)
* **Endpoint de chat**: `/api/v3/chat/completions`
* **Endpoint nativo de respuestas**: `/api/v3/responses`
* **Método de solicitud**: `POST`

Admite la carga útil nativa de Volcengine Ark. Consulta las especificaciones de parámetros en la [documentación oficial de Volcengine Ark](https://www.volcengine.com/docs/82379/1298454). [API de Chat y Responses](https://www.volcengine.com/docs/82379/1298454)

### 2. Generación nativa de imágenes (Image Generations)
* **Endpoint**: `/api/v3/images/generations`
* **Método de solicitud**: `POST`

Se recomienda la edición rápida `doubao-seedream-5-0-flash-260915` o la de alta precisión `doubao-seedream-5-0-pro-260628` (ambas admiten imagen única de alta precisión, descomposición de capas `layer_decomposition` y canal alfa `background`). **Nota: Tanto Flash como Pro solo admiten imagen única y no admiten generación en grupo ni `sequential_image_generation` (prohibido configurarlo o dará error)**; para generación en grupo usa `doubao-seedream-5-0-260128`. Consulta los cuerpos de ejemplo en la guía "Generación de imágenes doubao-seedream". [API de generación de imágenes](https://www.volcengine.com/docs/82379/1541523)

### 3. Tareas nativas de generación de video (Video Studio)
* **Enviar tarea**: `/api/v3/contents/generations/tasks` (`POST`)
* **Consultar estado de tarea**: `/api/v3/contents/generations/tasks/{task_id}` (`GET`)
* **Cancelar / eliminar tarea**: `/api/v3/contents/generations/tasks/{task_id}` (`DELETE`)
* **Listar historial de tareas**: `/api/v3/contents/generations/tasks` (`GET`)

Se recomienda `doubao-seedance-2-5`. Valores de `role` en `content`: `first_frame` / `last_frame` / `reference_image` / `reference_video` / `reference_audio`. [API de generación de video](https://www.volcengine.com/docs/82379/1520757)

2.5: duración `4`–`30` o `-1`; modo multimodal completo con `omni_reference_task_type` (`auto`/`edit`/`extend`); `output_format` es `mp4`/`mov`. Edición requiere `ratio=adaptive` y `duration=-1`; fotograma inicial y extensión requieren `ratio=adaptive`. Consulta los cuerpos de ejemplo en la guía "Generación de video Seedance". Los modelos 2.0 y anteriores están al final de esa guía.

```json
{
  "model": "doubao-seedance-2-5",
  "content": [
    {"type": "text", "text": "El personaje de la imagen de referencia camina por una calle tras la lluvia"},
    {"type": "image_url", "image_url": {"url": "https://example.com/ref.png"}, "role": "reference_image"}
  ],
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```

### 4. Síntesis de voz y generación de audio (TTS y Audio)
* **Audio Gen 1.5 (Síncrono)**: `/api/v3/contents/generations` (`POST`) — `doubao-seed-audio-1-5-261128` (Bearer); texto, ref. audio/imagen/vídeo, separación de pistas (`separate_audio`), doblaje en 30 idiomas (`dubbing_video`); cobro/min por `usage.duration_ms` en 4 tarifas (0 si falla).
* **TTS 3.0 (Flujo JSONL)**: `/api/v3/text-to-speech/{voice_id}/streaming` (`POST`) — `doubao-seed-tts-3.0` (`X-Api-Key` / Bearer); voz 3.0 en la ruta, soporta `instructions` y marcas de tiempo; cobro por caracteres (Han=2, resto=1).
* **TTS 2.0 (SSE / Chunked)**: `/api/v3/tts/unidirectional/sse` · `/api/v3/tts/unidirectional` (`POST`) — auth `X-Api-Key`, modelo por `X-Api-Resource-Id` o `model`; tramas JSON Base64.
* **Audio Gen 1.0 (Síncrono)**: `/api/v3/tts/create` (`POST`) — `seed-audio-1.0` (`X-Api-Key` / Bearer); citar `references` en orden como `@音频1`–`@音频3`, imagen excluyente con audio/voz; cobro por `original_duration` s.

> [!TIP]
> Usa `/v1/audio/speech` para audio binario directo; ejemplos `curl`, parámetros y reglas `@音频N` en **[Doubao Audio y TTS]({{doc:volc-audio}})**.

### 5. API de embeddings multimodales (Multimodal Embeddings)
* **Endpoint**: `/api/v3/embeddings/multimodal` (`POST`)

Compatible con la carga útil nativa de Volcengine Ark para extracción de vectores de características multimodales de texto e imagen; el gateway realiza una facturación independiente de alta precisión para tokens de texto y tokens de imagen.

### 6. Tareas nativas de generación 3D (3D Generation)
* **Enviar / Consultar / Cancelar**: los endpoints nativos `/api/v3/contents/generations/tasks` (`POST`) y `/api/v3/contents/generations/tasks/{task_id}` (`GET`/`DELETE`) enrutan automáticamente según el tipo de modelo; las rutas compatibles con OpenAI son `/v1/3d/generations` y `/v1/3d/generations/{task_id}`.
* **Modelos compatibles**: `doubao-seed3d-2-0-260328` (imagen única a 3D), `hyper3d-gen2-260112` (texto / imagen a 3D), `hitem3d-2-0-251223` (imagen / multivista a 3D).
* **Parámetros principales**: `file_format` (`glb` / `obj` / `usd` / `usdz`), `subdivision_level` (`low` / `medium` / `high`), `seed`, `callback_url`; el resultado se devuelve en `content.file_url` y se factura según `usage.completion_tokens`.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "content": [
    {"type": "image_url", "image_url": {"url": "https://example.com/object.png"}}
  ],
  "subdivision_level": "medium",
  "file_format": "glb"
}
```

> [!TIP]
> Consulta la especificación OpenAI en **[Generación 3D]({{doc:3d}})** y los ejemplos y diccionario de parámetros de Seed3D / Hyper3D / Hitem3D en **[3D Volcengine]({{doc:volc-3d}})**.
