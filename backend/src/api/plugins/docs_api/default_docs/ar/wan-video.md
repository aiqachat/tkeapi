# توليد الفيديو عبر WAN

متوافق مع OpenAI: `POST /v1/video/generations`. المسار الأصلي: `/api/v1/services/aigc/video-generation/video-synthesis`. [واجهة برمجة تطبيقات توليد الفيديو](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_3_1_0.204b56c3vDOeBa&scm=20140722.H_3049634._.OR_help-T_cn~zh-V_1)

- الإرسال: `POST /v1/video/generations`
- الاستطلاع: `GET /v1/video/generations/{task_id}` أو `GET /v1/tasks/{task_id}`

> **أوضاع متعارضة**: لا يمكن الخلط بين إطاري البداية والنهاية (`first_frame` / `last_frame`) والأصول المرجعية (`reference_*`, `file`, `link`).

---

## 1. التكامل المتوافق مع OpenAI (POST)

* **المسار**: `https://{{domain}}/v1/video/generations`
* **المصادقة**: `Authorization: Bearer sk-your_token`

### A. توليد الفيديو من النص

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "كلب غولدن ريتريفر يركض وسط أوراق الخريف الذهبية، حركة بطيئة سينمائية، ضوء الشمس يتسلل عبر الأشجار",
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. توليد الفيديو من الصورة (الإطار الأول / الإطار الأول والأخير)

صورة واحدة ← الإطار الأول؛ صورتان ← الإطار الأول والأخير. يمكنك أيضاً التحديد الصريح عبر `{ "url", "role" }` (يمكن كتابة `role` كـ `type`).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "تتقدم الكاميرا ببطء بينما يستدير الشخص بشكل طبيعي، إضاءة وظلال متناسقة",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "720P",
    "duration": 5
  }'
```

### C. توليد الفيديو بالاستناد إلى صور متعددة

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "مظهر الشخصية من الصورة الأولى ومشهد الشارع من الصورة الثانية، لقطة تتبع سلسة، تمشي الشخصية بشكل طبيعي",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/street.png", "role": "reference_image" }
    ],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. مرجع متعدد الوسائط (صورة + فيديو + صوت)

يتطلب صورة مرجعية واحدة أو فيديو مرجعياً واحداً على الأقل؛ **لا يُدعم الصوت وحده**.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "تتبع حركات الشخصية الفيديو المرجعي مع تطابق حركة الشفاه مع الصوت المرجعي",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/voice_ref.mp3"],
    "resolution": "1080P",
    "duration": 5
  }'
```

### E. مرجع ملف / رابط صفحة ويب

`files` و`links` هما حقلان مسطحان موسّعان لـ OpenAI؛ يرتبطان افتراضياً بالدورين `file` و`link`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "توليد فيديو شرحي استناداً إلى المستند المرجعي ومحتوى صفحة المنتج",
    "files": ["https://example.com/brief.pdf"],
    "links": ["https://example.com/product-page"],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

---

## 2. نتيجة الاستطلاع (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. قاموس المعاملات المتوافق مع OpenAI

| المعامل | النوع | مطلوب | الوصف |
| :--- | :--- | :---: | :--- |
| `model` | `string` | نعم | مثل `wan3.0-video` |
| `prompt` | `string` | نعم | الوصف النصي |
| `images` / `image_urls` | `array` | لا | راجع «تنسيقات الوسائط» وجدول الأدوار (`role`) أدناه |
| `videos` | `array` | لا | فيديوهات مرجعية؛ الدور الافتراضي `reference_video` |
| `audios` | `array` | لا | صوت مرجعي؛ الدور الافتراضي `reference_audio`؛ لا يمكن استخدامه كمرجع وحيد |
| `files` | `array` | لا | روابط الملفات المرجعية؛ الدور الافتراضي `file` |
| `links` | `array` | لا | روابط صفحات الويب المرجعية؛ الدور الافتراضي `link` |
| `resolution` / `size` | `string` | لا | مستوى الدقة: `480P` / `720P` / `1080P` (يُحوّل `size` تلقائياً إلى أحرف كبيرة) |
| `ratio` | `string` | لا | نسبة الأبعاد: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` |
| `duration` | `integer` | لا | المدة (ثوانٍ صحيحة، مثل `5`، `10`، الافتراضي `5`) |

**تنسيقات الوسائط** (ينطبق على `images` / `videos` / `audios` / `files` / `links`):

- سلسلة نصية لرابط URL خالص: `"https://..."`
- كائن مع الدور: `{ "url": "https://...", "role": "reference_image" }` (يمكن كتابة `role` كـ `type`)

**الدور (`role`) الافتراضي لـ `images` حسب العدد** (عند عدم التحديد صراحةً):

| العدد | الدور (`role`) الافتراضي |
| :--- | :--- |
| 1 | `first_frame` |
| 2 | `first_frame` + `last_frame` |
| 3+ | الكل `reference_image` |

**جميع قيم `role`**:

| role | الحقل المصدر | الوصف |
| :--- | :--- | :--- |
| `first_frame` | `images` / `image_urls` | الإطار الأول |
| `last_frame` | `images` / `image_urls` | الإطار الأخير |
| `reference_image` | `images` / `image_urls` | صورة مرجعية |
| `reference_video` | `videos` | فيديو مرجعي (الافتراضي لـ Wan) |
| `reference_audio` | `audios` | صوت مرجعي |
| `file` | `files` | ملف مرجعي |
| `link` | `links` | صفحة ويب مرجعية |

---

## 4. المسارات الأصلية لـ Alibaba Bailian (موجز)

| القدرة | المسار |
| :--- | :--- |
| إرسال فيديو | `POST /api/v1/services/aigc/video-generation/video-synthesis` |
| الاستعلام عن المهمة | `GET /api/v1/tasks/{task_id}` |

تُمرّر الحمولات التي تحتوي بالفعل على البنية الرسمية `input` / `parameters` كما هي؛ تتطلب المهام غير المتزامنة الترويسة `X-DashScope-Async: enable`.

---

## 5. أمثلة الاستجابة

**الإرسال**:

```json
{
  "id": "video_task_001",
  "task_id": "video_task_001",
  "status": "pending"
}
```

**الاكتمال**:

```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/wan_video.mp4" }]
}
```

قد يُرجع الاستطلاع غير المتزامن `"status": "failed"` حتى مع HTTP 200؛ راجع [رموز أخطاء البوابة واستكشاف الأخطاء وإصلاحها]({{error_codes_href}}).
