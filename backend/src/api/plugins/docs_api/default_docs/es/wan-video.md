# Generación de video WAN

Compatible con OpenAI: `POST /v1/video/generations`. Ruta nativa: `/api/v1/services/aigc/video-generation/video-synthesis`. [API de generación de video](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_3_1_0.204b56c3vDOeBa&scm=20140722.H_3049634._.OR_help-T_cn~zh-V_1)

- Enviar: `POST /v1/video/generations`
- Consultar (Polling): `GET /v1/video/generations/{task_id}` o `GET /v1/tasks/{task_id}`

> **Modos mutuamente excluyentes**: No se pueden mezclar fotogramas inicial/final (`first_frame` / `last_frame`) con recursos de referencia (`reference_*`, `file`, `link`).

---

## 1. Integración compatible con OpenAI (POST)

* **Ruta**: `https://{{domain}}/v1/video/generations`
* **Autenticación**: `Authorization: Bearer sk-your_token`

### A. Texto a video

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Un golden retriever corriendo entre hojas doradas de otoño, cámara lenta cinematográfica, luz solar filtrándose entre los árboles",
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Imagen a video (fotograma inicial / fotograma inicial y final)

1 imagen → fotograma inicial; 2 imágenes → fotograma inicial y final. También puedes indicar `{ "url", "role" }` explícitamente (`role` puede escribirse como `type`).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "La cámara avanza lentamente mientras la persona se gira con naturalidad, iluminación y sombras coherentes",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "720P",
    "duration": 5
  }'
```

### C. Generación de video con referencia de múltiples imágenes

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Usando la apariencia del personaje de la imagen 1 y el paisaje urbano de la imagen 2, plano de seguimiento suave con el personaje caminando con naturalidad",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/street.png", "role": "reference_image" }
    ],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Referencia multimodal de imagen + video + audio

Requiere al menos una imagen de referencia o un video de referencia; **no se admite enviar solo audio**.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Los movimientos del personaje siguen el video de referencia y la sincronización labial coincide con el audio de referencia",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/voice_ref.mp3"],
    "resolution": "1080P",
    "duration": 5
  }'
```

### E. Referencia de archivo / enlace web

`files` y `links` son campos de extensión planos de OpenAI; por defecto se asignan a los roles `file` y `link`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Generar un video explicativo basado en el documento de referencia y el contenido de la página del producto",
    "files": ["https://example.com/brief.pdf"],
    "links": ["https://example.com/product-page"],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

---

## 2. Resultado de consulta (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Diccionario de parámetros compatible con OpenAI

| Parámetro | Tipo | Obligatorio | Descripción |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Sí | P. ej., `wan3.0-video` |
| `prompt` | `string` | Sí | Descripción textual |
| `images` / `image_urls` | `array` | No | Consulta "Formatos multimedia" y la tabla de roles a continuación |
| `videos` | `array` | No | Videos de referencia; rol predeterminado `reference_video` |
| `audios` | `array` | No | Audio de referencia; rol predeterminado `reference_audio`; no puede usarse como única referencia |
| `files` | `array` | No | URLs de archivos de referencia; rol predeterminado `file` |
| `links` | `array` | No | URLs de páginas web de referencia; rol predeterminado `link` |
| `resolution` / `size` | `string` | No | Nivel de resolución: `480P` / `720P` / `1080P` (`size` se convierte a mayúsculas) |
| `ratio` | `string` | No | Relación de aspecto: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` |
| `duration` | `integer` | No | Duración (segundos enteros, p. ej., `5`, `10`, por defecto `5`) |

**Formatos multimedia** (aplicable a `images` / `videos` / `audios` / `files` / `links`):

- Cadena URL simple: `"https://..."`
- Objeto con rol: `{ "url": "https://...", "role": "reference_image" }` (`role` puede escribirse como `type`)

**Rol predeterminado de `images` según cantidad** (cuando no se especifica explícitamente):

| Cantidad | Rol predeterminado |
| :--- | :--- |
| 1 | `first_frame` |
| 2 | `first_frame` + `last_frame` |
| 3+ | Todas `reference_image` |

**Todos los valores de `role`**:

| role | Campo de origen | Descripción |
| :--- | :--- | :--- |
| `first_frame` | `images` / `image_urls` | Fotograma inicial |
| `last_frame` | `images` / `image_urls` | Fotograma final |
| `reference_image` | `images` / `image_urls` | Imagen de referencia |
| `reference_video` | `videos` | Video de referencia (predeterminado de Wan) |
| `reference_audio` | `audios` | Audio de referencia |
| `file` | `files` | Archivo de referencia |
| `link` | `links` | Página web de referencia |

---

## 4. Rutas nativas de Alibaba Bailian (resumen)

| Capacidad | Ruta |
| :--- | :--- |
| Envío de video | `POST /api/v1/services/aigc/video-generation/video-synthesis` |
| Consulta de tarea | `GET /api/v1/tasks/{task_id}` |

Las cargas útiles que ya incluyan la estructura oficial `input` / `parameters` se transmiten sin alteraciones; las tareas asíncronas requieren `X-DashScope-Async: enable`.

---

## 5. Ejemplos de respuesta

**Envío**:

```json
{
  "id": "video_task_001",
  "task_id": "video_task_001",
  "status": "pending"
}
```

**Completado**:

```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/wan_video.mp4" }]
}
```

Las consultas asíncronas pueden devolver `"status": "failed"` incluso con HTTP 200; consulta [Códigos de error frecuentes del gateway y solución de problemas]({{error_codes_href}}).
