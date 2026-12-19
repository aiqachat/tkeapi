# 开放端点一览表

使用本平台 API 密钥即可调用以下端点：

### 1. OpenAI 协议路由
| 端点名称 | 路径 (Path) | 请求方式 | 协议类型 |
| :--- | :--- | :--- | :--- |
| OpenAI 聊天对话 | `/v1/chat/completions` | `POST` | OpenAI 兼容 |
| Responses | `/v1/responses` | `POST` | OpenAI 兼容 |
| 向量化 (Embeddings) | `/v1/embeddings` | `POST` | OpenAI 兼容 |
| 图像生成 (Text2Image) | `/v1/images/generations` | `POST` | OpenAI 兼容 |
| 图像编辑 (Image Edit) | `/v1/images/edits` | `POST` | OpenAI 兼容 |
| 异步视频任务提交 | `/v1/video/generations` | `POST` | OpenAI 兼容 |
| 异步视频任务状态查询 | `/v1/video/generations/{task_id}` | `GET` | OpenAI 兼容 |
| 异步视频任务取消 | `/v1/video/generations/{task_id}` | `DELETE` | OpenAI 兼容 |
| 异步 3D 任务提交 | `/v1/3d/generations` | `POST` | OpenAI 兼容 |
| 异步 3D 任务状态查询 | `/v1/3d/generations/{task_id}` | `GET` | OpenAI 兼容 |
| 异步 3D 任务取消 | `/v1/3d/generations/{task_id}` | `DELETE` | OpenAI 兼容 |
| 文本语音合成 (Text-to-Speech) | `/v1/audio/speech` | `POST` | OpenAI 兼容 |
| 令牌可用额度查询 | `/v1/balance` | `GET` | 账户信息 |
| 当前令牌调用日志 | `/v1/logs` | `GET` | 基础接口API |
| 可用模型列表 | `/v1/models` | `GET` | 账户信息 |

### 2. 火山引擎(方舟) (Volcengine) 路由
| 端点名称 | 路径 (Path) | 请求方式 | 协议类型 |
| :--- | :--- | :--- | :--- |
| 聊天对话 (OpenAI 兼容) | `/api/v3/chat/completions` | `POST` | 火山引擎(方舟) |
| 原生响应 (Responses) | `/api/v3/responses` | `POST` | 火山引擎(方舟) |
| 多模态向量化 (Multimodal Embeddings) | `/api/v3/embeddings/multimodal` | `POST` | 火山引擎(方舟) |
| 图像生成 (Generations) | `/api/v3/images/generations` | `POST` | 火山引擎(方舟) |
| 音频生成 1.5 (Seed Audio 1.5 同步) | `/api/v3/contents/generations` | `POST` | 火山引擎(方舟) |
| 异步视频 / 3D 任务提交 | `/api/v3/contents/generations/tasks` | `POST` | 火山引擎(方舟) |
| 异步视频 / 3D 任务查询 | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | 火山引擎(方舟) |
| 异步视频 / 3D 任务取消 | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | 火山引擎(方舟) |
| 语音合成 3.0 (JSONL 单向流) | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | 火山引擎(豆包语音) |
| 语音合成 (SSE 文本流) | `/api/v3/tts/unidirectional/sse` | `POST` | 火山引擎(方舟) |
| 语音合成 (Chunked 二进制) | `/api/v3/tts/unidirectional` | `POST` | 火山引擎(方舟) |
| 音频生成 (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | 火山引擎(方舟) |
| 视频画质增强 (标准/专业) | `/api/v1/tools/enhance-video` | `POST` | 火山 MediaKit |
| 视频画质增强 (极速版) | `/api/v1/tools/enhance-video-fast` | `POST` | 火山 MediaKit |
| 视频画质增强 (大模型版) | `/api/v1/tools/enhance-video-generative` | `POST` | 火山 MediaKit |
| 视频字幕擦除 | `/api/v1/tools/erase-video-subtitle` | `POST` | 火山 MediaKit |
| 媒体任务状态查询 | `/api/v1/tasks/{task_id}` | `GET` | 火山 MediaKit |

### 3. 其他厂商原生路由
| 厂商名称 | 端点名称 | 路径 (Path) | 请求方式 |
| :--- | :--- | :--- | :--- |
| 阿里百炼 | 万相视频生成 (提交) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| 阿里百炼 | 万相生图任务 (提交) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| 阿里百炼 | 异步任务查询 (通用) | `/api/v1/tasks/{task_id}` | `GET` |
| 阿里百炼 | 文本向量化 | `/compatible-mode/v1/embeddings` | `POST` |
| 阿里百炼 | 文档重排序 (Rerank) | `/compatible-api/v1/reranks` | `POST` |
| 阿里百炼 | 语音合成 / 音频生成 (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| 可灵 AI | 文生视频 (官方原生) | `/text-to-video/{model_id}` | `POST` |
| 可灵 AI | 图生视频 (官方原生) | `/image-to-video/{model_id}` | `POST` |
| 可灵 AI | Omni 视频 (官方原生) | `/omni-video/{model_id}` | `POST` |
| 可灵 AI | 样片生正片 (官方原生) | `/draft-to-video/{model_id}` | `POST` |
| 可灵 AI | 任务状态查询 (官方原生) | `/tasks` | `GET` |
| Google | Gemini 内容生成 (官方原生) | `/v1/models/{model}:generateContent` | `POST` |
| Google | Gemini 流式生成 (官方原生) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini 内容生成 (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | Gemini 流式生成 (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini Interactions 交互 (官方原生) | `/v1/interactions` | `POST` |
| Google | Gemini Interactions 交互 (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | Claude 原生消息 | `/v1/messages` | `POST` |
| MiniMax | Anthropic 兼容 Messages | `/anthropic/v1/messages` | `POST` |
| Vidu | 文生视频 (官方原生) | `/ent/v2/text2video` | `POST` |
| Vidu | 图生视频 (官方原生) | `/ent/v2/img2video` | `POST` |
| Vidu | 首尾帧生视频 (官方原生) | `/ent/v2/start-end2video` | `POST` |
| Vidu | 参考生视频 (官方原生) | `/ent/v2/reference2video` | `POST` |
| Vidu | 任务状态查询 (官方原生) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | 视频生成 (官方原生) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | 任务状态查询 (官方原生) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | 视频生成 (Ark 兼容) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | 任务状态查询 (Ark 兼容) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |