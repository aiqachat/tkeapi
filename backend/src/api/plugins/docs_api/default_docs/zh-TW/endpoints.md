# 開放端點一覽表

使用本平台 API 金鑰即可呼叫以下端點：

### 1. OpenAI 協定路由
| 端點名稱 | 路徑 (Path) | 請求方式 | 協定類型 |
| :--- | :--- | :--- | :--- |
| OpenAI 聊天對話 | `/v1/chat/completions` | `POST` | OpenAI 相容 |
| Responses | `/v1/responses` | `POST` | OpenAI 相容 |
| 向量化 (Embeddings) | `/v1/embeddings` | `POST` | OpenAI 相容 |
| 影像生成 (Text2Image) | `/v1/images/generations` | `POST` | OpenAI 相容 |
| 影像編輯 (Image Edit) | `/v1/images/edits` | `POST` | OpenAI 相容 |
| 非同步影片任務提交 | `/v1/video/generations` | `POST` | OpenAI 相容 |
| 非同步影片任務狀態查詢 | `/v1/video/generations/{task_id}` | `GET` | OpenAI 相容 |
| 非同步影片任務取消 | `/v1/video/generations/{task_id}` | `DELETE` | OpenAI 相容 |
| 非同步 3D 任務提交 | `/v1/3d/generations` | `POST` | OpenAI 相容 |
| 非同步 3D 任務狀態查詢 | `/v1/3d/generations/{task_id}` | `GET` | OpenAI 相容 |
| 非同步 3D 任務取消 | `/v1/3d/generations/{task_id}` | `DELETE` | OpenAI 相容 |
| 文字語音合成 (Text-to-Speech) | `/v1/audio/speech` | `POST` | OpenAI 相容 |
| 權杖可用額度查詢 | `/v1/balance` | `GET` | 帳戶資訊 |
| 目前權杖呼叫日誌 | `/v1/logs` | `GET` | 基礎介面API |
| 可用模型清單 | `/v1/models` | `GET` | 帳戶資訊 |

### 2. 火山引擎(方舟) (Volcengine) 路由
| 端點名稱 | 路徑 (Path) | 請求方式 | 協定類型 |
| :--- | :--- | :--- | :--- |
| 聊天對話 (OpenAI 相容) | `/api/v3/chat/completions` | `POST` | 火山引擎(方舟) |
| 原生回應 (Responses) | `/api/v3/responses` | `POST` | 火山引擎(方舟) |
| 多模態向量化 (Multimodal Embeddings) | `/api/v3/embeddings/multimodal` | `POST` | 火山引擎(方舟) |
| 影像生成 (Generations) | `/api/v3/images/generations` | `POST` | 火山引擎(方舟) |
| 音訊生成 1.5 (Seed Audio 1.5 同步) | `/api/v3/contents/generations` | `POST` | 火山引擎(方舟) |
| 非同步影片 / 3D 任務提交 | `/api/v3/contents/generations/tasks` | `POST` | 火山引擎(方舟) |
| 非同步影片 / 3D 任務查詢 | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | 火山引擎(方舟) |
| 非同步影片 / 3D 任務取消 | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | 火山引擎(方舟) |
| 語音合成 3.0 (JSONL 單向串流) | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | 火山引擎(豆包語音) |
| 語音合成 (SSE 文字串流) | `/api/v3/tts/unidirectional/sse` | `POST` | 火山引擎(方舟) |
| 語音合成 (Chunked 二進位) | `/api/v3/tts/unidirectional` | `POST` | 火山引擎(方舟) |
| 音訊生成 (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | 火山引擎(方舟) |
| 影片畫質增強 (標準/專業) | `/api/v1/tools/enhance-video` | `POST` | 火山 MediaKit |
| 影片畫質增強 (極速版) | `/api/v1/tools/enhance-video-fast` | `POST` | 火山 MediaKit |
| 影片畫質增強 (大模型版) | `/api/v1/tools/enhance-video-generative` | `POST` | 火山 MediaKit |
| 影片字幕擦除 | `/api/v1/tools/erase-video-subtitle` | `POST` | 火山 MediaKit |
| 媒體任務狀態查詢 | `/api/v1/tasks/{task_id}` | `GET` | 火山 MediaKit |

### 3. 其他廠商原生路由
| 廠商名稱 | 端點名稱 | 路徑 (Path) | 請求方式 |
| :--- | :--- | :--- | :--- |
| 阿里百煉 | 萬相影片生成 (提交) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| 阿里百煉 | 萬相生圖任務 (提交) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| 阿里百煉 | 非同步任務查詢 (通用) | `/api/v1/tasks/{task_id}` | `GET` |
| 阿里百煉 | 文字向量化 | `/compatible-mode/v1/embeddings` | `POST` |
| 阿里百煉 | 文件重排序 (Rerank) | `/compatible-api/v1/reranks` | `POST` |
| 阿里百煉 | 語音合成 / 音訊生成 (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| 可靈 AI | 文生影片 (官方原生) | `/text-to-video/{model_id}` | `POST` |
| 可靈 AI | 圖生影片 (官方原生) | `/image-to-video/{model_id}` | `POST` |
| 可靈 AI | Omni 影片 (官方原生) | `/omni-video/{model_id}` | `POST` |
| 可靈 AI | 樣片生正片 (官方原生) | `/draft-to-video/{model_id}` | `POST` |
| 可靈 AI | 任務狀態查詢 (官方原生) | `/tasks` | `GET` |
| Google | Gemini 內容生成 (官方原生) | `/v1/models/{model}:generateContent` | `POST` |
| Google | Gemini 串流生成 (官方原生) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini 內容生成 (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | Gemini 串流生成 (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini Interactions 互動 (官方原生) | `/v1/interactions` | `POST` |
| Google | Gemini Interactions 互動 (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | Claude 原生訊息 | `/v1/messages` | `POST` |
| MiniMax | Anthropic 相容 Messages | `/anthropic/v1/messages` | `POST` |
| Vidu | 文生影片 (官方原生) | `/ent/v2/text2video` | `POST` |
| Vidu | 圖生影片 (官方原生) | `/ent/v2/img2video` | `POST` |
| Vidu | 首尾幀生影片 (官方原生) | `/ent/v2/start-end2video` | `POST` |
| Vidu | 參考生影片 (官方原生) | `/ent/v2/reference2video` | `POST` |
| Vidu | 任務狀態查詢 (官方原生) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | 影片生成 (官方原生) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | 任務狀態查詢 (官方原生) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | 影片生成 (Ark 相容) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | 任務狀態查詢 (Ark 相容) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |