# Referencia de endpoints abiertos

Con la clave API de esta plataforma puedes invocar los siguientes endpoints:

### 1. Rutas del protocolo OpenAI
| Nombre del endpoint | Ruta (Path) | Método | Tipo de protocolo |
| :--- | :--- | :--- | :--- |
| Chat Completions de OpenAI | `/v1/chat/completions` | `POST` | Compatible con OpenAI |
| Responses | `/v1/responses` | `POST` | Compatible con OpenAI |
| Embeddings | `/v1/embeddings` | `POST` | Compatible con OpenAI |
| Generación de imágenes (Text2Image) | `/v1/images/generations` | `POST` | Compatible con OpenAI |
| Edición de imágenes (Image Edit) | `/v1/images/edits` | `POST` | Compatible con OpenAI |
| Envío de tarea asíncrona de video | `/v1/video/generations` | `POST` | Compatible con OpenAI |
| Consulta de estado de tarea asíncrona de video | `/v1/video/generations/{task_id}` | `GET` | Compatible con OpenAI |
| Cancelación de tarea asíncrona de video | `/v1/video/generations/{task_id}` | `DELETE` | Compatible con OpenAI |
| Envío de tarea asíncrona de 3D | `/v1/3d/generations` | `POST` | Compatible con OpenAI |
| Consulta de estado de tarea asíncrona de 3D | `/v1/3d/generations/{task_id}` | `GET` | Compatible con OpenAI |
| Cancelación de tarea asíncrona de 3D | `/v1/3d/generations/{task_id}` | `DELETE` | Compatible con OpenAI |
| Síntesis de voz (Text-to-Speech) | `/v1/audio/speech` | `POST` | Compatible con OpenAI |
| Consulta de cuota disponible del token | `/v1/balance` | `GET` | Información de cuenta |
| Current Token Logs | `/v1/logs` | `GET` | Basic API |
| Lista de modelos disponibles | `/v1/models` | `GET` | Información de cuenta |

### 2. Rutas de Volcengine Ark (Volcengine)
| Nombre del endpoint | Ruta (Path) | Método | Tipo de protocolo |
| :--- | :--- | :--- | :--- |
| Chat Completions (compatible con OpenAI) | `/api/v3/chat/completions` | `POST` | Volcengine Ark |
| Responses nativo | `/api/v3/responses` | `POST` | Volcengine Ark |
| Embeddings multimodales | `/api/v3/embeddings/multimodal` | `POST` | Volcengine Ark |
| Generación de imágenes (Generations) | `/api/v3/images/generations` | `POST` | Volcengine Ark |
| Generación de Audio 1.5 (Seed Audio 1.5 Sync) | `/api/v3/contents/generations` | `POST` | Volcengine Ark |
| Envío de tarea asíncrona de video / 3D | `/api/v3/contents/generations/tasks` | `POST` | Volcengine Ark |
| Consulta de tarea asíncrona de video / 3D | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | Volcengine Ark |
| Cancelación de tarea asíncrona de video / 3D | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | Volcengine Ark |
| Texto a Voz 3.0 (Flujo JSONL) | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | Volcengine Ark |
| Síntesis de voz (flujo de texto SSE) | `/api/v3/tts/unidirectional/sse` | `POST` | Volcengine Ark |
| Síntesis de voz (binario en fragmentos) | `/api/v3/tts/unidirectional` | `POST` | Volcengine Ark |
| Generación de audio (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | Volcengine Ark |
| Mejora de calidad de video (Estándar/Pro) | `/api/v1/tools/enhance-video` | `POST` | Volcengine MediaKit |
| Mejora de calidad de video (Rápida) | `/api/v1/tools/enhance-video-fast` | `POST` | Volcengine MediaKit |
| Mejora de calidad de video (Generativa) | `/api/v1/tools/enhance-video-generative` | `POST` | Volcengine MediaKit |
| Eliminación de subtítulos de video | `/api/v1/tools/erase-video-subtitle` | `POST` | Volcengine MediaKit |
| Consulta de estado de tarea multimedia | `/api/v1/tasks/{task_id}` | `GET` | Volcengine MediaKit |

### 3. Rutas nativas de otros proveedores
| Proveedor | Nombre del endpoint | Ruta (Path) | Método |
| :--- | :--- | :--- | :--- |
| Alibaba Bailian | Generación de video Wan (Envío) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| Alibaba Bailian | Generación de imágenes Wan (Envío) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| Alibaba Bailian | Consulta de tarea asíncrona (General) | `/api/v1/tasks/{task_id}` | `GET` |
| Alibaba Bailian | Embeddings de texto | `/compatible-mode/v1/embeddings` | `POST` |
| Alibaba Bailian | Reordenamiento de documentos (Rerank) | `/compatible-api/v1/reranks` | `POST` |
| Alibaba Bailian | TTS / Audio Gen (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| Kling AI | Texto a video (nativo oficial) | `/text-to-video/{model_id}` | `POST` |
| Kling AI | Imagen a video (nativo oficial) | `/image-to-video/{model_id}` | `POST` |
| Kling AI | Video Omni (nativo oficial) | `/omni-video/{model_id}` | `POST` |
| Kling AI | Borrador a video (nativo oficial) | `/draft-to-video/{model_id}` | `POST` |
| Kling AI | Consulta de estado de tarea (nativo oficial) | `/tasks` | `GET` |
| Google | Generación de contenido Gemini (nativo oficial) | `/v1/models/{model}:generateContent` | `POST` |
| Google | Generación en streaming Gemini (nativo oficial) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | Generación de contenido Gemini (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | Generación en streaming Gemini (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini Interactions (nativo oficial) | `/v1/interactions` | `POST` |
| Google | Gemini Interactions (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | Mensajes nativos de Claude | `/v1/messages` | `POST` |
| MiniMax | Messages compatible con Anthropic | `/anthropic/v1/messages` | `POST` |
| Vidu | Texto a video (nativo oficial) | `/ent/v2/text2video` | `POST` |
| Vidu | Imagen a video (nativo oficial) | `/ent/v2/img2video` | `POST` |
| Vidu | Video de fotograma inicial-final (nativo oficial) | `/ent/v2/start-end2video` | `POST` |
| Vidu | Video por referencia (nativo oficial) | `/ent/v2/reference2video` | `POST` |
| Vidu | Consulta de estado de tarea (nativo oficial) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | Generación de video (nativo oficial) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | Consulta de estado de tarea (nativo oficial) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | Generación de video (compatible Ark) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | Consulta de estado de tarea (compatible Ark) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |