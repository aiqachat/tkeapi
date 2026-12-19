# Guía de la API nativa de video de MiniMax

Si tu cliente ya utiliza los cuerpos de solicitud oficiales de video de MiniMax, puedes apuntar la Base URL directamente a esta plataforma y seguir usando las rutas y campos nativos de MiniMax. [API de generación de video](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

### 1. Enviar tarea de generación de video
* **Ruta**: `/v2/video_generation`
* **Método de solicitud**: `POST`

Admite el arreglo multimodal oficial `content`, así como parámetros nativos como `resolution`, `ratio`, `duration`, `callback_url`, `aigc_watermark`, entre otros.

### 2. Consultar estado de la tarea
* **Ruta**: `/v2/query/video_generation/{task_id}`
* **Método**: `GET`

### 3. Notas de compatibilidad
* Si utilizas el SDK de OpenAI, sigue usando `/v1/video/generations`
* Si ya integraste el SDK oficial de MiniMax o sus cuerpos de solicitud, usa directamente `/v2/video_generation`
* Ambos puntos de entrada comparten los mismos permisos de modelos, enrutamiento de canales, facturación y registros