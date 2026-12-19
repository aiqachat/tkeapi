# Referência de Endpoints Abertos

Use a chave de API desta plataforma para chamar os seguintes endpoints:

### 1. Rotas do Protocolo OpenAI
| Nome do Endpoint | Caminho (Path) | Método | Tipo de Protocolo |
| :--- | :--- | :--- | :--- |
| Chat Completions OpenAI | `/v1/chat/completions` | `POST` | Compatível com OpenAI |
| Responses | `/v1/responses` | `POST` | Compatível com OpenAI |
| Embeddings | `/v1/embeddings` | `POST` | Compatível com OpenAI |
| Geração de Imagem (Text2Image) | `/v1/images/generations` | `POST` | Compatível com OpenAI |
| Edição de Imagem (Image Edit) | `/v1/images/edits` | `POST` | Compatível com OpenAI |
| Envio de Tarefa de Vídeo Assíncrona | `/v1/video/generations` | `POST` | Compatível com OpenAI |
| Consulta de Status de Tarefa de Vídeo Assíncrona | `/v1/video/generations/{task_id}` | `GET` | Compatível com OpenAI |
| Cancelamento de Tarefa de Vídeo Assíncrona | `/v1/video/generations/{task_id}` | `DELETE` | Compatível com OpenAI |
| Envio de Tarefa de 3D Assíncrona | `/v1/3d/generations` | `POST` | Compatível com OpenAI |
| Consulta de Status de Tarefa de 3D Assíncrona | `/v1/3d/generations/{task_id}` | `GET` | Compatível com OpenAI |
| Cancelamento de Tarefa de 3D Assíncrona | `/v1/3d/generations/{task_id}` | `DELETE` | Compatível com OpenAI |
| Síntese de Voz (Text-to-Speech) | `/v1/audio/speech` | `POST` | Compatível com OpenAI |
| Consulta de Cota Disponível do Token | `/v1/balance` | `GET` | Informações da Conta |
| Current Token Logs | `/v1/logs` | `GET` | Basic API |
| Lista de Modelos Disponíveis | `/v1/models` | `GET` | Informações da Conta |

### 2. Rotas Volcengine Ark (Volcengine)
| Nome do Endpoint | Caminho (Path) | Método | Tipo de Protocolo |
| :--- | :--- | :--- | :--- |
| Chat Completions (Compatível com OpenAI) | `/api/v3/chat/completions` | `POST` | Volcengine Ark |
| Respostas Nativas (Responses) | `/api/v3/responses` | `POST` | Volcengine Ark |
| Embeddings Multimodais | `/api/v3/embeddings/multimodal` | `POST` | Volcengine Ark |
| Geração de Imagem (Generations) | `/api/v3/images/generations` | `POST` | Volcengine Ark |
| Geração de Áudio 1.5 (Seed Audio 1.5 Sync) | `/api/v3/contents/generations` | `POST` | Volcengine Ark |
| Envio de Tarefa de Vídeo / 3D Assíncrona | `/api/v3/contents/generations/tasks` | `POST` | Volcengine Ark |
| Consulta de Tarefa de Vídeo / 3D Assíncrona | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | Volcengine Ark |
| Cancelamento de Tarefa de Vídeo / 3D Assíncrona | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | Volcengine Ark |
| Texto para Fala 3.0 (Fluxo JSONL) | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | Volcengine Ark |
| Síntese de Voz (Fluxo de Texto SSE) | `/api/v3/tts/unidirectional/sse` | `POST` | Volcengine Ark |
| Síntese de Voz (Binário Chunked) | `/api/v3/tts/unidirectional` | `POST` | Volcengine Ark |
| Geração de Áudio (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | Volcengine Ark |
| Aprimoramento de Qualidade de Vídeo (Padrão/Pro) | `/api/v1/tools/enhance-video` | `POST` | Volcengine MediaKit |
| Aprimoramento de Qualidade de Vídeo (Rápido) | `/api/v1/tools/enhance-video-fast` | `POST` | Volcengine MediaKit |
| Aprimoramento de Qualidade de Vídeo (Generativo) | `/api/v1/tools/enhance-video-generative` | `POST` | Volcengine MediaKit |
| Remoção de Legendas de Vídeo | `/api/v1/tools/erase-video-subtitle` | `POST` | Volcengine MediaKit |
| Consulta de Status de Tarefa de Mídia | `/api/v1/tasks/{task_id}` | `GET` | Volcengine MediaKit |

### 3. Rotas Nativas de Outros Provedores
| Provedor | Nome do Endpoint | Caminho (Path) | Método |
| :--- | :--- | :--- | :--- |
| Alibaba Bailian | Geração de Vídeo Wan (Envio) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| Alibaba Bailian | Geração de Imagem Wan (Envio) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| Alibaba Bailian | Consulta de Tarefa Assíncrona (Geral) | `/api/v1/tasks/{task_id}` | `GET` |
| Alibaba Bailian | Embeddings de Texto | `/compatible-mode/v1/embeddings` | `POST` |
| Alibaba Bailian | Reordenação de Documentos (Rerank) | `/compatible-api/v1/reranks` | `POST` |
| Alibaba Bailian | TTS / Áudio Gen (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| Kling AI | Texto para Vídeo (Nativo Oficial) | `/text-to-video/{model_id}` | `POST` |
| Kling AI | Imagem para Vídeo (Nativo Oficial) | `/image-to-video/{model_id}` | `POST` |
| Kling AI | Vídeo Omni (Nativo Oficial) | `/omni-video/{model_id}` | `POST` |
| Kling AI | Rascunho para Vídeo (Nativo Oficial) | `/draft-to-video/{model_id}` | `POST` |
| Kling AI | Consulta de Status de Tarefa (Nativo Oficial) | `/tasks` | `GET` |
| Google | Geração de Conteúdo Gemini (Nativo Oficial) | `/v1/models/{model}:generateContent` | `POST` |
| Google | Geração em Streaming Gemini (Nativo Oficial) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | Geração de Conteúdo Gemini (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | Geração em Streaming Gemini (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | Interações Gemini (Nativo Oficial) | `/v1/interactions` | `POST` |
| Google | Interações Gemini (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | Mensagens Nativas do Claude | `/v1/messages` | `POST` |
| MiniMax | Messages Compatível com Anthropic | `/anthropic/v1/messages` | `POST` |
| Vidu | Texto para Vídeo (Nativo Oficial) | `/ent/v2/text2video` | `POST` |
| Vidu | Imagem para Vídeo (Nativo Oficial) | `/ent/v2/img2video` | `POST` |
| Vidu | Vídeo de Quadro Inicial-Final (Nativo Oficial) | `/ent/v2/start-end2video` | `POST` |
| Vidu | Vídeo por Referência (Nativo Oficial) | `/ent/v2/reference2video` | `POST` |
| Vidu | Consulta de Status de Tarefa (Nativo Oficial) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | Geração de Vídeo (Nativo Oficial) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | Consulta de Status de Tarefa (Nativo Oficial) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | Geração de Vídeo (Compatível Ark) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | Consulta de Status de Tarefa (Compatível Ark) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |