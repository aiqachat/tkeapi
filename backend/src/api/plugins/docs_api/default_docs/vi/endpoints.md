# Danh sách các Endpoint Mở

Sử dụng Khóa API của nền tảng này để gọi các endpoint sau:

### 1. Tuyến giao thức OpenAI
| Tên Endpoint | Đường dẫn (Path) | Phương thức | Loại giao thức |
| :--- | :--- | :--- | :--- |
| Trò chuyện OpenAI | `/v1/chat/completions` | `POST` | Tương thích OpenAI |
| Responses | `/v1/responses` | `POST` | Tương thích OpenAI |
| Nhúng văn bản (Embeddings) | `/v1/embeddings` | `POST` | Tương thích OpenAI |
| Tạo ảnh (Text2Image) | `/v1/images/generations` | `POST` | Tương thích OpenAI |
| Chỉnh sửa ảnh (Image Edit) | `/v1/images/edits` | `POST` | Tương thích OpenAI |
| Gửi tác vụ video bất đồng bộ | `/v1/video/generations` | `POST` | Tương thích OpenAI |
| Truy vấn trạng thái tác vụ video bất đồng bộ | `/v1/video/generations/{task_id}` | `GET` | Tương thích OpenAI |
| Hủy tác vụ video bất đồng bộ | `/v1/video/generations/{task_id}` | `DELETE` | Tương thích OpenAI |
| Gửi tác vụ 3D bất đồng bộ | `/v1/3d/generations` | `POST` | Tương thích OpenAI |
| Truy vấn trạng thái tác vụ 3D bất đồng bộ | `/v1/3d/generations/{task_id}` | `GET` | Tương thích OpenAI |
| Hủy tác vụ 3D bất đồng bộ | `/v1/3d/generations/{task_id}` | `DELETE` | Tương thích OpenAI |
| Tổng hợp giọng nói từ văn bản (Text-to-Speech) | `/v1/audio/speech` | `POST` | Tương thích OpenAI |
| Truy vấn hạn mức khả dụng của Token | `/v1/balance` | `GET` | Thông tin tài khoản |
| Current Token Logs | `/v1/logs` | `GET` | Basic API |
| Danh sách mô hình khả dụng | `/v1/models` | `GET` | Thông tin tài khoản |

### 2. Tuyến Volcengine Ark (Volcengine)
| Tên Endpoint | Đường dẫn (Path) | Phương thức | Loại giao thức |
| :--- | :--- | :--- | :--- |
| Trò chuyện (Tương thích OpenAI) | `/api/v3/chat/completions` | `POST` | Volcengine Ark |
| Phản hồi gốc (Responses) | `/api/v3/responses` | `POST` | Volcengine Ark |
| Nhúng đa phương thức (Multimodal Embeddings) | `/api/v3/embeddings/multimodal` | `POST` | Volcengine Ark |
| Tạo ảnh (Generations) | `/api/v3/images/generations` | `POST` | Volcengine Ark |
| Tạo âm thanh 1.5 (Seed Audio 1.5 Sync) | `/api/v3/contents/generations` | `POST` | Volcengine Ark |
| Gửi tác vụ video / 3D bất đồng bộ | `/api/v3/contents/generations/tasks` | `POST` | Volcengine Ark |
| Truy vấn tác vụ video / 3D bất đồng bộ | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | Volcengine Ark |
| Hủy tác vụ video / 3D bất đồng bộ | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | Volcengine Ark |
| Tổng hợp giọng nói 3.0 (Luồng JSONL) | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | Volcengine Ark |
| Tổng hợp giọng nói (Luồng văn bản SSE) | `/api/v3/tts/unidirectional/sse` | `POST` | Volcengine Ark |
| Tổng hợp giọng nói (Nhị phân Chunked) | `/api/v3/tts/unidirectional` | `POST` | Volcengine Ark |
| Tạo âm thanh (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | Volcengine Ark |
| Nâng cao chất lượng video (Tiêu chuẩn/Chuyên nghiệp) | `/api/v1/tools/enhance-video` | `POST` | Volcengine MediaKit |
| Nâng cao chất lượng video (Tốc độ cao) | `/api/v1/tools/enhance-video-fast` | `POST` | Volcengine MediaKit |
| Nâng cao chất lượng video (Phiên bản mô hình lớn) | `/api/v1/tools/enhance-video-generative` | `POST` | Volcengine MediaKit |
| Xóa phụ đề video | `/api/v1/tools/erase-video-subtitle` | `POST` | Volcengine MediaKit |
| Truy vấn trạng thái tác vụ media | `/api/v1/tasks/{task_id}` | `GET` | Volcengine MediaKit |

### 3. Tuyến gốc của các nhà cung cấp khác
| Nhà cung cấp | Tên Endpoint | Đường dẫn (Path) | Phương thức |
| :--- | :--- | :--- | :--- |
| Alibaba Bailian | Tạo video Wan (Gửi tác vụ) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| Alibaba Bailian | Tạo ảnh Wan (Gửi tác vụ) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| Alibaba Bailian | Truy vấn tác vụ bất đồng bộ (Chung) | `/api/v1/tasks/{task_id}` | `GET` |
| Alibaba Bailian | Nhúng văn bản | `/compatible-mode/v1/embeddings` | `POST` |
| Alibaba Bailian | Xếp hạng lại tài liệu (Rerank) | `/compatible-api/v1/reranks` | `POST` |
| Alibaba Bailian | TTS / Tạo âm thanh (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| Kling AI | Tạo video từ văn bản (Chính thức gốc) | `/text-to-video/{model_id}` | `POST` |
| Kling AI | Tạo video từ ảnh (Chính thức gốc) | `/image-to-video/{model_id}` | `POST` |
| Kling AI | Video Omni (Chính thức gốc) | `/omni-video/{model_id}` | `POST` |
| Kling AI | Nháp sang video chính (Chính thức gốc) | `/draft-to-video/{model_id}` | `POST` |
| Kling AI | Truy vấn trạng thái tác vụ (Chính thức gốc) | `/tasks` | `GET` |
| Google | Tạo nội dung Gemini (Chính thức gốc) | `/v1/models/{model}:generateContent` | `POST` |
| Google | Tạo nội dung Gemini dạng luồng (Chính thức gốc) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | Tạo nội dung Gemini (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | Tạo nội dung Gemini dạng luồng (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | Tương tác Gemini Interactions (Chính thức gốc) | `/v1/interactions` | `POST` |
| Google | Tương tác Gemini Interactions (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | Tin nhắn gốc Claude | `/v1/messages` | `POST` |
| MiniMax | Messages tương thích Anthropic | `/anthropic/v1/messages` | `POST` |
| Vidu | Tạo video từ văn bản (Chính thức gốc) | `/ent/v2/text2video` | `POST` |
| Vidu | Tạo video từ ảnh (Chính thức gốc) | `/ent/v2/img2video` | `POST` |
| Vidu | Tạo video từ khung hình đầu cuối (Chính thức gốc) | `/ent/v2/start-end2video` | `POST` |
| Vidu | Tạo video theo tham chiếu (Chính thức gốc) | `/ent/v2/reference2video` | `POST` |
| Vidu | Truy vấn trạng thái tác vụ (Chính thức gốc) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | Tạo video (Chính thức gốc) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | Truy vấn trạng thái tác vụ (Chính thức gốc) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | Tạo video (Tương thích Ark) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | Truy vấn trạng thái tác vụ (Tương thích Ark) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |