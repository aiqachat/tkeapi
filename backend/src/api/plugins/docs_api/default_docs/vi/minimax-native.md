# Hướng dẫn API Video gốc MiniMax

Nếu client của bạn đã sử dụng payload yêu cầu video chính thức của MiniMax, bạn có thể trỏ trực tiếp Base URL sang nền tảng này và tiếp tục dùng các endpoint cùng các trường nguyên bản của MiniMax. [API Tạo Video](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

### 1. Gửi tác vụ tạo video
* **Đường dẫn**: `/v2/video_generation`
* **Phương thức yêu cầu**: `POST`

Hỗ trợ mảng đa phương thức `content` chính thức, cùng các trường gốc như `resolution`, `ratio`, `duration`, `callback_url`, `aigc_watermark`, v.v.

### 2. Truy vấn trạng thái tác vụ
* **Đường dẫn**: `/v2/query/video_generation/{task_id}`
* **Phương thức yêu cầu**: `GET`

### 3. Lưu ý tương thích
* Nếu bạn sử dụng OpenAI SDK, hãy tiếp tục gọi qua `/v1/video/generations`
* Nếu bạn đã tích hợp SDK / request body chính thức của MiniMax, hãy gọi trực tiếp `/v2/video_generation`
* Cả hai lối vào đều dùng chung một hệ thống phân quyền mô hình, định tuyến kênh, tính phí và nhật ký