# Panduan API Natif Video MiniMax

Jika klien anda sudah menggunakan muatan permintaan video rasmi MiniMax, halakan Base URL anda ke platform ini dan teruskan menggunakan titik akhir dan medan natif MiniMax. [API Penjanaan Video](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

### 1. Hantar Tugasan Video
* **Laluan**: `/v2/video_generation`
* **Kaedah Permintaan**: `POST`

Menyokong tatasusunan multimodal `content` rasmi, serta parameter natif seperti `resolution`, `ratio`, `duration`, `callback_url`, `aigc_watermark`, dan lain-lain.

### 2. Semak Status Tugasan
* **Laluan**: `/v2/query/video_generation/{task_id}`
* **Kaedah Permintaan**: `GET`

### 3. Nota Keserasian
* Jika anda menggunakan OpenAI SDK, teruskan menggunakan `/v1/video/generations`
* Jika anda telah menyepadukan SDK rasmi / badan permintaan MiniMax, gunakan `/v2/video_generation` secara terus
* Kedua-dua kaedah akses berkongsi kebenaran model, penghalaan saluran, pengebilan dan log yang sama