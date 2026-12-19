# Open Endpoints Reference

Use your platform API key to call the following endpoints:

### 1. OpenAI Protocol Routes
| Endpoint Name | Path | Method | Protocol Type |
| :--- | :--- | :--- | :--- |
| OpenAI Chat Completions | `/v1/chat/completions` | `POST` | OpenAI Compatible |
| Responses | `/v1/responses` | `POST` | OpenAI Compatible |
| Embeddings | `/v1/embeddings` | `POST` | OpenAI Compatible |
| Image Generation (Text2Image) | `/v1/images/generations` | `POST` | OpenAI Compatible |
| Image Editing (Image Edit) | `/v1/images/edits` | `POST` | OpenAI Compatible |
| Async Video Task Submit | `/v1/video/generations` | `POST` | OpenAI Compatible |
| Async Video Task Status | `/v1/video/generations/{task_id}` | `GET` | OpenAI Compatible |
| Async Video Task Cancel | `/v1/video/generations/{task_id}` | `DELETE` | OpenAI Compatible |
| Async 3D Task Submit | `/v1/3d/generations` | `POST` | OpenAI Compatible |
| Async 3D Task Status | `/v1/3d/generations/{task_id}` | `GET` | OpenAI Compatible |
| Async 3D Task Cancel | `/v1/3d/generations/{task_id}` | `DELETE` | OpenAI Compatible |
| Text-to-Speech | `/v1/audio/speech` | `POST` | OpenAI Compatible |
| Token Available Quota Query | `/v1/balance` | `GET` | Account Info |
| Current Token Logs | `/v1/logs` | `GET` | Basic API |
| Available Models List | `/v1/models` | `GET` | Account Info |

### 2. Volcengine Ark (Volcengine) Routes
| Endpoint Name | Path | Method | Protocol Type |
| :--- | :--- | :--- | :--- |
| Chat Completions (OpenAI Compatible) | `/api/v3/chat/completions` | `POST` | Volcengine Ark |
| Native Responses | `/api/v3/responses` | `POST` | Volcengine Ark |
| Multimodal Embeddings | `/api/v3/embeddings/multimodal` | `POST` | Volcengine Ark |
| Image Generation (Generations) | `/api/v3/images/generations` | `POST` | Volcengine Ark |
| Audio Generation 1.5 (Seed Audio 1.5 Sync) | `/api/v3/contents/generations` | `POST` | Volcengine Ark |
| Async Video / 3D Task Submit | `/api/v3/contents/generations/tasks` | `POST` | Volcengine Ark |
| Async Video / 3D Task Query | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | Volcengine Ark |
| Async Video / 3D Task Cancel | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | Volcengine Ark |
| Text-to-Speech 3.0 (JSONL Stream) | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | Volcengine Ark |
| Text-to-Speech (SSE Text Stream) | `/api/v3/tts/unidirectional/sse` | `POST` | Volcengine Ark |
| Text-to-Speech (Chunked Binary) | `/api/v3/tts/unidirectional` | `POST` | Volcengine Ark |
| Audio Generation (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | Volcengine Ark |
| Video Quality Enhancement (Standard/Pro) | `/api/v1/tools/enhance-video` | `POST` | Volcengine MediaKit |
| Video Quality Enhancement (Fast) | `/api/v1/tools/enhance-video-fast` | `POST` | Volcengine MediaKit |
| Video Quality Enhancement (Generative) | `/api/v1/tools/enhance-video-generative` | `POST` | Volcengine MediaKit |
| Video Subtitle Erasure | `/api/v1/tools/erase-video-subtitle` | `POST` | Volcengine MediaKit |
| Media Task Status Query | `/api/v1/tasks/{task_id}` | `GET` | Volcengine MediaKit |

### 3. Other Provider Native Routes
| Provider | Endpoint Name | Path | Method |
| :--- | :--- | :--- | :--- |
| Alibaba Bailian | Wan Video Generation (Submit) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| Alibaba Bailian | Wan Image Generation (Submit) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| Alibaba Bailian | Async Task Query (General) | `/api/v1/tasks/{task_id}` | `GET` |
| Alibaba Bailian | Text Embeddings | `/compatible-mode/v1/embeddings` | `POST` |
| Alibaba Bailian | Document Rerank | `/compatible-api/v1/reranks` | `POST` |
| Alibaba Bailian | TTS / Audio Gen (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| Kling AI | Text-to-Video (Official Native) | `/text-to-video/{model_id}` | `POST` |
| Kling AI | Image-to-Video (Official Native) | `/image-to-video/{model_id}` | `POST` |
| Kling AI | Omni Video (Official Native) | `/omni-video/{model_id}` | `POST` |
| Kling AI | Draft-to-Video (Official Native) | `/draft-to-video/{model_id}` | `POST` |
| Kling AI | Task Status Query (Official Native) | `/tasks` | `GET` |
| Google | Gemini Content Generation (Official Native) | `/v1/models/{model}:generateContent` | `POST` |
| Google | Gemini Streaming Generation (Official Native) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini Content Generation (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | Gemini Streaming Generation (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini Interactions (Official Native) | `/v1/interactions` | `POST` |
| Google | Gemini Interactions (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | Claude Native Messages | `/v1/messages` | `POST` |
| MiniMax | Anthropic-Compatible Messages | `/anthropic/v1/messages` | `POST` |
| Vidu | Text-to-Video (Official Native) | `/ent/v2/text2video` | `POST` |
| Vidu | Image-to-Video (Official Native) | `/ent/v2/img2video` | `POST` |
| Vidu | Start-End-to-Video (Official Native) | `/ent/v2/start-end2video` | `POST` |
| Vidu | Reference-to-Video (Official Native) | `/ent/v2/reference2video` | `POST` |
| Vidu | Task Status Query (Official Native) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | Video Generation (Official Native) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | Task Status Query (Official Native) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | Video Generation (Ark Compatible) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | Task Status Query (Ark Compatible) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |