# توليد الفيديو عبر Kling

متوافق مع OpenAI: `POST /v1/video/generations`. المسارات الأصلية (3.0 / 4.0 / 4.5 / Omni): `POST /text-to-video/${model_id}`، `POST /image-to-video/${model_id}`، `POST /omni-video/${model_id}`، `POST /draft-to-video/${model_id}` (راجع [دليل البروتوكول الأصلي لـ Kling AI]({{doc:kling-ai}})).

* **الإرسال**: `POST /v1/video/generations` أو المسارات الأصلية `POST /text-to-video/${model_id}`، `POST /image-to-video/${model_id}`، `POST /omni-video/${model_id}`، `POST /draft-to-video/${model_id}`
* **الاستعلام**: المسارات المتوافقة `GET /v1/video/generations/{task_id}` أو `/v1/tasks/{task_id}`؛ المسار الأصلي `GET /tasks?task_ids=${task_id}`

---

## 1. أمثلة شيفرة إرسال مهمة توليد الفيديو (POST)

* **HTTP Method**: `POST`
* **مسار الطلب**: `https://{{domain}}/v1/video/generations`
* **ترويسة المصادقة**: `Authorization: Bearer sk-your_token`

### أ. توليد الفيديو الكلاسيكي من النص
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "ليلة ممطرة تحت أضواء النيون في مدينة صاخبة، شخص يسير ببطء حاملا مظلة على طريق مبلل ببرك الماء، بأسلوب سينمائي واقعي وإضاءة وظلال متناثرة",
    "negative_prompt": "إطار ضبابي، جودة منخفضة، أطراف مشوهة، علامة مائية",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### ب. توليد الفيديو الكلاسيكي من صورة (التحكم بإطار البداية والنهاية)
مرر رابطي صورتين: الأولى كإطار بداية، والثانية كإطار نهاية، لتوليد انتقال سلس بينهما.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "انتقال سلس من ابتسامة الشخص في الصورة الأولى إلى تعبير الدهشة في الصورة الثانية، بحركة واقعية وطبيعية",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### ج. المرجع المدمج متعدد الصور (حصري لـ Kling-v3-omni)
يدعم `kling-v3-omni` المرجع متعدد الصور. يمكنك استخدام صيغة الكائنات لتحديد `role` لكل صورة (مثل `first_frame` أو `reference_image`).
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "بالاستناد إلى البطلة في الصورة الأولى ومشهد المقهى الكلاسيكي في الصورة الثانية، أنشئ مشهدا بحركة كاميرا رافعة سلسة",
    "images": [
      {
        "url": "https://example.com/character.png",
        "role": "first_frame"
      },
      {
        "url": "https://example.com/coffee_shop.png",
        "role": "reference_image"
      }
    ],
    "duration": 5
  }'
```

### د. التوليد الهجين متعدد الوسائط بمرجع الصورة + مرجع الفيديو (حصري لـ Kling-v3-omni)
يمكن تمرير الصور ومقاطع الفيديو معاً كمراجع. يتيح استخدام `role` (أو `type` المكافئ) تحديد غرض كل صورة بدقة أكبر.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "اجعل الشخص في الصورة الأولى هو البطل الرئيسي، مع محاكاة حركات التاي تشي من الفيديو الثاني بدقة، بحركة سلسة وأسلوب واقعي عالي الدقة",
    "images": [
      {
        "url": "https://example.com/my_character.png",
        "role": "reference_image"
      }
    ],
    "videos": [
      "https://example.com/taichi_motion.mp4"
    ],
    "duration": 5
  }'
```

### E. Kling 4.5 (`kling-4.5`)
يدعم النص، الإطار الأول/البداية والنهاية، مسودة `480p` والترقية إلى `1080p` (`4`–`45` ثانية؛ دون صور/فيديو/صوت مرجعي):

* **من النص / البداية والنهاية (`1080p`؛ احذف `images` للنص؛ صورة = الأول، صورتان = البداية والنهاية)**:
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "images": ["https://example.com/first.png", "https://example.com/last.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

* **مسودة `480p` والترقية إلى `1080p`** (ضبط `resolution: "480p"` يفعّل `draft: true` تلقائياً، وتمرير `draft: true` صراحةً متوافق؛ أرسل `draft_id` أو `draft_task_id` مع `id` المهمة أو `/tasks` `outputs[0].id` عند الترقية):
```bash
# 1) إنشاء مسودة 480p (يكفي resolution: "480p")
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in",
    "resolution": "480p",
    "ratio": "16:9",
    "duration": 5
  }'

# 2) ترقية المسودة عبر draft_id إلى 1080p (متوافق مع draft_task_id أيضاً)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "draft_id": "video_task_xyz789",
    "resolution": "1080p"
  }'
```

---

## 2. الاستقصاء لجلب نتائج المهمة (GET)

* **مسار الطلب**: `/v1/video/generations/{task_id}` أو `/v1/tasks/{task_id}`
* **مثال الاستدعاء**:
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. قاموس المعاملات الكامل

| معامل OpenAI المتوافق | النوع | مطلوب | القيمة الافتراضية | الوصف والقيود |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **نعم** | - | اسم نموذج توليد الفيديو، مثل `kling-v3-omni` و`kling-4.5`. |
| `prompt` | `string` | **نعم** | - | وصف حركة المشهد، بحد أقصى 2,000 حرف. |
| `negative_prompt` | `string` | لا | - | الموجه السلبي، لاستبعاد العناصر البصرية غير المرغوبة أو عيوب الجودة. |
| `images` / `image_urls` | `array` | لا | - | مصفوفة روابط أو كائنات `{url, role/type}` (1 = الأول، 2 = البداية والنهاية). يدعم v3 أدوار `first_frame` / `middle_frame` / `last_frame` / `refer_image`؛ بينما يدعم `kling-4.5` البداية والنهاية فقط (دون صور مرجعية). |
| `videos` | `array` | لا | - | **(حصري لـ v3-omni)** مصفوفة روابط أو كائنات الفيديو المرجعية. |
| `resolution` | `string` | لا | `"720p"` | الدقة: `"720p"` و`"1080p"` و`"4k"` لـ v3؛ وفي `kling-4.5` النهائي `"1080p"`، و`"480p"` تفعّل المسودة تلقائياً. |
| `ratio` | `string` | لا | `"16:9"` | نسبة الأبعاد: `"16:9"` و`"9:16"` و`"1:1"` (ويدعم `kling-4.5` أيضاً `"21:9"` و`"4:3"` و`"3:4"`). |
| `duration` | `integer` | لا | `5` | المدة (ثوانٍ صحيحة: `3`–`15` لـ v3، و`4`–`45` لـ `kling-4.5`). |
| `draft` | `boolean` | لا | `false` | **(kling-4.5 اختياري)** يفعّل تلقائياً عند `"480p"` وتمرير `true` متوافق؛ لا تمرره عند الترقية. |
| `draft_id` / `draft_task_id` | `string` | لا | - | **(kling-4.5)** معرف المسودة عند الترقية إلى `1080p` (`draft_id` رسمي ومتوافق مع `draft_task_id`؛ يقبل `id` أو `/tasks` `outputs[0].id`؛ لا ترسل `duration` أو `ratio` أو `draft` أو `generate_audio`). |
| `generate_audio` | `boolean` | لا | `false` | `true` توليد مؤثرات صوتية / `false` صامت. |
| `camera_control` | `object` | لا | - | التحكم في حركة الكاميرا. يمكن أن يتضمن `pan` و`tilt` و`zoom` و`roll` وغيرها. |

---

## 4. أمثلة النتيجة المُرجعة (200 OK)

* **استجابة إرسال المهمة**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **استجابة نتيجة الاستعلام (مكتمل)**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```
