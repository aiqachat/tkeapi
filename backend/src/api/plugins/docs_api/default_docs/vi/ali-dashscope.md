# Hướng dẫn API Gốc Alibaba Bailian (DashScope)

Các đường dẫn tương thích Alibaba Bailian. Xem ví dụ tương thích OpenAI tại **`wan-image` (Tạo ảnh Qwen)**, **`wan-video` (Tạo video WAN)** và **`happywan-video` (Tạo video HappyWan)**; trang này chỉ liệt kê các đường dẫn gốc và các năng lực khác. [API Tạo ảnh](https://help.aliyun.com/zh/model-studio/developer-reference/text-to-image-api-reference) | [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference) | [Wan 3.0 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference)

### 1. Đường dẫn gốc Hình ảnh / Video
| Năng lực | Đường dẫn |
| :--- | :--- |
| Gửi tạo ảnh | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Gửi tạo video | `POST /api/v1/services/aigc/video-generation/video-synthesis` (`happywan` / `happywan-prime` / `wan3.0-video`) |
| Truy vấn tác vụ | `GET /api/v1/tasks/{task_id}` |
| TTS / Tạo âm thanh | `POST /api/v1/services/audio/tts/SpeechSynthesizer` (`qwen-audio-3.1-tts-flash` / `plus` / `next`) |

> Xem ví dụ `curl`, bảng tham số và danh mục giọng đọc Qwen tại **[Âm thanh & TTS Qwen]({{doc:qwen-audio}})**.

Các tác vụ bất đồng bộ yêu cầu header `X-DashScope-Async: enable`. Khi nội dung yêu cầu chứa `input`/`parameters`, cổng Gateway sẽ chuyển tiếp nguyên trạng.

### 2. Nhúng văn bản (Embeddings) và Rerank
* **Embeddings**: `/compatible-mode/v1/embeddings` (`POST`), ví dụ `text-embedding-v4`
* **Rerank**:
  * Đường dẫn tương thích: `/compatible-api/v1/reranks` (ví dụ: qwen3-rerank)
  * Đường dẫn gốc: `/api/v1/services/rerank/text-rerank/text-rerank` (ví dụ: gte-rerank-v2)
