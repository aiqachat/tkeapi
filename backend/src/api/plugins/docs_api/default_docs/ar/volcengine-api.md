# دليل واجهة برمجة التطبيقات الأصلية لـ Volcengine Ark

إذا كان عميلك يستخدم بالفعل مسارات طلبات Volcengine Ark، فوجّه Base URL إلى هذه المنصة واستخدم مفتاح API الخاص بهذه المنصة—دون الحاجة إلى إعادة صياغة حمولات الطلبات إلى تنسيق OpenAI.

### 1. المحادثة والاستجابات الأصلية (Chat & Responses)
* **نقطة نهاية المحادثة**: `/api/v3/chat/completions`
* **نقطة نهاية الاستجابات الأصلية**: `/api/v3/responses`
* **طريقة الطلب**: `POST`

يدعم حمولة طلب Volcengine Ark. لمواصفات المعاملات، راجع [الوثائق الرسمية لـ Volcengine Ark](https://www.volcengine.com/docs/82379/1298454). [واجهة المحادثة والاستجابات](https://www.volcengine.com/docs/82379/1298454)

### 2. واجهة توليد الصور الأصلية (Image Generations)
* **نقطة النهاية**: `/api/v3/images/generations`
* **طريقة الطلب**: `POST`

يُوصى بالإصدار السريع `doubao-seedream-5-0-flash-260915` أو الإصدار الدقيق `doubao-seedream-5-0-pro-260628` (كلاهما يدعم الصورة الواحدة عالية الدقة وتفكيك الطبقات `layer_decomposition` وقناة ألفا `background`). **ملاحظة: يدعم كل من Flash وPro الصور الفردية فقط، ولا يدعمان توليد مجموعات الصور و`sequential_image_generation` (ممنوع ضبطهما وإلا سيظهر خطأ)**؛ لتوليد مجموعات الصور استخدم `doubao-seedream-5-0-260128`. تجد أجسام الطلبات حسب السيناريو في مقال «توليد الصور عبر doubao-seedream». [واجهة توليد الصور](https://www.volcengine.com/docs/82379/1541523)

### 3. مهام توليد الفيديو الأصلية (Video Studio)
* **إرسال مهمة**: `/api/v3/contents/generations/tasks` (`POST`)
* **الاستعلام عن حالة المهمة**: `/api/v3/contents/generations/tasks/{task_id}` (`GET`)
* **إلغاء/حذف مهمة**: `/api/v3/contents/generations/tasks/{task_id}` (`DELETE`)
* **عرض سجل المهام**: `/api/v3/contents/generations/tasks` (`GET`)

يُوصى بـ `doubao-seedance-2-5`. قيم `role` في `content`: `first_frame` / `last_frame` / `reference_image` / `reference_video` / `reference_audio`. [واجهة توليد الفيديو](https://www.volcengine.com/docs/82379/1520757)

2.5: المدة `4`–`30` أو `-1`؛ للوسائط المتعددة استخدم `omni_reference_task_type` (`auto`/`edit`/`extend`)؛ و`output_format` هو `mp4`/`mov`. يتطلب التحرير `ratio=adaptive` و`duration=-1`؛ ويتطلب الإطار الأول/التمديد `ratio=adaptive`. تجد أجسام الطلبات حسب السيناريو في مقال «توليد الفيديو عبر Seedance»، بينما توجد النماذج الأقدم مثل 2.0 في نهاية ذلك المقال.

```json
{
  "model": "doubao-seedance-2-5",
  "content": [
    {"type": "text", "text": "الشخصية من الصورة تمشي في شارع بعد المطر"},
    {"type": "image_url", "image_url": {"url": "https://example.com/ref.png"}, "role": "reference_image"}
  ],
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```

### 4. تحويل النص إلى كلام وتوليد الصوت (TTS & Audio)
* **توليد الصوت 1.5 (متزامن)**: `/api/v3/contents/generations` (`POST`) — `doubao-seed-audio-1-5-261128` (Bearer)؛ نص، مراجع صوت/صورة/فيديو، فصل مسارات (`separate_audio`)، دبلجة 30 لغة (`dubbing_video`)؛ الفوترة بالدقيقة عبر `usage.duration_ms` بـ 4 شرائح (0 عند الفشل).
* **TTS 3.0 (بث JSONL)**: `/api/v3/text-to-speech/{voice_id}/streaming` (`POST`) — `doubao-seed-tts-3.0` (`X-Api-Key` / Bearer)؛ صوت 3.0 في المسار مع `instructions` والطوابع الزمنية؛ الفوترة بالأحرف (الصينية=2، غيرها=1).
* **TTS 2.0 (SSE / Chunked)**: `/api/v3/tts/unidirectional/sse` · `/api/v3/tts/unidirectional` (`POST`) — توثيق `X-Api-Key` وتحديد النموذج عبر `X-Api-Resource-Id` أو `model`؛ يُعيد إطارات JSON بترميز Base64.
* **توليد الصوت 1.0 (متزامن)**: `/api/v3/tts/create` (`POST`) — `seed-audio-1.0` (`X-Api-Key` / Bearer)؛ تجب الإشارة لـ `references` بالترتيب `@音频1`–`@音频3`، والصورة لا تجتمع مع الصوت؛ الفوترة بالثانية عبر `original_duration`.

> [!TIP]
> للصوت الثنائي المباشر استخدم `/v1/audio/speech`؛ أمثلة `curl` الكاملة والمعاملات وقواعد `@音频N` في **[صوتيات Doubao]({{doc:volc-audio}})**.

### 5. واجهة التضمينات متعددة الوسائط (Multimodal Embeddings)
* **نقطة النهاية**: `/api/v3/embeddings/multimodal` (`POST`)

متوافقة بالكامل مع حمولة طلب Volcengine Ark لاستخلاص متجهات السمات متعددة الوسائط للنصوص والصور، حيث تقوم البوابة بفوترة دقيقة ومستقلة لاستهلاك رموز النصوص ورموز الصور.

### 6. مهام توليد 3D الأصلية (3D Generation)
* **الإرسال / الاستعلام / الإلغاء**: تقوم نقاط النهاية الأصلية `/api/v3/contents/generations/tasks` (`POST`) و `/api/v3/contents/generations/tasks/{task_id}` (`GET`/`DELETE`) بالتوجيه التلقائي حسب فئة النموذج؛ ومسارات OpenAI المتوافقة هي `/v1/3d/generations` و `/v1/3d/generations/{task_id}`.
* **النماذج المدعومة**: `doubao-seed3d-2-0-260328` (صورة مفردة إلى 3D)، و `hyper3d-gen2-260112` (نص / صورة إلى 3D)، و `hitem3d-2-0-251223` (صورة / متعدد الزوايا إلى 3D).
* **المعاملات الأساسية**: `file_format` (`glb` / `obj` / `usd` / `usdz`)، و `subdivision_level` (`low` / `medium` / `high`)، و `seed`، و `callback_url`؛ يُرجَع الملف الناتج في `content.file_url` وتتم الفوترة حسب `usage.completion_tokens`.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "content": [
    {"type": "image_url", "image_url": {"url": "https://example.com/object.png"}}
  ],
  "subdivision_level": "medium",
  "file_format": "glb"
}
```

> [!TIP]
> راجع مواصفات OpenAI في **[توليد ثلاثي الأبعاد (3D)]({{doc:3d}})**، وأمثلة Seed3D / Hyper3D / Hitem3D وقاموس المعاملات الكامل في **[توليد 3D Volcengine]({{doc:volc-3d}})**.
