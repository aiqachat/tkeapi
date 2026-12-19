# Generación de video Seedance

Compatible con OpenAI: `POST /v1/video/generations`. Ruta nativa: `/api/v3/contents/generations/tasks`. [API de generación de video](https://www.volcengine.com/docs/82379/1520757)

## Resumen de capacidades

| Dimensión | Subelemento | Seedance 2.5 | Seedance 2.0 | Seedance 2.0 fast | Seedance 2.0 mini |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Model ID** | — | `doubao-seedance-2-5-260628` | `doubao-seedance-2-0-260128` | `doubao-seedance-2-0-fast-260128` | `doubao-seedance-2-0-mini-260615` |
| **Texto a video** | — | ✓ | ✓ | ✓ | ✓ |
| **Fotograma inicial a video** | — | ✓ | ✓ | ✓ | ✓ |
| **Fotograma inicial y final a video** | — | ✓ | ✓ | ✓ | ✓ |
| **Referencia multimodal completa** | Referencia de imagen | ✓ | ✓ | ✓ | ✓ |
| **Referencia multimodal completa** | Referencia de video | ✓ | ✓ | ✓ | ✓ |
| **Referencia multimodal completa** | Referencia de audio | ✓ | ✗ (requiere imagen/video) | ✗ (requiere imagen/video) | ✗ (requiere imagen/video) |
| **Referencia multimodal completa** | Referencia combinada (imagen+audio / imagen+video / video+audio / imagen+video+audio) | ✓ | ✓ | ✓ | ✓ |
| **Edición de video** | — | ✓ | ✓ | ✓ | ✓ |
| **Extensión de video** | — | ✓ | ✓ | ✓ | ✓ |
| **Generación de video con audio** | — | ✓ | ✓ | ✓ | ✓ |
| **Límite de recursos de referencia** | — | 50 (30 imágenes + 10 videos + 10 audios) | 15 (9 imágenes + 3 videos + 3 audios) | 15 (9 imágenes + 3 videos + 3 audios) | 15 (9 imágenes + 3 videos + 3 audios) |
| **Herramienta de búsqueda web** | — | ✓ | ✓ | ✓ | ✓ |
| **Modo borrador (Draft)** | — | ✓ | ✗ | ✗ | ✗ |
| **Devolver fotograma final** | — | ✓ | ✓ | ✓ | ✓ |
| **Especificaciones del video de salida** | Resolución de salida | 480p (8 bits), 720p (8 bits), 1080p (10 bits) | 480p (8 bits), 720p (8 bits), 1080p (8 bits), 4k (10 bits) | 480p (8 bits), 720p (8 bits) | 480p (8 bits), 720p (8 bits) |
| **Especificaciones del video de salida** | Relación de aspecto | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive |
| **Especificaciones del video de salida** | Duración de salida | 4~30 s; -1 (el modelo elige automáticamente la duración óptima dentro del rango válido) | 4~15 s; -1 (el modelo elige automáticamente la duración óptima dentro del rango válido) | 4~15 s; -1 (el modelo elige automáticamente la duración óptima dentro del rango válido) | 4~15 s; -1 (el modelo elige automáticamente la duración óptima dentro del rango válido) |
| **Especificaciones del video de salida** | Formato de salida | mp4, mov | mp4 | mp4 | mp4 |
| **Inferencia offline** | — | ✗ | ✗ | ✗ | ✗ |

## Escenarios y ejemplos de solicitud

Duración `4`–`30` o `-1`, resolución `480p`/`720p`/`1080p`, hasta 50 referencias (30 imágenes + 10 videos + 10 pistas de audio).

| Escenario | Body | Restricciones 2.5 |
| :--- | :--- | :--- |
| Texto a video | Solo `prompt` | Ninguna |
| Fotograma inicial / inicial y final | `images`: `first_frame` / `last_frame` | `ratio=adaptive` |
| Referencia a video | `reference_*` + `omni_reference_task_type=auto` | Videos de referencia recomendados de 4–30 s |
| Edición | `reference_video` + `omni_reference_task_type=edit` | `ratio=adaptive`, `duration=-1` |
| Extensión | `reference_video` + `omni_reference_task_type=extend` | `ratio=adaptive`; duración `4`–`30` o `-1` |
| Vista previa en borrador (Draft) | `draft=true` | Solo admite `480p` (respaldo automático si se omite), tarificado igual que 480p estándar, válido por 7 días |
| Borrador a versión final | `draft_task_id` + `resolution` | Hereda automáticamente el prompt y recursos del borrador; especifica la resolución final para renderizar el video definitivo |

```http
POST https://{{domain}}/v1/video/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### Texto a video
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Un gatito con abrigo rojo atrapando copos de nieve en la nieve, plano macro cinematográfico",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```
`duration` puede cambiarse a `30` o `-1` (selección automática del modelo).

### Imagen a video (fotograma inicial / inicial y final)
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "La escena pasa del amanecer a una tormenta eléctrica mientras la chica mira a la cámara y dice patata, plano orbital",
  "images": [
    {"url": "https://example.com/first.png", "role": "first_frame"},
    {"url": "https://example.com/last.png", "role": "last_frame"}
  ],
  "ratio": "adaptive",
  "duration": 5,
  "generate_audio": true
}
```
Si solo necesitas fotograma inicial, omite el elemento `last_frame`. Dos URLs simples también se infieren como fotograma inicial y final.

### Generación por referencia
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Mantener el personaje fiel a la imagen de referencia, seguir el movimiento del video de referencia y ajustar el ritmo al audio de referencia",
  "images": [{"url": "https://example.com/char.png", "role": "reference_image"}],
  "videos": [{"url": "https://example.com/motion.mp4", "role": "reference_video"}],
  "audios": [{"url": "https://example.com/bgm.mp3", "role": "reference_audio"}],
  "ratio": "16:9",
  "duration": 12,
  "generate_audio": true,
  "omni_reference_task_type": "auto"
}
```
Puedes enviar solo imágenes, solo videos o solo audio (2.5). `role` y `type` son equivalentes.

### Edición de video
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Cambiar el abrigo a color rojo manteniendo intactos la composición y el movimiento de cámara",
  "videos": [{"url": "https://example.com/edit.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": -1,
  "generate_audio": true,
  "omni_reference_task_type": "edit",
  "output_format": "mov"
}
```

### Extensión de video
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Continuar la historia mientras el personaje sigue caminando por la calle",
  "videos": [{"url": "https://example.com/clip.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": 11,
  "generate_audio": true,
  "omni_reference_task_type": "extend",
  "output_format": "mov"
}
```

### Vista previa en borrador y conversión a versión final (Draft Mode)

Seedance 2.5 admite un modo borrador en dos fases: genera primero un borrador de vista previa en 480p a bajo costo y, cuando estés conforme, renderiza el video definitivo en alta definición.

#### Fase 1: Generar vista previa en borrador de 480p
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Un gatito con abrigo rojo atrapando copos de nieve en la nieve, plano macro cinematográfico",
  "draft": true
}
```
> **Consejo**: Con `"draft": true` no necesitas indicar resolución: el sistema envía por defecto `480p` y factura a la tarifa estándar de video 480p. Tras el envío recibirás un ID de tarea borrador válido durante **7 días**.

#### Fase 2: Renderizar video definitivo en HD a partir del borrador
```json
{
  "model": "doubao-seedance-2-5",
  "draft_task_id": "cgt-xxxxxxxx",
  "resolution": "1080p"
}
```
> **Consejo**: Envía `draft_task_id` (con el ID de tarea del borrador obtenido en los últimos 7 días) y la resolución objetivo (`resolution`, p. ej., `720p` / `1080p`). El modelo heredará automáticamente el prompt, los recursos de referencia, la relación de aspecto y la semilla del borrador sin tener que reenviar parámetros.

`omni_reference_task_type`: `auto` (inferido del prompt; falla de forma asíncrona si no cumple restricciones) / `edit` / `extend` (validado al enviar). El prompt debe corresponder al tipo (edición: modificar/reemplazar/añadir/quitar; extensión: extender/continuar/proseguir).

`output_format`: `mp4` (por defecto, alta compatibilidad) / `mov` (recomendado para edición, extensión y etalonaje posterior).

Opcionales habituales: `web_search`, `watermark`, `return_last_frame`, `seed`. Si ya incluyes `content` oficial, toda la carga útil se transmite directamente; no apiles `prompt`/`images` encima.

### Respuesta (compatible con OpenAI)

`POST /v1/video/generations` devuelve de inmediato un ID de tarea:

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "pending",
  "created": 1719441600
}
```

`GET /v1/video/generations/{id}` al completarse:

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "completed",
  "created": 1719441600,
  "data": [{ "url": "https://example.com/output/seedance.mp4" }],
  "usage": {
    "prompt_tokens": 128,
    "completion_tokens": 256,
    "total_tokens": 384
  }
}
```

Obtén el video final en `data[0].url`. `usage` indica el consumo de tokens de OpenAI (o 0 si el upstream no lo devuelve). En caso de fallo, `status` es `failed` con el campo `error`.

## Diccionario completo de parámetros

| Parámetro | Tipo | Obligatorio | Descripción |
| :--- | :--- | :--- | :--- |
| `model` | string | Sí | Recomendado: `doubao-seedance-2-5` |
| `prompt` | string | Sí | Intención de escena / edición / extensión |
| `images` / `image_urls` | array | No | URL o `{url, role}`: `first_frame` / `last_frame` / `reference_image` |
| `videos` | array | No | `{url, role: "reference_video"}` |
| `audios` | array | No | `{url, role: "reference_audio"}`; 2.5 admite solo audio |
| `resolution` | string | No | 2.5: `480p` / `720p` / `1080p` |
| `ratio` | string | No | `21:9` `16:9` `4:3` `1:1` `3:4` `9:16` `adaptive` |
| `duration` | integer | No | 2.5: `4`–`30` o `-1` (selección automática del modelo) |
| `omni_reference_task_type` | string | No | Tipo de tarea multimodal: `auto` / `edit` / `extend`. `edit`/`extend` se validan al enviar; `auto` falla de forma asíncrona si infringe límites |
| `output_format` | string | No | `mp4` (por defecto) / `mov` (recomendado para edición y extensión) |
| `generate_audio` | boolean | No | `true` generar pista de audio (predet.) / `false` sin audio |
| `watermark` | boolean | No | `true` con marca de agua / `false` sin marca de agua (predet.) |
| `return_last_frame` | boolean | No | `true` devolver enlace del último fotograma / `false` no devolver (predet.) |
| `web_search` | boolean | No | `true` activar / `false` desactivar búsqueda web (predet.) |
| `seed` | integer | No | Entero de semilla aleatoria (`-1` o sin indicar = aleatorio) |
| `camera_fixed` | boolean | No | `true` cámara fija / `false` movimiento libre (predet.) |
| `content` | array | No | Arreglo multimodal oficial; si se proporciona, se transmite directamente |
| `draft` | boolean | No | `true` vista previa borrador 480p / `false` video final normal (predet.) |
| `draft_task_id` | string | No | ID de tarea del borrador al convertir un borrador a video definitivo (válido 7 días) |

`role` y `type` son equivalentes.

---

## 2.0 y anteriores

`doubao-seedance-2-0` (y fast/mini): reemplaza `model` en los ejemplos anteriores por el ID correspondiente. La duración es `4`–`15` o `-1`; la resolución alcanza `4k` (salvo fast/mini); el modo de fotograma inicial no exige `adaptive`; máximo 15 referencias (9 imágenes + 3 videos + 3 audios), no se admite solo audio.

```json
{
  "model": "doubao-seedance-2-0",
  "prompt": "Un gatito con abrigo rojo atrapando copos de nieve en la nieve, plano macro cinematográfico",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 5,
  "generate_audio": true
}
```
