# دليل التكامل مع البروتوكول الأصلي لـ Vidu

إذا كان تطبيق العميل الخاص بك يستخدم حزمة SDK الرسمية لـ Vidu أو حمولات الطلب الأصلية، يمكنك توجيه Base URL مباشرةً إلى هذه المنصة واستخدام المسارات والحقول الرسمية لـ Vidu بسلاسة. [مركز وثائق مطوري Vidu](https://platform.vidu.cn/docs)

### 1. واجهات نماذج الفيديو (أصلية رسمية)
* **توليد الفيديو من النص (Text-to-Video)**: `POST /ent/v2/text2video` (يتطلب اختيار نموذج يدعم التوليد من النص، مثل `viduq2`)
* **توليد الفيديو من الصورة (Image-to-Video)**: `POST /ent/v2/img2video` (مدعوم في `viduq4-preview` و`viduq2` وغيرها)
* **توليد الفيديو من إطار البداية والنهاية (Start-End-to-Video)**: `POST /ent/v2/start-end2video` (يتطلب اختيار نموذج يدعم إطاري البداية والنهاية، مثل `viduq2`)
* **توليد الفيديو بالمرجع (Reference-to-Video)**: `POST /ent/v2/reference2video` (مدعوم في نماذج المرجع متعدد العناصر/الصوت مثل `viduq4-preview`)
* **الاستعلام عن حالة المهمة واستطلاع النتائج**: `GET /ent/v2/tasks/{id}/creations`

### 2. المصادقة والمواصفات العامة
* **طريقة المصادقة**: مرّر رمز Bearer بشكل موحد في ترويسة طلب HTTP:
  ```http
  Authorization: Bearer sk-your_token_here
  ```
* **استجابة إنشاء المهمة**: تتضمن معرف المهمة `task_id`، ونوع المهمة `type`، والحالة `state: "created"`، واسم النموذج `model` ومعاملات الإرسال؛
* **استجابة الاستعلام والاستطلاع**: تتضمن المعرف الأساسي للمهمة `id`، ونوع المهمة `type`، وحالة المهمة `state` (`"success"` / `"failed"` / `"processing"` / `"queueing"`)، ورمز الخطأ `err_code` ومصفوفة المخرجات `creations` (تحتوي على `id` و`url` و`cover_url` لكل فيديو مُولَّد).

### 3. أمثلة الاستدعاء الأصلي (Curl)

#### A. إرسال مهمة توليد الفيديو من الصورة (مثال viduq4-preview)
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "تستدير الفتاة في الصورة وتبتسم بلطف مع نسيم يحرك خصلات شعرها، بحركة واقعية وإضاءة سينمائية",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### B. إرسال مهمة توليد الفيديو من النص (يتطلب نموذجاً يدعم التوليد من النص)
```bash
curl -X POST https://{{domain}}/ent/v2/text2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq2",
    "prompt": "جرو شيبا إينو لطيف يركض بسعادة على مروج خضراء تحت أشعة الشمس الساطعة، بجودة فائقة الوضوح",
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### C. استطلاع حالة المهمة
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

### 4. ملاحظات التوافق
* إذا كنت تستخدم تطبيقات قياسية متوافقة مع OpenAI أو OpenAI SDK، فيمكنك الاستمرار في استخدام `/v1/video/generations`؛
* إذا كنت قد تكاملت بالفعل مع حزمة SDK الرسمية لـ Vidu أو سكربتات التنسيق الرسمي، فاستدعِ `/ent/v2/*` مباشرةً؛
* يشترك كلا مدخلي البروتوكول في نفس منظومة أذونات المفاتيح وتوجيه القنوات المتوازن والفوترة والتسوية.
