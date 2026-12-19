# API de mejora de procesamiento multimedia Volcengine MediaKit

Esta plataforma integra profundamente el servicio de procesamiento Volcengine AI MediaKit, ofreciendo algoritmos avanzados de edición multimedia como mejora de calidad de video, interpolación inteligente de fotogramas, restauración de detalles y borrado inteligente de subtítulos. Dado que el procesamiento de mejora de video consume mucho tiempo, todas las tareas utilizan un mecanismo de cálculo asíncrono.

### Documentación oficial de referencia
Consulta la documentación oficial de Volcengine para conocer los detalles de parámetros y capacidades:
* [Documentación oficial de AI MediaKit](https://docs.volcengine.com/docs/6448/2279230?lang=en)

### 1. Resumen de endpoints multimedia disponibles
* **Mejora de calidad de video (edición estándar / profesional)**: `/api/v1/tools/enhance-video` (`POST`)
* **Mejora de calidad de video (edición rápida)**: `/api/v1/tools/enhance-video-fast` (`POST`)
* **Mejora de calidad de video (edición de modelo grande generativo)**: `/api/v1/tools/enhance-video-generative` (`POST`)
* **Borrado de subtítulos de video**: `/api/v1/tools/erase-video-subtitle` (`POST`)
* **Consulta de estado de tarea (general)**: `/api/v1/tasks/{task_id}` (`GET`)

### 2. Ejemplo de envío de tarea de mejora de calidad de video
* **Ruta**: `/api/v1/tools/enhance-video`
* **Método de solicitud**: `POST`

#### Formato del Payload de solicitud
```json
{
  "model": "vve-sd",
  "video_url": "https://example.com/assets/input_video.mp4",
  "mode": "standard",
  "scene": "aigc",
  "resolution": "1080p",
  "fps": 60
}
```
* `model`: Nombre preestablecido del modelo de mejora multimedia. Por ejemplo: `vve-sd` (mejora estándar), `vve-pf` (edición profesional), `vve-ft` (edición rápida), `vve-gt` (mejora con modelo grande), `vvs-er` (borrado de subtítulos), `vvs-ep` (borrado preciso de subtítulos)
* `video_url`: Dirección de red del video original a procesar (debe ser un enlace directo accesible públicamente)
* `resolution`: Superresolución objetivo; opciones: `720p`, `1080p`, `2k`, `4k`
* `fps`: Velocidad de fotogramas objetivo (admite interpolación hasta 60 fps)

#### Respuesta al envío
```json
{
  "task_id": "vve_task_1729495831000",
  "status": "pending"
}
```

### 3. Consulta periódica (Polling) del resultado de la tarea de video
* **Ruta**: `/api/v1/tasks/vve_task_1729495831000`
* **Método**: `GET`

#### Ejemplo de respuesta
```json
{
  "task_id": "vve_task_1729495831000",
  "status": "success",
  "result": {
    "video_url": "https://example.com/output/enhanced_video.mp4",
    "duration": 15.5,
    "resolution": "1920x1080",
    "fps": 60
  }
}
```

### 4. Mecanismo de facturación y deducción multimedia
Las tareas multimedia de Volcengine MediaKit pertenecen a la categoría general "Video" y adoptan el modelo de "facturación por duración (CNY/segundo)". Las reglas de deducción se rigen por la política "Facturación oficial de superresolución de video Volcengine MediaKit" configurada en el sistema, con precios escalonados según la **resolución objetivo** y la **tasa de fotogramas objetivo**. Única y exclusivamente cuando la tarea asíncrona finaliza con éxito (`status = "success"`), el gateway liquida y deduce la cuota con precisión según la duración real del video procesado (`duration`).