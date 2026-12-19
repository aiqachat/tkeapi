# فيديو PixVerse V7

يدعم نموذج الفيديو PixVerse V7 (`pixverse-v7-jm`) تحويل النص إلى فيديو، والصورة إلى فيديو عبر الإطار الأول، والتوليد المرجعي متعدد الوسائط (صورة / فيديو / صوت) عبر البروتوكول غير المتزامن المتوافق مع OpenAI.

- **متوافق مع OpenAI**: الإرسال عبر `POST /v1/video/generations`، والاستعلام عبر `GET /v1/video/generations/{task_id}` (أو `GET /v1/tasks/{task_id}`)

> [!NOTE]
> - **المواصفات الافتراضية والنطاقات المدعومة**: القيم الافتراضية هي `resolution: "720p"` (`480p`، `720p`، `1080p`، `2k`؛ **لا يدعم `4k`**)، و`ratio: "16:9"` (`16:9`، `4:3`، `3:2`، `21:9`، `1:1`، `9:16`، `3:4`، `2:3`؛ **لا يدعم `adaptive`**)، و`duration: 5` (`4`–`60` ثانية صحيحة).
> - **قيود الأوضاع والوسائط**: **لا يدعم الإطار الأخير (`last_frame`)**. وضع الإطار الأول يقبل صورة واحدة فقط ولا يُمزج مع وسائط مرجعية. في `images` يُعامل رابط واحد عادي كـ `first_frame`، بينما يُعامل رابطان فأكثر أو الطلبات المصحوبة بـ `videos`/`audios` كـ `reference_image` (لإرسال صورة مرجعية واحدة بدون فيديو أو صوت مرّر `{ "url": "...", "role": "reference_image" }` صراحةً). إجمالي الوسائط المرجعية ≤ 40 (الصور ≤ 30؛ الفيديو ≤ 5 مقاطع مدة كل منها 3–30 ثانية والإجمالي ≤ 30 ثانية؛ الصوت ≤ 5 مقاطع مدة كل منها 3–30 ثانية والإجمالي < 30 ثانية ولا يُرسل منفرداً). يجب أن تسمح الروابط العامة بالتنزيل المباشر دون مصادقة.
> - **الفوترة ومدة الاحتفاظ**: تُحتسب التكلفة وفق `(مدة الإخراج + إجمالي مدة الفيديو المرجعي) × سعر الدقة` (الإطار الأول والصور والصوت المرجعي مجانية). عند إرفاق `videos` يتضمن كائن `usage` عند الاكتمال الحقول `input_video_duration` و`output_video_duration` وإجمالي `duration`. تبقى روابط النتيجة صالحة حتى 72 ساعة؛ بادر بتنزيلها فوراً.

---

## 1. إرسال مهمة توليد الفيديو (POST)

### A. النص إلى فيديو
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "غروب الشمس على شاطئ البحر والأمواج تتكسر على الصخور مع حركة كاميرا جانبية بطيئة وإضاءة سينمائية",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. الصورة إلى فيديو (الإطار الأول)
> يدعم صورة واحدة فقط للإطار الأول ولا يمكن دمجه مع صور مرجعية أو فيديو أو صوت (لا يدعم `last_frame`).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "تستدير الشخصية وتمشي نحو الكاميرا في ضوء النهار الطبيعي",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. مرجع متعدد الوسائط (صورة + فيديو + صوت)
> لا يمكن إرسال الصوت بمفرده؛ يجب إقرانه مع `images` أو `videos`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "استخدم الشخصية من الصورة المرجعية واتبع حركة الكاميرا من الفيديو المرجعي وإيقاع الصوت في شارع ليلي ممطر",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. الاستعلام عن نتيجة المهمة (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. مرجع المعاملات

| المعامل | النوع | مطلوب | الافتراضي | الوصف |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **نعم** | - | معرّف النموذج، مثل `pixverse-v7-jm` |
| `prompt` | `string` | **نعم** | - | نص الموجه حتى 20,000 حرف |
| `images` / `image_urls` | `array` | لا | - | الإطار الأول (صورة واحدة) أو صور مرجعية (≤ 30، رابط عام أو Base64)؛ رابط واحد يأخذ `first_frame` ورابطان+ أو مع `videos`/`audios` يأخذ `reference_image`؛ حدد `role: "reference_image"` لصورة مرجعية منفردة؛ لا يدعم `last_frame` |
| `videos` | `array` | لا | - | روابط HTTP/HTTPS عامة لمقاطع الفيديو المرجعية (≤ 5 مقاطع، 3–30 ثانية لكل مقطع، الإجمالي ≤ 30 ثانية) |
| `audios` | `array` | لا | - | روابط HTTP/HTTPS عامة للمقاطع الصوتية المرجعية (≤ 5 مقاطع، 3–30 ثانية لكل مقطع، الإجمالي < 30 ثانية؛ يتطلب `images` أو `videos`، غير مدفوع) |
| `resolution` | `string` | لا | `"720p"` | الدقة: `480p`، `720p`، `1080p`، `2k` (لا يدعم `4k`) |
| `ratio` | `string` | لا | `"16:9"` | نسبة الأبعاد: `16:9`، `4:3`، `3:2`، `21:9`، `1:1`، `9:16`، `3:4`، `2:3` (لا يدعم `adaptive`) |
| `duration` | `integer` | لا | `5` | مدة الإخراج بالثواني الصحيحة (`4`–`60`) |
| `callback_url` | `string` | لا | - | رابط webhook للإشعار عند الاكتمال (HTTPS متاح للعامة) |

---

## 4. أمثلة الاستجابة

**الإرسال**: `{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**مكتمل** (مثال: إخراج 8 ثوانٍ + فيديو مرجعي 6 ثوانٍ):
```json
{
  "id": "vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b",
  "object": "video.generation",
  "status": "completed",
  "created": 1783819200,
  "data": [{ "url": "https://example.com/output/pixverse_v7.mp4" }],
  "usage": {
    "SR": 720,
    "ratio": "9:16",
    "input_video_duration": 6,
    "output_video_duration": 8,
    "duration": 14
  }
}
```

قد يُرجع الاستعلام غير المتزامن `"status": "failed"` حتى مع HTTP 200؛ راجع [رموز أخطاء البوابة واستكشاف الأخطاء وإصلاحها]({{error_codes_href}}).