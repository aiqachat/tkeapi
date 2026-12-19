# مرجع نقاط النهاية المفتوحة

يمكنك استدعاء نقاط النهاية التالية باستخدام مفتاح API الخاص بك على المنصة:

### 1. مسارات بروتوكول OpenAI
| اسم نقطة النهاية | المسار (Path) | طريقة الطلب | نوع البروتوكول |
| :--- | :--- | :--- | :--- |
| محادثة OpenAI | `/v1/chat/completions` | `POST` | متوافق مع OpenAI |
| Responses | `/v1/responses` | `POST` | متوافق مع OpenAI |
| التضمينات (Embeddings) | `/v1/embeddings` | `POST` | متوافق مع OpenAI |
| توليد الصور (Text2Image) | `/v1/images/generations` | `POST` | متوافق مع OpenAI |
| تعديل الصور (Image Edit) | `/v1/images/edits` | `POST` | متوافق مع OpenAI |
| إرسال مهمة فيديو غير متزامنة | `/v1/video/generations` | `POST` | متوافق مع OpenAI |
| الاستعلام عن حالة مهمة فيديو غير متزامنة | `/v1/video/generations/{task_id}` | `GET` | متوافق مع OpenAI |
| إلغاء مهمة فيديو غير متزامنة | `/v1/video/generations/{task_id}` | `DELETE` | متوافق مع OpenAI |
| إرسال مهمة 3D غير متزامنة | `/v1/3d/generations` | `POST` | متوافق مع OpenAI |
| الاستعلام عن حالة مهمة 3D غير متزامنة | `/v1/3d/generations/{task_id}` | `GET` | متوافق مع OpenAI |
| إلغاء مهمة 3D غير متزامنة | `/v1/3d/generations/{task_id}` | `DELETE` | متوافق مع OpenAI |
| تحويل النص إلى كلام (Text-to-Speech) | `/v1/audio/speech` | `POST` | متوافق مع OpenAI |
| الاستعلام عن الحصة المتاحة للمفتاح | `/v1/balance` | `GET` | معلومات الحساب |
| Current Token Logs | `/v1/logs` | `GET` | Basic API |
| قائمة النماذج المتاحة | `/v1/models` | `GET` | معلومات الحساب |

### 2. مسارات Volcengine Ark
| اسم نقطة النهاية | المسار (Path) | طريقة الطلب | نوع البروتوكول |
| :--- | :--- | :--- | :--- |
| المحادثة (متوافق مع OpenAI) | `/api/v3/chat/completions` | `POST` | Volcengine Ark |
| الاستجابات الأصلية (Responses) | `/api/v3/responses` | `POST` | Volcengine Ark |
| التضمينات متعددة الوسائط (Multimodal Embeddings) | `/api/v3/embeddings/multimodal` | `POST` | Volcengine Ark |
| توليد الصور (Generations) | `/api/v3/images/generations` | `POST` | Volcengine Ark |
| توليد الصوت 1.5 (Seed Audio 1.5 متزامن) | `/api/v3/contents/generations` | `POST` | Volcengine Ark |
| إرسال مهمة فيديو / 3D غير متزامنة | `/api/v3/contents/generations/tasks` | `POST` | Volcengine Ark |
| الاستعلام عن مهمة فيديو / 3D غير متزامنة | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | Volcengine Ark |
| إلغاء مهمة فيديو / 3D غير متزامنة | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | Volcengine Ark |
| تحويل النص إلى كلام 3.0 (تدفق JSONL) | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | Volcengine Ark |
| تحويل النص إلى كلام (تدفق نصوص SSE) | `/api/v3/tts/unidirectional/sse` | `POST` | Volcengine Ark |
| تحويل النص إلى كلام (ثنائي مجزأ Chunked) | `/api/v3/tts/unidirectional` | `POST` | Volcengine Ark |
| توليد الصوت (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | Volcengine Ark |
| تحسين جودة الفيديو (قياسي/احترافي) | `/api/v1/tools/enhance-video` | `POST` | Volcengine MediaKit |
| تحسين جودة الفيديو (فائق السرعة) | `/api/v1/tools/enhance-video-fast` | `POST` | Volcengine MediaKit |
| تحسين جودة الفيديو (النماذج التوليدية) | `/api/v1/tools/enhance-video-generative` | `POST` | Volcengine MediaKit |
| مسح ترجمة الفيديو | `/api/v1/tools/erase-video-subtitle` | `POST` | Volcengine MediaKit |
| الاستعلام عن حالة مهمة الوسائط | `/api/v1/tasks/{task_id}` | `GET` | Volcengine MediaKit |

### 3. مسارات أصلية لمزودين آخرين
| اسم المزود | اسم نقطة النهاية | المسار (Path) | طريقة الطلب |
| :--- | :--- | :--- | :--- |
| Alibaba Bailian | توليد فيديو Wan (إرسال) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| Alibaba Bailian | توليد صور Wan (إرسال) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| Alibaba Bailian | الاستعلام عن المهام غير المتزامنة (عام) | `/api/v1/tasks/{task_id}` | `GET` |
| Alibaba Bailian | التضمينات النصية | `/compatible-mode/v1/embeddings` | `POST` |
| Alibaba Bailian | إعادة ترتيب المستندات (Rerank) | `/compatible-api/v1/reranks` | `POST` |
| Alibaba Bailian | TTS / توليد الصوت (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| Kling AI | تحويل النص إلى فيديو (أصلي رسمي) | `/text-to-video/{model_id}` | `POST` |
| Kling AI | تحويل الصورة إلى فيديو (أصلي رسمي) | `/image-to-video/{model_id}` | `POST` |
| Kling AI | فيديو Omni (أصلي رسمي) | `/omni-video/{model_id}` | `POST` |
| Kling AI | تحويل المسودة إلى فيديو (أصلي رسمي) | `/draft-to-video/{model_id}` | `POST` |
| Kling AI | الاستعلام عن حالة المهام (أصلي رسمي) | `/tasks` | `GET` |
| Google | توليد محتوى Gemini (أصلي رسمي) | `/v1/models/{model}:generateContent` | `POST` |
| Google | التوليد المتدفق لـ Gemini (أصلي رسمي) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | توليد محتوى Gemini (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | التوليد المتدفق لـ Gemini (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | تفاعلات Gemini Interactions (أصلي رسمي) | `/v1/interactions` | `POST` |
| Google | تفاعلات Gemini Interactions (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | رسائل Claude الأصلية | `/v1/messages` | `POST` |
| MiniMax | رسائل متوافقة مع Anthropic | `/anthropic/v1/messages` | `POST` |
| Vidu | تحويل النص إلى فيديو (أصلي رسمي) | `/ent/v2/text2video` | `POST` |
| Vidu | تحويل الصورة إلى فيديو (أصلي رسمي) | `/ent/v2/img2video` | `POST` |
| Vidu | تحويل إطار البداية والنهاية إلى فيديو (أصلي رسمي) | `/ent/v2/start-end2video` | `POST` |
| Vidu | تحويل الصورة المرجعية إلى فيديو (أصلي رسمي) | `/ent/v2/reference2video` | `POST` |
| Vidu | الاستعلام عن حالة المهام (أصلي رسمي) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | توليد الفيديو (أصلي رسمي) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | الاستعلام عن حالة المهام (أصلي رسمي) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | توليد الفيديو (متوافق مع Ark) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | الاستعلام عن حالة المهام (متوافق مع Ark) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |