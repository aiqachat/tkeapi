# فيديو MAGI-2

يدعم نموذج الفيديو الصوتي المرئي `magi-2` من Sand.ai **دقة 1080p، ومدة صحيحة من 4 إلى 30 ثانية، وصوتاً متزامناً افتراضياً**، شاملاً النص إلى فيديو، وإطار البداية/النهاية، والمراجع متعددة الوسائط (صور، فيديو، صوت).

* **متوافق مع OpenAI**: إرسال `POST /v1/video/generations`، استعلام `GET /v1/video/generations/{task_id}` (أو `/v1/tasks/{task_id}`)
* **Sand.ai الأصلي**: إرسال `POST /v2/generations`، استعلام `GET /v2/generations/{id}`
* **متوافق مع Ark**: إرسال `POST /compatible/ark/api/v3/contents/generations/tasks`، استعلام `GET /compatible/ark/api/v3/contents/generations/tasks/{id}` (راجع **[MAGI-2 الأصلي]({{doc:magi-native}})**)

> [!NOTE]
> * **القيم الافتراضية**: دقة ثابتة `1080p` (تُحتسب حسب مساحة البكسل المكافئة ≈ `1920×1080`)؛ المدة `4`–`30` ثانية أو `-1` تلقائي (افتراضياً `5`)؛ `generate_audio` / `generateAudio` افتراضياً `true`.
> * **روابط الوسائط**: روابط `https://` عامة فقط (≤ 10 صور، ≤ 5 مقاطع فيديو بمجموع ≤ 30 ثانية، ≤ 5 مقاطع صوتية بمجموع ≤ 30 ثانية).
> * **التحكم بالإطارات مقابل تعدد الصور**: مرر صورة واحدة أو `role: "first_frame"` / `"last_frame"` في `images` للتحكم بالإطارات؛ وتمرير ≥ 2 رابط مباشر (أو `role: "reference_image"`) يُعامل كمرجع متعدد الصور.
> * **عدم إرسال `watermark`**: يرفض البروتوكول الرسمي حقل `watermark`؛ وتُرجع المهام المكتملة روابط مباشرة دون مصادقة.

---

## 1. إرسال مهمة (POST)

* **POST**: `https://{{domain}}/v1/video/generations`
* **ترويسة المصادقة**: `Authorization: Bearer sk-your_token_here`

### A. نص إلى فيديو
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "شارع طوكيو سايبربانك في ليلة ممطرة، أضواء النيون تنعكس على الأسفلت المبلل، حركة كاميرا بطيئة للأمام مع صوت المطر والمدينة البعيدة",
    "duration": 5,
    "ratio": "16:9",
    "resolution": "1080p",
    "generate_audio": true
  }'
```

### B. إطار البداية / النهاية
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "انتقال سينمائي سلس من قمة ثلجية هادئة عند الفجر إلى بحر من السحب الذهبية عند الغروب مع صعود بطيء للكاميرا وصوت نسيم خفيف",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "duration": 8,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

### C. مرجع متعدد الوسائط
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "الحفاظ على مظهر الشخصية من الصور المرجعية وحركة الكاميرا من الفيديو المرجعي أثناء المشي على ممر خشبي ساحلي مع اللحن المرافق",
    "images": ["https://example.com/character_1.png", "https://example.com/scene_ref.png"],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/bgm_ref.mp3"],
    "duration": 10,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

---

## 2. استعلام النتيجة (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/task_01jxyz... \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. جدول المعاملات

| متوافق OpenAI | أصلي Sand.ai (`/v2/generations`) | متوافق Ark (`/compatible/ark/...`) | النوع | مطلوب | الافتراضي | الوصف والحدود |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `model` | `string` | **نعم** | - | معرّف النموذج، مثل `magi-2`. |
| `prompt` | `parts[type="text"].text` | `content[type="text"].text` | `string` | مشروط | - | وصف المشهد والحركة (حتى 15,000 حرف؛ مطلوب للنص إلى فيديو، واختياري في Ark الرسمي مع وسائط، لكن بعض القنوات الوسيطة تطلبه). |
| `images` / `image_urls` | `parts[type="reference_image"].image.url` | `content[type="image_url"]` (`role: "first_frame" \| "last_frame" \| "reference_image"`) | `array` | لا | - | روابط الصور أو كائنات `{url, role}` (حتى 10؛ صورة واحدة = إطار بداية، يدعم `first_frame` / `last_frame` / `reference_image`، ≥ 2 رابط مباشر = مرجع متعدد). |
| `videos` | `parts[type="reference_video"].video.url` | `content[type="video_url"].video_url.url` | `array` | لا | - | روابط الفيديو المرجعية (حتى 5؛ 2–30 ثانية لكل مقطع، الإجمالي ≤ 30 ثانية). |
| `audios` | `parts[type="reference_audio"].audio.url` | `content[type="audio_url"].audio_url.url` | `array` | لا | - | روابط الصوت المرجعية (حتى 5؛ الإجمالي ≤ 30 ثانية). |
| `duration` | `duration` | `duration` | `integer` | لا | `5` | مدة الفيديو بالثواني (عدد صحيح `4`–`30` أو `-1` اختيار تلقائي). |
| `ratio` | `aspectRatio` | `ratio` | `string` | لا | `"16:9"` | نسبة العرض: `"21:9"`, `"16:9"`, `"4:3"`, `"1:1"`, `"3:4"`, `"9:16"` أو `"adaptive"` (يدعم الأصلي `w:h`). |
| `resolution` | `resolution` | `resolution` | `string` | لا | `"1080p"` | دقة الإخراج (`"1080p"` فقط؛ وفق مساحة البكسل المكافئة مثل `21:9` ≈ `2206×946`). |
| `generate_audio` | `generateAudio` | `generate_audio` | `boolean` | لا | `true` | `true` توليد صوت / `false` صامت. |
| `enhance_prompt` | `enhancePrompt` | `enhance_prompt` | `boolean` | لا | `false` | `true` تفعيل / `false` تعطيل تحسين الموجه. |
| `seed` | `seed` | `seed` | `integer` | لا | `-1` | بذرة العشوائية (`-1` عشوائي أو `0`–`4294967295`). |
| - | - | `omni_reference_task_type` | `string` | لا | - | وضع المرجع متعدد الوسائط (اختياري في Ark مثل `"auto"`). |
| `safety_identifier` | `safetyIdentifier` | `safety_identifier` | `string` | لا | - | معرّف أمان المستخدم النهائي (1–64 حرف ASCII قابل للطباعة بلا مسافات، يُعاد كما هو عند الاستعلام). |

---

## 4. مثال الاستجابة

```json
{
  "id": "task_01jxyz1234567890",
  "object": "video.generation",
  "status": "completed",
  "created": 1796378400,
  "data": [{ "url": "https://cdn.example.com/videos/magi2_output.mp4" }]
}
```
