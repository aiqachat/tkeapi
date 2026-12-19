# ตารางรวมปลายทางแบบเปิด (Open Endpoints)

ใช้คีย์ API ของแพลตฟอร์มนี้เพื่อเรียกปลายทางต่อไปนี้ได้เลย:

### 1. เส้นทางโปรโตคอล OpenAI
| ชื่อปลายทาง | เส้นทาง (Path) | เมธอดคำขอ | ประเภทโปรโตคอล |
| :--- | :--- | :--- | :--- |
| สนทนาแชท OpenAI | `/v1/chat/completions` | `POST` | รองรับ OpenAI |
| Responses | `/v1/responses` | `POST` | รองรับ OpenAI |
| เวกเตอร์ข้อความ (Embeddings) | `/v1/embeddings` | `POST` | รองรับ OpenAI |
| สร้างภาพ (Text2Image) | `/v1/images/generations` | `POST` | รองรับ OpenAI |
| แก้ไขภาพ (Image Edit) | `/v1/images/edits` | `POST` | รองรับ OpenAI |
| ส่งงานสร้างวิดีโอแบบอะซิงโครนัส | `/v1/video/generations` | `POST` | รองรับ OpenAI |
| ตรวจสอบสถานะงานวิดีโอแบบอะซิงโครนัส | `/v1/video/generations/{task_id}` | `GET` | รองรับ OpenAI |
| ยกเลิกงานวิดีโอแบบอะซิงโครนัส | `/v1/video/generations/{task_id}` | `DELETE` | รองรับ OpenAI |
| ส่งงานสร้าง 3D แบบอะซิงโครนัส | `/v1/3d/generations` | `POST` | รองรับ OpenAI |
| ตรวจสอบสถานะงาน 3D แบบอะซิงโครนัส | `/v1/3d/generations/{task_id}` | `GET` | รองรับ OpenAI |
| ยกเลิกงาน 3D แบบอะซิงโครนัส | `/v1/3d/generations/{task_id}` | `DELETE` | รองรับ OpenAI |
| สังเคราะห์เสียงจากข้อความ (Text-to-Speech) | `/v1/audio/speech` | `POST` | รองรับ OpenAI |
| สอบถามโควตาที่ใช้ได้ของโทเค็น | `/v1/balance` | `GET` | ข้อมูลบัญชี |
| Current Token Logs | `/v1/logs` | `GET` | Basic API |
| รายการโมเดลที่ใช้ได้ | `/v1/models` | `GET` | ข้อมูลบัญชี |

### 2. เส้นทาง Volcengine Ark (Volcengine)
| ชื่อปลายทาง | เส้นทาง (Path) | เมธอดคำขอ | ประเภทโปรโตคอล |
| :--- | :--- | :--- | :--- |
| สนทนาแชท (รองรับ OpenAI) | `/api/v3/chat/completions` | `POST` | Volcengine Ark |
| การตอบกลับแบบดั้งเดิม (Responses) | `/api/v3/responses` | `POST` | Volcengine Ark |
| เวกเตอร์มัลติโมดัล (Multimodal Embeddings) | `/api/v3/embeddings/multimodal` | `POST` | Volcengine Ark |
| สร้างภาพ (Generations) | `/api/v3/images/generations` | `POST` | Volcengine Ark |
| สร้างเสียง 1.5 (Seed Audio 1.5 Sync) | `/api/v3/contents/generations` | `POST` | Volcengine Ark |
| ส่งงานวิดีโอ / 3D แบบอะซิงโครนัส | `/api/v3/contents/generations/tasks` | `POST` | Volcengine Ark |
| ตรวจสอบงานวิดีโอ / 3D แบบอะซิงโครนัส | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | Volcengine Ark |
| ยกเลิกงานวิดีโอ / 3D แบบอะซิงโครนัส | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | Volcengine Ark |
| แปลงข้อความเป็นเสียง 3.0 (สตรีม JSONL) | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | Volcengine Ark |
| สังเคราะห์เสียงพูด (สตรีมข้อความ SSE) | `/api/v3/tts/unidirectional/sse` | `POST` | Volcengine Ark |
| สังเคราะห์เสียงพูด (ไบนารี Chunked) | `/api/v3/tts/unidirectional` | `POST` | Volcengine Ark |
| การสร้างเสียง (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | Volcengine Ark |
| ปรับปรุงความคมชัดวิดีโอ (มาตรฐาน/โปร) | `/api/v1/tools/enhance-video` | `POST` | Volcengine MediaKit |
| ปรับปรุงความคมชัดวิดีโอ (ความเร็วสูง) | `/api/v1/tools/enhance-video-fast` | `POST` | Volcengine MediaKit |
| ปรับปรุงความคมชัดวิดีโอ (โมเดลขนาดใหญ่) | `/api/v1/tools/enhance-video-generative` | `POST` | Volcengine MediaKit |
| ลบคำบรรยายออกจากวิดีโอ | `/api/v1/tools/erase-video-subtitle` | `POST` | Volcengine MediaKit |
| ตรวจสอบสถานะงานมีเดีย | `/api/v1/tasks/{task_id}` | `GET` | Volcengine MediaKit |

### 3. เส้นทางแบบดั้งเดิมของผู้ให้บริการรายอื่น
| ผู้ให้บริการ | ชื่อปลายทาง | เส้นทาง (Path) | เมธอดคำขอ |
| :--- | :--- | :--- | :--- |
| Alibaba Bailian | สร้างวิดีโอ Wan (ส่งคำขอ) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| Alibaba Bailian | งานสร้างภาพ Wan (ส่งคำขอ) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| Alibaba Bailian | ตรวจสอบงานแบบอะซิงโครนัส (ทั่วไป) | `/api/v1/tasks/{task_id}` | `GET` |
| Alibaba Bailian | เวกเตอร์ข้อความ | `/compatible-mode/v1/embeddings` | `POST` |
| Alibaba Bailian | จัดอันดับเอกสารใหม่ (Rerank) | `/compatible-api/v1/reranks` | `POST` |
| Alibaba Bailian | TTS / สร้างเสียง (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| Kling AI | สร้างวิดีโอจากข้อความ (แบบดั้งเดิมทางการ) | `/text-to-video/{model_id}` | `POST` |
| Kling AI | สร้างวิดีโอจากภาพ (แบบดั้งเดิมทางการ) | `/image-to-video/{model_id}` | `POST` |
| Kling AI | วิดีโอ Omni (แบบดั้งเดิมทางการ) | `/omni-video/{model_id}` | `POST` |
| Kling AI | แปลงตัวอย่างเป็นวิดีโอจริง (แบบดั้งเดิมทางการ) | `/draft-to-video/{model_id}` | `POST` |
| Kling AI | ตรวจสอบสถานะงาน (แบบดั้งเดิมทางการ) | `/tasks` | `GET` |
| Google | สร้างเนื้อหา Gemini (แบบดั้งเดิมทางการ) | `/v1/models/{model}:generateContent` | `POST` |
| Google | สร้างแบบสตรีม Gemini (แบบดั้งเดิมทางการ) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | สร้างเนื้อหา Gemini (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | สร้างแบบสตรีม Gemini (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | การโต้ตอบ Gemini Interactions (แบบดั้งเดิมทางการ) | `/v1/interactions` | `POST` |
| Google | การโต้ตอบ Gemini Interactions (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | ข้อความ Claude แบบดั้งเดิม | `/v1/messages` | `POST` |
| MiniMax | ข้อความที่เข้ากันได้กับ Anthropic | `/anthropic/v1/messages` | `POST` |
| Vidu | สร้างวิดีโอจากข้อความ (แบบดั้งเดิมทางการ) | `/ent/v2/text2video` | `POST` |
| Vidu | สร้างวิดีโอจากภาพ (แบบดั้งเดิมทางการ) | `/ent/v2/img2video` | `POST` |
| Vidu | สร้างวิดีโอจากเฟรมต้น-ท้าย (แบบดั้งเดิมทางการ) | `/ent/v2/start-end2video` | `POST` |
| Vidu | สร้างวิดีโอจากภาพอ้างอิง (แบบดั้งเดิมทางการ) | `/ent/v2/reference2video` | `POST` |
| Vidu | ตรวจสอบสถานะงาน (แบบดั้งเดิมทางการ) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | สร้างวิดีโอ (แบบดั้งเดิมทางการ) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | ตรวจสอบสถานะงาน (แบบดั้งเดิมทางการ) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | สร้างวิดีโอ (เข้ากันได้กับ Ark) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | ตรวจสอบสถานะงาน (เข้ากันได้กับ Ark) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |