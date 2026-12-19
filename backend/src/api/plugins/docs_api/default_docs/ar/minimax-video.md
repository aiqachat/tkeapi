# توليد الفيديو عبر MiniMax

متوافق مع OpenAI: `POST /v1/video/generations`. المسار الأصلي: `/v2/video_generation`. [واجهة برمجة تطبيقات توليد الفيديو](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

يدعم MiniMax H3 توليد الفيديو من النص، وتوليد الفيديو من صورتي الإطار الأول والأخير، وتوليد الفيديو بالاستناد إلى مراجع متعددة الوسائط (صور/فيديو/صوت). تتوفر الآن طريقتان للاستدعاء:

- متوافق مع OpenAI: الإرسال عبر `POST /v1/video/generations`، والاستطلاع عبر `GET /v1/video/generations/{task_id}`
- الأصلي الرسمي من MiniMax: الإرسال عبر `POST /v2/video_generation`، والاستطلاع عبر `GET /v2/query/video_generation/{task_id}`

> **أوضاع متعارضة**: لا يمكن الخلط بين وضع الإطار الأول/الأخير (`first_frame`/`last_frame`) ووضع التوليد بالمرجع (`reference_image`/`reference_video`/`reference_audio`).

---

## 1. التكامل المتوافق مع OpenAI (POST)

* **HTTP Method**: `POST`
* **مسار الطلب**: `https://{{domain}}/v1/video/generations`
* **ترويسة المصادقة**: `Authorization: Bearer sk-your_token`

### A. توليد الفيديو من النص

في حالة التوليد من النص، يكون الحقل `ratio` إلزامياً ولا يمكن أن تكون قيمته `adaptive`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "مقطع دعائي ملحمي لأوبرا الفضاء: تقف قائدة المركبة وحيدة أمام نافذة المراقبة بينما يقفز الأسطول عبر الفضاء بعيداً، وتهتز غرفة القيادة وتُترك هي في مكانها",
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. توليد الفيديو من الصورة (الإطار الأول / الإطار الأول والأخير)

صورة واحدة تُعتبر تلقائياً الإطار الأول؛ وصورتان تُعتبران الإطار الأول + الإطار الأخير. يمكنك أيضاً تحديد `role` صراحةً.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "تندفع الكاميرا نحو الشخصية في الخلفية بينما يتصاعد البخار بكثافة أكبر من وعاء الرامن، بحركة سلسة وطبيعية",
    "images": [
      "https://example.com/first_frame.png",
      "https://example.com/last_frame.png"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

مثال تحديد الدور صراحةً:

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "تستدير الشخصية ببطء وتبتسم مع تقدم خفيف للكاميرا",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "resolution": "768P",
    "duration": 6
  }'
```

### C. توليد الفيديو بالاستناد إلى صور متعددة

استخدم `role: "reference_image"` (يمكن استخدام الحقل المكافئ `type`). لا يمكن تمرير الإطار الأول والأخير في وضع التوليد بالمرجع.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "بالاستناد إلى مظهر الشخصية في الصورة الأولى ومشهد المقهى في الصورة الثانية، حركة كاميرا رافعة سلسة بينما تحمل الشخصية القهوة وتجلس",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/cafe.png", "role": "reference_image" }
    ],
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. التوليد المرجعي متعدد الوسائط (صورة + فيديو + صوت)

يتطلب صورة مرجعية واحدة أو مقطع فيديو مرجعياً واحداً على الأقل؛ لا يمكن تمرير الصوت وحده.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "تقول الشخصية: سر مع الريح، وعش اللحظة. يتبع الطابع الصوتي الصوت المرجعي، وتتبَع الحركة الفيديو المرجعي",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": [
      "https://example.com/motion_ref.mp4"
    ],
    "audios": [
      "https://example.com/voice_ref.mp3"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

---

## 2. نتيجة الاستطلاع المتوافقة مع OpenAI (GET)

* **مسار الطلب**: `/v1/video/generations/{task_id}` أو `/v1/tasks/{task_id}`

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. أمثلة المسار الأصلي الرسمي من MiniMax

تُعد المسارات الأصلية مثالية للعملاء المتكاملين بالفعل مع حزمة SDK الرسمية أو حمولات الطلبات لـ MiniMax؛ ما عليك سوى استبدال Base URL والمصادقة دون الحاجة لإعادة صياغة الطلب إلى تنسيق OpenAI المتوافق.

### A. إرسال المهمة عبر المسار الأصلي

* **مسار الطلب**: `/v2/video_generation`

```bash
curl -X POST https://{{domain}}/v2/video_generation \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "content": [
      { "type": "text", "text": "ليلة ممطرة بأضواء النيون في المدينة، تتقدم الكاميرا ببطء بينما يستدير الشخص لينظر نحو العدسة" },
      { "type": "image_url", "image_url": { "url": "https://example.com/first_frame.png" }, "role": "first_frame" }
    ],
    "resolution": "2K",
    "duration": 5,
    "aigc_watermark": true
  }'
```

### B. الاستعلام عن المهمة عبر المسار الأصلي

* **مسار الطلب**: `/v2/query/video_generation/{task_id}`

```bash
curl -X GET https://{{domain}}/v2/query/video_generation/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 4. قاموس المعاملات الكامل

| اسم المعامل | النوع | إلزامي | القيمة الافتراضية | الوصف والقيود |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **نعم** | - | نموذج الفيديو؛ الحالي على قناة V2 هو `MiniMax-H3` (يُرجى الرجوع إلى اسم النموذج الفعلي المدرج في المنصة). |
| `prompt` | `string` | إلزامي في وضع OpenAI المتوافق | - | الوصف النصي. يُستخدم عند الاستدعاء عبر المسار المتوافق مع OpenAI. |
| `images` / `image_urls` | `array` | لا | - | روابط الصور أو كائنات `{url, role}`. الافتراضي: صورة واحدة ← `first_frame`، صورتان ← الإطار الأول/الأخير، 3 فأكثر ← `reference_image`. الأدوار المتاحة: `first_frame`/`last_frame`/`reference_image` (الحقل `type` مكافئ). الحد الأقصى 9 صور مرجعية. |
| `videos` | `array` | لا | - | روابط أو كائنات الفيديو المرجعي؛ الافتراضي `role=reference_video`، بحد أقصى 3 مقاطع، مدة المقطع الواحد نحو 2–15 ثانية، وإجمالي المدة ≤15 ثانية. |
| `audios` | `array` | لا | - | الصوت المرجعي؛ الافتراضي `role=reference_audio`، بحد أقصى 3 مقاطع؛ لا يمكن استخدامه كمرجع وحيد. |
| `content` | `array` | موصى به للمسار الأصلي | - | مصفوفة متعددة الوسائط؛ لها الأولوية على الحقول المسطحة عند وجودهما معاً. مثالية للمسار الأصلي الرسمي من MiniMax. |
| `resolution` | `string` | **نعم*** | - | `768P` أو `2K`. |
| `duration` | `integer` | **نعم*** | - | مدة الفيديو بالثواني؛ الخيارات `4`–`15`. |
| `ratio` | `string` | مشروط | - | إلزامي وغير `adaptive` للتوليد من النص: `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`. للتوليد من الصورة يتحدد حسب الصورة المدخلة (`adaptive`). اختياري للتوليد بالمرجع، والافتراضي `adaptive`. |
| `watermark` / `aigc_watermark` | `boolean` | لا | `false` | `true` مع علامة مائية / `false` بدونها (الحقلان متكافئان). |
| `callback_url` | `string` | لا | - | عنوان URL لاستدعاء حالة المهمة الراجع (Callback). |

\* يرجى تمرير `resolution` / `duration` بشكل صريح.

---

## 5. مثال نتيجة الاستجابة

* **استجابة إرسال المهمة**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **استجابة نتيجة الاستعلام (مكتمل)**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/minimax_h3.mp4"
    }
  ]
}
```
