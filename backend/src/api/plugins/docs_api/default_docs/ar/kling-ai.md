# دليل البروتوكول الأصلي لـ Kling AI

مسارات البروتوكول الأصلي الرسمي لـ Kling. استدعِها باستخدام مفتاح API الخاص بك على المنصة. [واجهة برمجة تطبيقات توليد الصور](https://klingai.com/document-api/apiReference/model/OmniImage) | [واجهة برمجة تطبيقات توليد الفيديو](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. واجهات نماذج الفيديو (أصلية رسمية)
* **تحويل النص إلى فيديو**: `/text-to-video/{model_id}` (`POST`)
* **تحويل الصورة إلى فيديو**: `/image-to-video/{model_id}` (`POST`)
* **فيديو Omni بالمرجع**: `/omni-video/{model_id}` (`POST`)
* **تحويل المسودة إلى فيديو نهائي**: `/draft-to-video/{model_id}` (`POST`)
* **الاستعلام عن حالة المهمة**: `/tasks?task_ids={task_id}` (`GET`)

*ملاحظة: تدعم واجهة الاستعلام فحص حالة مهمة واحدة أو عدة مهام دفعة واحدة عبر معامل الاستعلام في URL `task_ids`.*

### 2. أمثلة Kling 4.5 (`kling-4.5`) الأصلية
يدعم النص، وإطار البداية/النهاية، وتحويل المسودة (`1080p` للنهائي، `480p` مسودة دون الحاجة لمعامل `draft`، المدة `4`–`45` ثانية، النسب `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`؛ دون صور/فيديو/صوت مرجعي). راجع OpenAI في [توليد الفيديو عبر Kling]({{doc:kling-video}}).

* **تحويل النص إلى فيديو** (`POST /text-to-video/kling-4.5`؛ تعيين `resolution: "480p"` ينشئ مسودة):
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **تحويل الصورة إلى فيديو / إطار البداية والنهاية** (`POST /image-to-video/kling-4.5`؛ وضع `prompt` داخل `contents` دون `aspect_ratio`):
```bash
curl -X POST https://{{domain}}/image-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      { "type": "prompt", "text": "A person walks naturally into a garden with soft light" },
      { "type": "first_frame", "url": "https://example.com/first.png" },
      { "type": "last_frame", "url": "https://example.com/last.png" }
    ],
    "settings": { "duration": 5, "resolution": "1080p" }
  }'
```

* **تحويل المسودة إلى فيديو نهائي (`1080p`)** (`POST /draft-to-video/kling-4.5`؛ يؤخذ `draft_id` من `/tasks` في `data[0].outputs[0].id` أو `id` المهمة):
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **الاستعلام عن حالة المهمة** (`GET /tasks?task_ids={task_id}`، يعيد صيغة Kling الرسمية `code: 0` و`data[0].outputs[]` و`usage.output_duration`):
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. واجهات نماذج الصور
* **توليد الصور القياسي من النص/الصورة**: `/v1/images/generations` (`POST`)
* **توليد صورة من عدة صور**: `/v1/images/multi-image2image` (`POST`)
* **توليد الصور Omni**: `/v1/images/omni-image` (`POST`)
* **الاستعلام عن حالة المهمة**: `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. مراجع الوثائق الرسمية لـ Kling
للاطلاع على مخططات حمولة الطلب التفصيلية (مثل التحكم في الكاميرا `camera_control`، ونسبة العرض إلى الارتفاع `aspect_ratio`، وصور إطار البداية والنهاية، إلخ)، يرجى الرجوع إلى المواصفات الرسمية. انتقل إلى الوثائق الرسمية من هنا:
* [مواصفات Kling 4.5 نص إلى فيديو](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [مواصفات Kling 4.5 صورة إلى فيديو](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [مواصفات Kling 4.5 مسودة إلى فيديو](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [المواصفات الرسمية لـ Kling OmniVideo](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [المواصفات الرسمية لـ Kling OmniImage](https://klingai.com/document-api/apiReference/model/OmniImage)