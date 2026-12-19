# توليد الفيديو عبر Vidu

يركز نموذج الفيديو الرائد من Vidu `viduq4-preview` على **توليد الفيديو من الصورة (الموجّه بالإطار الأول) وتوليد الفيديو بالاستناد إلى مراجع متعددة العناصر والصوت (reference2video)** بدقة عالية.

تدعم المنصة التكامل عبر المسارين بالكامل:
* **البروتوكول المتوافق مع OpenAI**: الإرسال عبر `POST /v1/video/generations`، والاستعلام عبر `GET /v1/video/generations/{task_id}`؛
* **البروتوكول الأصلي الرسمي من Vidu**: الإرسال عبر `POST /ent/v2/img2video` و`POST /ent/v2/reference2video`، والاستعلام عبر `GET /ent/v2/tasks/{id}/creations`.

> [!NOTE]
> **حدود قدرات النموذج**:
> يختص `viduq4-preview` بتوليد الفيديو عالي الجودة من الصورة وبالاستناد إلى مرجع الموضوع، **ولا يدعم توليد الفيديو من النص الخالص (text2video) أو التوليد بإطاري البداية والنهاية (start-end2video)**.
> * يجب توفير رابط صورة مرجعية واحدة على الأقل في `images` عند إرسال الطلب؛
> * إذا كنت بحاجة إلى استخدام توليد الفيديو من النص الخالص أو التحكم بإطاري البداية والنهاية، فيرجى اختيار نموذج Vidu الذي يدعم تلك الميزات (مثل `viduq2`) واستدعاء نقطة النهاية المقابلة (`POST /ent/v2/text2video` أو `POST /ent/v2/start-end2video`).

---

## 1. أمثلة شيفرة إرسال مهمة توليد الفيديو (POST)

* **HTTP Method**: `POST`
* **ترويسة المصادقة**: `Authorization: Bearer sk-your_token_here`
* **Content-Type**: `application/json`

### A. توليد الفيديو الكلاسيكي من الصورة (الموجّه بالإطار الأول)
مرّر صورة واحدة كإطار أول للفيديو، وسيقوم النموذج بتحريك المشهد وإدارة الكاميرا بشكل طبيعي وواقعي وفقاً للموجه النصي.

**استدعاء الواجهة المتوافقة مع OpenAI:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "تستدير الفتاة في الصورة وتبتسم بلطف مع نسيم يحرك خصلات شعرها وتمايل ظلال الأشجار، بإضاءة سينمائية وحركة طبيعية واقعية",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5,
    "generate_audio": true
  }'
```

**استدعاء نقطة النهاية الأصلية الرسمية من Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "تستدير الفتاة في الصورة وتبتسم بلطف مع نسيم يحرك خصلات شعرها وتمايل ظلال الأشجار، بإضاءة سينمائية وحركة طبيعية واقعية",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "duration": 5,
    "audio": true
  }'
```

### B. توليد الفيديو بالمرجع متعدد العناصر وإدخال الصوت (reference2video)
مرّر صورة مرجعية واحدة أو عدة صور مرجعية للموضوع/الشخصية، ويمكنك أيضاً تمرير روابط صوت مرجعي عبر `audios` (في وضع OpenAI المتوافق) أو `sounds` (في وضع Vidu الأصلي) لتوجيه الحركة والأجواء الصوتية للفيديو.

**استدعاء الواجهة المتوافقة مع OpenAI:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "بالاستناد إلى مظهر البطل في الصورة الأولى، يؤدي فنون السيف في غابة خيزران تقليدية بحركات رشيقة ومتناغمة مع إيقاع الموسيقى في الخلفية",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "audios": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p"
  }'
```

**استدعاء نقطة النهاية الأصلية الرسمية من Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/reference2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "بالاستناد إلى مظهر البطل في الصورة الأولى، يؤدي فنون السيف في غابة خيزران تقليدية بحركات رشيقة ومتناغمة مع إيقاع الموسيقى في الخلفية",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "sounds": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p",
    "off_peak": true
  }'
```

---

## 2. الاستقصاء لجلب نتائج المهمة (GET)

* **نقطة نهاية الاستعلام الأصلية الرسمية**: `/ent/v2/tasks/{id}/creations`
* **نقطة نهاية الاستعلام المتوافقة مع OpenAI**: `/v1/video/generations/{task_id}` أو `/v1/tasks/{task_id}`

### مثال الاستدعاء
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. قاموس المعاملات الكامل

| معامل OpenAI المتوافق | معامل Vidu الرسمي | النوع | إلزامي | القيمة الافتراضية | الوصف والقيود |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `string` | **نعم** | - | اسم نموذج توليد الفيديو، مثل `viduq4-preview`. |
| `images` / `image_urls` | `images` | `array` | **نعم** | - | مصفوفة روابط الصور المرجعية. تُمرّر صورة واحدة للإطار الأول (`img2video`)، ومن صورة واحدة إلى عدة صور لمراجع الموضوع (`reference2video`). (ملاحظة: لا يدعم `viduq4-preview` إطاري البداية والنهاية). |
| `prompt` | `prompt` | `string` | لا | - | نص يصف حركة المشهد واللقطة. |
| `audios` | `sounds` | `array` | لا | - | مصفوفة روابط الصوت المرجعي (ميزة حصرية لـ `reference2video`). |
| `resolution` | `resolution` | `string` | لا | `"540p"` | دقة الفيديو، الخيارات: `"540p"`، `"720p"`، `"1080p"`. |
| `ratio` | `aspect_ratio` | `string` | لا | `"16:9"` | نسبة أبعاد الفيديو. الخيارات: `"16:9"`، `"9:16"`، `"1:1"`. |
| `duration` | `duration` | `integer` | لا | `5` | مدة الفيديو بالثواني، يدعم 3 و5 و8 وغيرها. |
| `generate_audio` | `audio` | `boolean` | لا | `false` | `true` توليد مؤثرات وموسيقى / `false` صامت. |
| - | `off_peak` | `boolean` | لا | `false` | `true` تفعيل التوليد خارج الذروة (تكلفة أقل) / `false` أولوية عادية. |
| `seed` | `seed` | `integer` | لا | - | عدد صحيح للبذرة العشوائية (`0` أو دون تمرير للعشوائي؛ القيمة نفسها تكرر النتيجة). |

---

## 4. أمثلة النتيجة المُرجعة (200 OK)

* **استجابة إرسال المهمة الأصلية الرسمية (POST)**:
```json
{
  "task_id": "1250000000-vidu999",
  "type": "img2video",
  "state": "created",
  "model": "viduq4-preview",
  "prompt": "تستدير الفتاة في الصورة وتبتسم...",
  "duration": 5,
  "created_at": "2026-10-12T11:24:00.000Z"
}
```

* **استجابة الاستعلام الأصلية الرسمية (عند الاكتمال) (GET)**:
```json
{
  "id": "1250000000-vidu999",
  "type": "img2video",
  "state": "success",
  "err_code": "",
  "err_msg": "",
  "creations": [
    {
      "id": "1250000000-vidu999_0",
      "url": "https://example.com/output/vidu_video.mp4",
      "cover_url": "https://example.com/output/vidu_cover.jpg"
    }
  ]
}
```
