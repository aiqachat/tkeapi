# Protocolo nativo MAGI-2 y compatible con Ark

Apunte la Base URL de su cliente Sand.ai o SDK de Ark a esta plataforma con su clave API para invocar MAGI-2 directamente. [Documentación de Sand.ai](https://platform.sand.ai/docs/get-started)

### 1. Endpoints oficiales
* **Envío nativo Sand.ai**: `POST /v2/generations`
* **Consulta nativa Sand.ai**: `GET /v2/generations/{id}`
* **Envío compatible Ark**: `POST /compatible/ark/api/v3/contents/generations/tasks`
* **Consulta compatible Ark**: `GET /compatible/ark/api/v3/contents/generations/tasks/{id}`
* **Cabecera de autenticación**: `Authorization: Bearer sk-your_token_here`

### 2. Estados y restricciones
* **Nativo (`/v2/generations/{id}`)**: `queued`, `processing`, `succeeded` (`output.videoUrl`), `failed`, `canceled`.
* **Ark (`/compatible/ark/.../{id}`)**: `queued`, `running`, `succeeded` (`content.video_url`), `failed`, `cancelled`, `expired`.
* **Restricciones**: `1080p` fijo (escalado por área equivalente ≈ `1920×1080`), `4`–`30` s o `-1` adaptativo, admite relación `adaptive`, audio activo por defecto, `safetyIdentifier` / `safety_identifier` devuelto literalmente en consultas, solo URLs `https://` públicas, omitir `watermark`.

### 3. Ejemplos

#### A. Referencia multimodal nativa Sand.ai (`POST /v2/generations`)
```bash
curl -X POST https://{{domain}}/v2/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "parts": [
      { "type": "text", "text": "Una bailarina en seda carmesí danza en un callejón empedrado con faroles al son del guqin" },
      { "type": "reference_image", "image": { "url": "https://example.com/dancer.png" } },
      { "type": "reference_audio", "audio": { "url": "https://example.com/guqin.mp3" } }
    ],
    "duration": 6,
    "aspectRatio": "16:9",
    "resolution": "1080p",
    "generateAudio": true
  }'
```

#### B. Fotograma inicial y final compatible Ark (`POST /compatible/ark/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/compatible/ark/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "content": [
      { "type": "text", "text": "La niebla matinal se disipa mientras la cámara avanza suavemente hacia un lago alpino soleado" },
      { "type": "image_url", "image_url": { "url": "https://example.com/start.png" }, "role": "first_frame" },
      { "type": "image_url", "image_url": { "url": "https://example.com/end.png" }, "role": "last_frame" }
    ],
    "duration": 5,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

> [!TIP]
> En el SDK oficial de Ark, configure `base_url` en `https://{{domain}}/compatible/ark/api/v3`; consulte con `GET /v2/generations/{id}` o `/compatible/ark/api/v3/contents/generations/tasks/{id}`. Consulte **[Video MAGI-2]({{doc:magi-video}})** para ver todos los parámetros.
