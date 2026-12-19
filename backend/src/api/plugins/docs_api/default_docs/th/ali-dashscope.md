# คู่มืออินเทอร์เฟซแบบดั้งเดิมของ Alibaba Bailian (DashScope)

เส้นทางที่เข้ากันได้กับ Alibaba Bailian สำหรับตัวอย่างที่เข้ากันได้กับ OpenAI โปรดดูที่ **`wan-image` (การสร้างภาพ Qwen)**, **`wan-video` (การสร้างวิดีโอ Wan)** และ **`happywan-video` (สร้างวิดีโอ HappyWan)** หน้านี้แสดงเฉพาะเส้นทางแบบดั้งเดิมและความสามารถอื่นๆ เท่านั้น [Image API](https://help.aliyun.com/zh/model-studio/developer-reference/text-to-image-api-reference) | [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference) | [Wan 3.0 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference)

### 1. เส้นทางแบบดั้งเดิมสำหรับภาพ / วิดีโอ
| ความสามารถ | เส้นทาง |
| :--- | :--- |
| ส่งคำขอสร้างภาพ | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| ส่งคำขอสร้างวิดีโอ | `POST /api/v1/services/aigc/video-generation/video-synthesis` (`happywan` / `happywan-prime` / `wan3.0-video`) |
| ตรวจสอบสถานะงาน | `GET /api/v1/tasks/{task_id}` |
| TTS / สร้างเสียง | `POST /api/v1/services/audio/tts/SpeechSynthesizer` (`qwen-audio-3.1-tts-flash` / `plus` / `next`) |

> ดูตัวอย่าง `curl` ตารางพารามิเตอร์ และรายการเสียง Qwen แบบเต็มได้ที่ **[เสียงและ TTS Qwen]({{doc:qwen-audio}})**

งานแบบอะซิงโครนัสต้องระบุส่วนหัวคำขอ `X-DashScope-Async: enable` เมื่อ Request Body มี `input`/`parameters` เกตเวย์จะส่งต่อโดยตรงตามต้นฉบับ

### 2. เวกเตอร์ข้อความ (Embeddings) และ Rerank
* **Embeddings**: `/compatible-mode/v1/embeddings` (`POST`) เช่น `text-embedding-v4`
* **Rerank**:
  * เส้นทางที่เข้ากันได้: `/compatible-api/v1/reranks` (เช่น qwen3-rerank)
  * เส้นทางแบบดั้งเดิม: `/api/v1/services/rerank/text-rerank/text-rerank` (เช่น gte-rerank-v2)
