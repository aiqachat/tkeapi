# Senarai Rujukan Titik Akhir Terbuka

Gunakan kunci API platform ini untuk memanggil titik akhir berikut:

### 1. Laluan Protokol OpenAI
| Nama Titik Akhir | Laluan (Path) | Kaedah | Jenis Protokol |
| :--- | :--- | :--- | :--- |
| Sembang OpenAI | `/v1/chat/completions` | `POST` | Serasi OpenAI |
| Responses | `/v1/responses` | `POST` | Serasi OpenAI |
| Pembenaman (Embeddings) | `/v1/embeddings` | `POST` | Serasi OpenAI |
| Penjanaan Imej (Text2Image) | `/v1/images/generations` | `POST` | Serasi OpenAI |
| Suntingan Imej (Image Edit) | `/v1/images/edits` | `POST` | Serasi OpenAI |
| Serahan Tugas Video Tak Segerak | `/v1/video/generations` | `POST` | Serasi OpenAI |
| Pertanyaan Status Tugas Video Tak Segerak | `/v1/video/generations/{task_id}` | `GET` | Serasi OpenAI |
| Pembatalan Tugas Video Tak Segerak | `/v1/video/generations/{task_id}` | `DELETE` | Serasi OpenAI |
| Serahan Tugas 3D Tak Segerak | `/v1/3d/generations` | `POST` | Serasi OpenAI |
| Pertanyaan Status Tugas 3D Tak Segerak | `/v1/3d/generations/{task_id}` | `GET` | Serasi OpenAI |
| Pembatalan Tugas 3D Tak Segerak | `/v1/3d/generations/{task_id}` | `DELETE` | Serasi OpenAI |
| Sintesis Teks ke Pertuturan (Text-to-Speech) | `/v1/audio/speech` | `POST` | Serasi OpenAI |
| Pertanyaan Kuota Tersedia Token | `/v1/balance` | `GET` | Maklumat Akaun |
| Current Token Logs | `/v1/logs` | `GET` | Basic API |
| Senarai Model Tersedia | `/v1/models` | `GET` | Maklumat Akaun |

### 2. Laluan Volcengine Ark (Volcengine)
| Nama Titik Akhir | Laluan (Path) | Kaedah | Jenis Protokol |
| :--- | :--- | :--- | :--- |
| Sembang Dialog (Serasi OpenAI) | `/api/v3/chat/completions` | `POST` | Volcengine Ark |
| Respons Asal (Responses) | `/api/v3/responses` | `POST` | Volcengine Ark |
| Pembenaman Multimodal (Multimodal Embeddings) | `/api/v3/embeddings/multimodal` | `POST` | Volcengine Ark |
| Penjanaan Imej (Generations) | `/api/v3/images/generations` | `POST` | Volcengine Ark |
| Penjanaan Audio 1.5 (Seed Audio 1.5 Segerak) | `/api/v3/contents/generations` | `POST` | Volcengine Ark |
| Serahan Tugas Video / 3D Tak Segerak | `/api/v3/contents/generations/tasks` | `POST` | Volcengine Ark |
| Pertanyaan Tugas Video / 3D Tak Segerak | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | Volcengine Ark |
| Pembatalan Tugas Video / 3D Tak Segerak | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | Volcengine Ark |
| Teks-ke-Pertuturan 3.0 (Strim JSONL) | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | Volcengine Ark |
| Sintesis Pertuturan (Strim Teks SSE) | `/api/v3/tts/unidirectional/sse` | `POST` | Volcengine Ark |
| Sintesis Pertuturan (Perduaan Chunked) | `/api/v3/tts/unidirectional` | `POST` | Volcengine Ark |
| Penjanaan Audio (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | Volcengine Ark |
| Peningkatan Kualiti Video (Piawai/Pro) | `/api/v1/tools/enhance-video` | `POST` | Volcengine MediaKit |
| Peningkatan Kualiti Video (Pantas) | `/api/v1/tools/enhance-video-fast` | `POST` | Volcengine MediaKit |
| Peningkatan Kualiti Video (Model Generatif) | `/api/v1/tools/enhance-video-generative` | `POST` | Volcengine MediaKit |
| Pemadaman Sari Kata Video | `/api/v1/tools/erase-video-subtitle` | `POST` | Volcengine MediaKit |
| Pertanyaan Status Tugas Media | `/api/v1/tasks/{task_id}` | `GET` | Volcengine MediaKit |

### 3. Laluan Asal Penyedia Lain
| Nama Penyedia | Nama Titik Akhir | Laluan (Path) | Kaedah |
| :--- | :--- | :--- | :--- |
| Alibaba Bailian | Penjanaan Video Wan (Serahan) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| Alibaba Bailian | Tugas Penjanaan Imej Wan (Serahan) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| Alibaba Bailian | Pertanyaan Tugas Tak Segerak (Umum) | `/api/v1/tasks/{task_id}` | `GET` |
| Alibaba Bailian | Pembenaman Teks | `/compatible-mode/v1/embeddings` | `POST` |
| Alibaba Bailian | Susun Semula Dokumen (Rerank) | `/compatible-api/v1/reranks` | `POST` |
| Alibaba Bailian | TTS / Jana Audio (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| Kling AI | Teks ke Video (Asal Rasmi) | `/text-to-video/{model_id}` | `POST` |
| Kling AI | Imej ke Video (Asal Rasmi) | `/image-to-video/{model_id}` | `POST` |
| Kling AI | Video Omni (Asal Rasmi) | `/omni-video/{model_id}` | `POST` |
| Kling AI | Draf ke Video (Asal Rasmi) | `/draft-to-video/{model_id}` | `POST` |
| Kling AI | Pertanyaan Status Tugas (Asal Rasmi) | `/tasks` | `GET` |
| Google | Penjanaan Kandungan Gemini (Asal Rasmi) | `/v1/models/{model}:generateContent` | `POST` |
| Google | Penjanaan Penstriman Gemini (Asal Rasmi) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | Penjanaan Kandungan Gemini (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | Penjanaan Penstriman Gemini (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | Interaksi Gemini Interactions (Asal Rasmi) | `/v1/interactions` | `POST` |
| Google | Interaksi Gemini Interactions (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | Mesej Asal Claude | `/v1/messages` | `POST` |
| MiniMax | Mesej Serasi Anthropic | `/anthropic/v1/messages` | `POST` |
| Vidu | Teks ke Video (Asal Rasmi) | `/ent/v2/text2video` | `POST` |
| Vidu | Imej ke Video (Asal Rasmi) | `/ent/v2/img2video` | `POST` |
| Vidu | Video Bingkai Mula-Akhir (Asal Rasmi) | `/ent/v2/start-end2video` | `POST` |
| Vidu | Video Rujukan (Asal Rasmi) | `/ent/v2/reference2video` | `POST` |
| Vidu | Pertanyaan Status Tugas (Asal Rasmi) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | Penjanaan Video (Asal Rasmi) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | Pertanyaan Status Tugas (Asal Rasmi) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | Penjanaan Video (Serasi Ark) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | Pertanyaan Status Tugas (Serasi Ark) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |