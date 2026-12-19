# API de generación de video

Endpoint asíncrono de video compatible con OpenAI `/v1/video/generations`. La mayoría de los modelos de video son asíncronos: primero **envía la tarea** y luego **consulta el resultado (polling)**.

### 1. Enviar tarea de generación de video
* **Ruta**: `/v1/video/generations`
* **Método de solicitud**: `POST`

#### Parámetros principales
| Parámetro | Tipo | Obligatorio | Descripción |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Sí | Nombre del modelo de generación de video, p. ej., `doubao-seedance-2-5`, `kling-v3-omni`, `happywan-prime`, `pixverse-v7-jm`, `wan3.0-video` (Alibaba Bailian) |
| `prompt` | `string` | Sí | Texto del prompt que describe el movimiento y los elementos visuales del video |
| `negative_prompt` | `string` | No | Prompt negativo para evitar elementos visuales no deseados |
| `images` / `image_urls` | `array` | No | Arreglo de objetos o enlaces de imágenes de referencia (`image_urls` funciona exactamente igual que `images`). Admite URL HTTP o Base64. 1 imagen suele usarse como fotograma inicial, 2 imágenes para fotograma inicial y final, y 3 o más para referencia múltiple (Kling / Volcengine, etc.) |
| `videos` | `array` | No | Arreglo de enlaces de videos de referencia para generación de video a video o control de movimiento (p. ej., referencia de video Kling Omni / Bytefor) |
| `audios` | `array` | No | Arreglo de enlaces de audio de referencia para proporcionar música de fondo o audio guía (p. ej., Volcengine Ark / Bytefor, etc.) |
| `files` | `array` | No | URLs de archivos de referencia (Wan, etc.; rol predeterminado `file`) |
| `links` | `array` | No | URLs de páginas web de referencia (Wan, etc.; rol predeterminado `link`) |
| `resolution` | `string` | No | Nivel de resolución: `480p` / `720p` / `1080p` / `2k` / `4k` (adaptación automática al proveedor) |
| `ratio` | `string` | No | Relación de aspecto: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` / `21:9` / `adaptive` (adaptativo; Seedance 2.5 exige `adaptive` en fotograma inicial/edición/extensión) |
| `duration` | `integer` | No | Duración (segundos enteros, p. ej., `5`, `10`; Seedance 2.5 admite `4`–`30` o `-1` inteligente, 2.0: `4`–`15` o `-1`) |
| `generate_audio` | `boolean` | No | `true` generar efectos de sonido/voz / `false` sin audio (por defecto del modelo si se omite) |
| `watermark` | `boolean` | No | `true` con marca de agua / `false` sin marca de agua (por defecto `false`; efectivo en Volcengine/Bailian/Kling/MiniMax) |
| `web_search` | `boolean` | No | `true` activar / `false` desactivar búsqueda web (predeterminado `false`; efectivo en Volcengine, etc.) |
| `seed` | `integer` | No | Entero de semilla aleatoria (p. ej., `12345`, mismo valor reproducible; `-1` o sin indicar = aleatorio) |

> Para Alibaba Wan Video (`wan3.0-video`) y `files`/`links`, consulta **"Video DashScope"**; para **[HappyWan]({{doc:happywan-video}})** (`happywan` / `happywan-prime`), consulta **"Video HappyWan"**; para **[PixVerse V7]({{doc:pixverse-video}})** (`pixverse-v7-jm`), consulta **"Video PixVerse"**.

#### Ejemplo de envío de tarea
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedance-2-5-260628",
    "prompt": "Abriendo unas puertas clásicas europeas para revelar un castillo fantástico sobre un mar de nubes, vista aérea, detalle 4K",
    "resolution": "1080p",
    "duration": 5
  }'
```

#### Respuesta al envío (obtener Task ID)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

### 2. Consultar el resultado de la tarea (Polling)
* **Ruta**: `/v1/video/generations/{task_id}` o `/v1/tasks/{task_id}`
* **Método**: `GET`

#### Ejemplo de respuesta de consulta (generación exitosa)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```

### 3. Cancelar tarea de video
* **Ruta**: `/v1/video/generations/{task_id}` o `/v1/tasks/{task_id}`
* **Método**: `DELETE`
* **Descripción**: Cancela una tarea aún no finalizada. En ComfyUI de este sitio: la prededucción congelada solo se reembolsa cuando el nodo confirma que la ejecución se detuvo y aún no se ha generado el video; si ya se generó con éxito, la cancelación falla y se factura normalmente. Para Volcengine Ark, utiliza la ruta nativa `DELETE /api/v3/contents/generations/tasks/{task_id}`

```bash
curl -X DELETE https://{{domain}}/v1/video/generations/video_task_abc123xyz789 \
  -H "Authorization: Bearer sk-your_token"
```

### 4. Especificación de tipos de imagen multimodal (images)
Al realizar "Imagen a video" o "Video con referencia de múltiples imágenes", el gateway ofrece una interfaz multimodal flexible compatible con OpenAI. Puedes pasar una o varias imágenes mediante `images` (o `image_urls`) y especificar el rol de cada imagen en la generación (fotograma inicial, fotograma final o imagen de referencia) de cualquiera de las dos maneras siguientes:

#### ① Modo de inferencia inteligente por cantidad (modo minimalista)
Si solo envías una **lista de cadenas de URL de imagen simples**, el gateway inferirá automáticamente su tipo según la cantidad de imágenes proporcionadas:
* **Al enviar 1 imagen**: El sistema la reconoce automáticamente como el **fotograma inicial del video (First Frame / Start Frame)**.
* **Al enviar exactamente 2 imágenes**: La primera imagen se reconoce automáticamente como el **fotograma inicial** y la segunda como el **fotograma final del video (Last Frame / End Frame)**.
* **Al enviar 3 o más imágenes**: Todas se reconocen automáticamente como **imágenes de referencia múltiple (Reference Image)**.

*Ejemplo de llamada:*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "Transición suave desde la primera imagen hacia la escena de estilo antiguo de la segunda imagen",
  "images": [
    "https://example.com/first_frame.png",
    "https://example.com/last_frame.png"
  ]
}
```

#### ② Modo de declaración explícita de rol (modo avanzado)
Si deseas controlar con precisión el rol de cada imagen, o especificar una única imagen como fotograma final o imagen de referencia, pasa los elementos del arreglo como **objetos con un campo `role` (o `type`)**:
* **Fotograma inicial**: `"role": "first_frame"` o `"role": "first"`
* **Fotograma intermedio**: `"role": "middle_frame"` (modo de generación multifotograma clave, p. ej., Kling 4.0)
* **Fotograma final**: `"role": "last_frame"`, `"role": "last"` o `"role": "tail"` (se prefiere `"last_frame"`)
* **Imagen de referencia**: `"role": "refer_image"` o `"role": "reference_image"`

*Ejemplo de llamada:*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "Un husky corriendo",
  "images": [
    {
      "url": "https://example.com/dog_reference.png",
      "role": "reference_image"
    }
  ]
}
```
Envía los parámetros siguiendo las convenciones de rol anteriores.