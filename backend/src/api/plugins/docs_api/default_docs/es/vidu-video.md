# Generación de video Vidu

El modelo insignia de video de Vidu `viduq4-preview` está especializado en **imagen a video (guiado por fotograma inicial) y generación de video con referencia múltiple de sujetos/audio (reference2video)** de alta calidad.

La plataforma admite íntegramente el acceso por ambas vías:
* **Protocolo compatible con OpenAI**: enviar con `POST /v1/video/generations`, consultar con `GET /v1/video/generations/{task_id}`;
* **Protocolo nativo oficial de Vidu**: enviar con `POST /ent/v2/img2video` o `POST /ent/v2/reference2video`, consultar con `GET /ent/v2/tasks/{id}/creations`.

> [!NOTE]
> **Límites de capacidad del modelo**:
> `viduq4-preview` está dedicado a la generación de alta calidad a partir de imágenes y referencias de sujeto, y **no admite texto a video puro (text2video) ni generación por fotograma inicial y final (start-end2video)**.
> * Al enviar una solicitud se debe proporcionar al menos 1 imagen de referencia en `images`;
> * Para utilizar texto a video puro o transiciones entre fotograma inicial y final, selecciona un modelo Vidu compatible (como `viduq2`) e invoca el endpoint correspondiente (`POST /ent/v2/text2video` o `POST /ent/v2/start-end2video`).

---

## 1. Ejemplos de código para enviar tareas de generación de video (POST)

* **HTTP Method**: `POST`
* **Cabecera de autorización**: `Authorization: Bearer sk-your_token_here`
* **Content-Type**: `application/json`

### A. Imagen a video clásico (guiado por fotograma inicial)
Envía 1 imagen como fotograma inicial del video; el modelo genera movimiento realista y desplazamiento de cámara natural según el prompt.

**Llamada por interfaz compatible con OpenAI:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "La chica de la imagen gira la cabeza y sonríe suavemente mientras la brisa agita su cabello y las sombras de los árboles se mecen, iluminación cinematográfica realista y movimiento natural",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5,
    "generate_audio": true
  }'
```

**Llamada por endpoint nativo oficial de Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "La chica de la imagen gira la cabeza y sonríe suavemente mientras la brisa agita su cabello y las sombras de los árboles se mecen, iluminación cinematográfica realista y movimiento natural",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "duration": 5,
    "audio": true
  }'
```

### B. Video con referencia múltiple de sujetos y entrada de audio (reference2video)
Envía 1 o más imágenes de referencia de sujeto/personaje y opcionalmente enlaces de audio en `audios` (compatible con OpenAI) o `sounds` (nativo de Vidu) para guiar la acción y la atmósfera sonora del video.

**Llamada por interfaz compatible con OpenAI:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Personaje con la apariencia de la imagen 1 practicando danza con espada en un bosque de bambú antiguo, movimientos precisos y fluidos al ritmo de la música de fondo",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "audios": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p"
  }'
```

**Llamada por endpoint nativo oficial de Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/reference2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Personaje con la apariencia de la imagen 1 practicando danza con espada en un bosque de bambú antiguo, movimientos precisos y fluidos al ritmo de la música de fondo",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "sounds": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p",
    "off_peak": true
  }'
```

---

## 2. Sondeo para obtener resultados de tarea (GET)

* **Endpoint de consulta nativo oficial**: `/ent/v2/tasks/{id}/creations`
* **Endpoint de consulta compatible con OpenAI**: `/v1/video/generations/{task_id}` o `/v1/tasks/{task_id}`

### Ejemplo de solicitud
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Diccionario completo de parámetros

| Parámetro compatible con OpenAI | Parámetro nativo oficial de Vidu | Tipo | Obligatorio | Valor predeterminado | Descripción y restricciones |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `string` | **Sí** | - | Nombre del modelo de generación de video, p. ej., `viduq4-preview`. |
| `images` / `image_urls` | `images` | `array` | **Sí** | - | Arreglo de URLs de imágenes de referencia: 1 para fotograma inicial (`img2video`), o de 1 a varias para referencias de sujeto (`reference2video`). (Nota: `viduq4-preview` no admite fotograma inicial y final). |
| `prompt` | `prompt` | `string` | No | - | Descripción textual del movimiento visual y la cámara. |
| `audios` | `sounds` | `array` | No | - | Arreglo de enlaces de audio de referencia (capacidad exclusiva de `reference2video`). |
| `resolution` | `resolution` | `string` | No | `"540p"` | Resolución del video: `"540p"`, `"720p"`, `"1080p"`. |
| `ratio` | `aspect_ratio` | `string` | No | `"16:9"` | Relación de aspecto del video: `"16:9"`, `"9:16"`, `"1:1"`. |
| `duration` | `duration` | `integer` | No | `5` | Duración en segundos; admite `3`, `5`, `8`, etc. |
| `generate_audio` | `audio` | `boolean` | No | `false` | `true` generar efectos de sonido y música / `false` sin audio. |
| - | `off_peak` | `boolean` | No | `false` | `true` generación en horas valle (menor costo) / `false` prioridad normal. |
| `seed` | `seed` | `integer` | No | - | Entero de semilla aleatoria (`0` o sin indicar = aleatorio, mismo valor reproducible). |

---

## 4. Ejemplos de respuesta (200 OK)

* **Respuesta nativa oficial al enviar tarea (POST)**:
```json
{
  "task_id": "1250000000-vidu999",
  "type": "img2video",
  "state": "created",
  "model": "viduq4-preview",
  "prompt": "La chica de la imagen gira la cabeza y sonríe...",
  "duration": 5,
  "created_at": "2026-10-12T11:24:00.000Z"
}
```

* **Respuesta nativa oficial de consulta (completado) (GET)**:
```json
{
  "id": "1250000000-vidu999",
  "type": "img2video",
  "state": "success",
  "err_code": "",
  "err_msg": "",
  "creations": [
    {
      "id": "1250000000-vidu999_0",
      "url": "https://example.com/output/vidu_video.mp4",
      "cover_url": "https://example.com/output/vidu_cover.jpg"
    }
  ]
}
```
