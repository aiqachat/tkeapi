# بروتوكول MAGI-2 الأصلي والمتوافق مع Ark

وجّه عنوان Base URL لعميل Sand.ai أو حزمة Ark SDK إلى هذه المنصة واستبدل مفتاح API للاستدعاء المباشر. [وثائق Sand.ai](https://platform.sand.ai/docs/get-started)

### 1. النقاط الطرفية الرسمية
* **إرسال أصلي Sand.ai**: `POST /v2/generations`
* **استعلام أصلي Sand.ai**: `GET /v2/generations/{id}`
* **إرسال متوافق مع Ark**: `POST /compatible/ark/api/v3/contents/generations/tasks`
* **استعلام متوافق مع Ark**: `GET /compatible/ark/api/v3/contents/generations/tasks/{id}`
* **ترويسة المصادقة**: `Authorization: Bearer sk-your_token_here`

### 2. الحالات والقيود
* **الأصلي (`/v2/generations/{id}`)**: `queued`، `processing`، `succeeded` (`output.videoUrl`)، `failed`، `canceled`.
* **Ark (`/compatible/ark/.../{id}`)**: `queued`، `running`، `succeeded` (`content.video_url`)، `failed`، `cancelled`، `expired`.
* **القيود**: دقة `1080p` ثابتة (بحسب مساحة البكسل المكافئة ≈ `1920×1080`)، مدة `4`–`30` ثانية أو `-1` تلقائي، دعم نسبة `adaptive`، الصوت مفعّل افتراضياً، إعادة `safetyIdentifier` / `safety_identifier` نصياً عند الاستعلام، روابط `https://` عامة فقط، وعدم إرسال `watermark`.

### 3. أمثلة

#### A. مرجع متعدد الوسائط أصلي (`POST /v2/generations`)
```bash
curl -X POST https://{{domain}}/v2/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "parts": [
      { "type": "text", "text": "راقصة ترتدي الحرير القرمزي تؤدي رقصتها في زقاق حجري مضاء بالفوانيس على أنغام الغوتشين" },
      { "type": "reference_image", "image": { "url": "https://example.com/dancer.png" } },
      { "type": "reference_audio", "audio": { "url": "https://example.com/guqin.mp3" } }
    ],
    "duration": 6,
    "aspectRatio": "16:9",
    "resolution": "1080p",
    "generateAudio": true
  }'
```

#### B. إطار البداية والنهاية متوافق مع Ark (`POST /compatible/ark/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/compatible/ark/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "content": [
      { "type": "text", "text": "ينقشع ضباب الصباح بينما تنساب الكاميرا بسلاسة نحو بحيرة جبلية مشمسة" },
      { "type": "image_url", "image_url": { "url": "https://example.com/start.png" }, "role": "first_frame" },
      { "type": "image_url", "image_url": { "url": "https://example.com/end.png" }, "role": "last_frame" }
    ],
    "duration": 5,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

> [!TIP]
> عند استخدام Ark SDK الرسمي، اضبط `base_url` على `https://{{domain}}/compatible/ark/api/v3`؛ واستعلم عبر `GET /v2/generations/{id}` أو `/compatible/ark/api/v3/contents/generations/tasks/{id}`. راجع **[فيديو MAGI-2]({{doc:magi-video}})** لجدول المعاملات الكامل.
