# فيديو HappyWan

تدعم نماذج الفيديو الشاملة من Alibaba Bailian `happywan` (القياسي) و`happywan-prime` (السريع) دقة `480P`–`1080P` ومدة حتى `45s` مع صوت، وتشمل النص إلى فيديو، الإطارات المفتاحية، المرجع متعدد الوسائط، التحرير والتمديد. المرجع الرسمي: [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference).

- **متوافق مع OpenAI (موصى به)**: الإرسال `POST /v1/video/generations`؛ الاستطلاع `GET /v1/video/generations/{task_id}` (أو `/v1/tasks/{task_id}`)
- **التمرير الأصلي Bailian**: الإرسال `POST /api/v1/services/aigc/video-generation/video-synthesis` (ترويسة `X-DashScope-Async: enable`)؛ الاستطلاع `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **الافتراضي والحدود**: `1080P`، `duration: -1` (تكيفي أو `2`–`45`)، `ratio: "adaptive"`، `audio: true` (نفس السعر مع/بدون صوت)، `output_format: "mp4"`؛ الحدود: صور ≤ 50، فيديو ≤ 10، صوت ≤ 10.
> - **الاستبعاد وتعيين الصورة المفردة**: لا يُخلط `first_frame` / `last_frame` مع `reference_*`. عند وجود فيديو/صوت أو `reference_task_type` (`reference` / `edit` / `extend`) تتحول الصورة الواحدة تلقائيًا إلى `reference_image`.

---

## 1. تكامل متوافق مع OpenAI (POST)

### A. النص إلى فيديو
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "قطة صغيرة تركض فوق سطح مضاء بنور القمر مع أضواء نيون بعيدة، لقطة سينمائية",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. إطارات البداية والنهاية (مع إرجاع الإطار الأخير)
> رابط واحد = `first_frame`، رابطان+ = `reference_image`؛ لإطاري البداية والنهاية حدد `role`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "تتقدم الكاميرا من حقل أزهار نحو غروب ذهبي فوق بحر الغيوم",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. مرجع متعدد الوسائط (صورة + فيديو + صوت)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "حركة الفيديو 1 مع شخصية الصورة 1 ومشهد الصورة 2 بمزامنة الصوت 1",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. تحرير الفيديو وتمديده
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "حوّل الفيديو 1 إلى رسوم بالصلصال مع الحفاظ على الحركة والصوت الأصلي",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **التمديد**: غيّر `reference_task_type` إلى `"extend"` وأبقِ `ratio: "adaptive"` مع تمرير `videos` فقط.

---

## 2. استطلاع النتيجة (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. مرجع المعاملات

| المعامل | النوع | مطلوب | الافتراضي | الوصف |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **نعم** | - | `happywan` (قياسي) أو `happywan-prime` (سريع) |
| `prompt` | `string` | لا | - | نص الوصف (مطلوب عند غياب `media`) |
| `images` / `image_urls` | `array` | لا | - | روابط أو `{url, role}` (≤ 50؛ رابط واحد = `first_frame`، رابطان+ = `reference_image`) |
| `videos` / `audios` | `array` | لا | - | روابط فيديو / صوت مرجعي (≤ 10 لكل نوع؛ `reference_video` / `reference_audio`) |
| `reference_task_type` | `string` | لا | `"auto"` | `auto`، `reference`، `edit` (`duration=-1`, `ratio="adaptive"`)، `extend` (`ratio="adaptive"`, `videos` فقط) |
| `resolution` / `size` | `string` | لا | `"1080P"` | `480P`، `720P`، `1080P` |
| `ratio` | `string` | لا | `"adaptive"` | `adaptive`، `16:9`، `9:16`، `4:3`، `3:4`، `1:1`، `21:9` |
| `duration` | `integer` | لا | `-1` | `-1` (تكيفي) أو عدد صحيح `2`–`45` ثانية |
| `audio` / `generate_audio` | `boolean` | لا | `true` | `true` توليد مسار صوتي / `false` صامت (نفس السعر) |
| `output_format` | `string` | لا | `"mp4"` | `mp4` أو `mov` |
| `return_last_frame` | `boolean` | لا | `false` | `true` إرجاع رابط JPEG للإطار الأخير / `false` عدم الإرجاع |
| `watermark` / `seed` | `bool/int` | لا | `false/-` | `watermark`: `true` مع علامة مائية / `false` بدونها؛ `seed`: عدد صحيح للبذرة العشوائية |

---

## 4. التمرير الأصلي Bailian (ترحيل SDK)

عملاء DashScope SDK: **استبدل Base URL بـ `https://{{domain}}`** مع رمزك (الاستعلام عبر `GET /api/v1/tasks/{task_id}`):

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "مشهد رقص شارع يجمع شخصية الصورة 1 وحركة الفيديو 1",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. أمثلة الاستجابة

**الإرسال**: `{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**الاكتمال**:
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

قد يُرجع الاستطلاع غير المتزامن `"status": "failed"` حتى مع HTTP 200؛ راجع [رموز أخطاء البوابة واستكشاف الأخطاء وإصلاحها]({{error_codes_href}}).
