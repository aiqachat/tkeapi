# دليل واجهة برمجة التطبيقات الأصلية لـ Alibaba Bailian (DashScope)

مسارات متوافقة مع Alibaba Bailian. للاطلاع على أمثلة متوافقة مع OpenAI راجع مقالات **`wan-image` (توليد صور Qwen)** و**`wan-video` (توليد فيديو Wan)** و**`happywan-video` (فيديو HappyWan)**؛ تسرد هذه الصفحة المسارات الأصلية والقدرات الأخرى فقط. [واجهة برمجة تطبيقات توليد الصور](https://help.aliyun.com/zh/model-studio/developer-reference/text-to-image-api-reference) | [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference) | [Wan 3.0 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference)

### 1. المسارات الأصلية للصور / الفيديو
| القدرة | المسار |
| :--- | :--- |
| إرسال صورة | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| إرسال فيديو | `POST /api/v1/services/aigc/video-generation/video-synthesis` (`happywan` / `happywan-prime` / `wan3.0-video`) |
| الاستعلام عن المهمة | `GET /api/v1/tasks/{task_id}` |
| TTS / توليد الصوت | `POST /api/v1/services/audio/tts/SpeechSynthesizer` (`qwen-audio-3.1-tts-flash` / `plus` / `next`) |

> أمثلة `curl` الكاملة وجداول المعاملات ودليل أصوات Qwen في **[الصوت و TTS Qwen]({{doc:qwen-audio}})**.

تتطلب المهام غير المتزامنة ترويسة الطلب `X-DashScope-Async: enable`. عند احتواء جسم الطلب على `input`/`parameters` تمرره البوابة كما هو.

### 2. التضمينات النصية (Embeddings) وإعادة الترتيب (Rerank)
* **التضمينات**: `/compatible-mode/v1/embeddings` (`POST`)، مثل `text-embedding-v4`
* **إعادة الترتيب (Rerank)**:
  * المسار المتوافق: `/compatible-api/v1/reranks` (مثل qwen3-rerank)
  * المسار الأصلي: `/api/v1/services/rerank/text-rerank/text-rerank` (مثل gte-rerank-v2)
