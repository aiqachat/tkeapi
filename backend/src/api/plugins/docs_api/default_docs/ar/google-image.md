# توليد الصور عبر Gemini

متوافق مع OpenAI: `POST /v1/images/generations`. المسار الأصلي الرسمي: `POST /v1/models/{model}:generateContent` (متوافق مع `/v1beta/models/{model}:generateContent`). [واجهة برمجة تطبيقات توليد الصور](https://ai.google.dev/gemini-api/docs/image-generation?hl=zh-cn)

---

## 1. أمثلة شيفرة إرسال مهمة توليد الصور (POST)

* **HTTP Method**: `POST`
* **مسار الطلب**: `https://{{domain}}/v1/images/generations`
* **ترويسة المصادقة**: `Authorization: Bearer sk-your_token`

### أ. توليد الصور الكلاسيكي من النص (مع التحكم في النسبة والدقة)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "حديقة يابانية مشمسة تتساقط فيها أزهار الكرز، بركة صافية، إضاءة وظلال فائقة التفاصيل، بأسلوب أنمي ماكوتو شينكاي",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### ب. تحويل الصورة إلى صورة (Image-to-Image) / التوليد بالاعتماد على صورة مرجعية

يدعم محرك صور Gemini تمرير رابط صورة مباشر على الويب أو بيانات `data:image/png;base64,...` لتنفيذ التوليد من صورة إلى صورة أو بالاعتماد على صور مرجعية متعددة.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "اجعل هذه القطة تبدو أكثر خيالا علميا في المشهد، وأضف عيونا ميكانيكية متوهجة، بأسلوب سايبربانك واقعي",
    "image": "https://example.com/assets/my_cat.png",
    "ratio": "1:1",
    "resolution": "1k",
    "response_format": "url"
  }'
```

### ج. التوليد بالاعتماد على صور مرجعية متعددة

عند تمرير عدة صور مرجعية، يمكن استخدام مصفوفة `image_urls` (أو مصفوفة `image`). وهي مثالية لدمج الشخصية + المشهد، أو الأسلوب + العنصر الرئيسي وغيرها من تركيبات الوسائط المتعددة.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "استخدم مظهر الشخصية من الصورة الأولى ومشهد المقهى من الصورة الثانية، بأسلوب رسم توضيحي موحد وإضاءة طبيعية دافئة",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/cafe_scene.png"
    ],
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

كما يدعم الإدخال المختلط بصيغة Base64 (يمكن دمجه مع روابط URL في مصفوفة):

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "ضع الشخص من الصورة الأولى في خلفية الصورة الثانية مع الحفاظ على تناسق الإضاءة والظلال",
    "image": [
      "https://example.com/person.png",
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg..."
    ],
    "ratio": "1:1",
    "resolution": "1k"
  }'
```

### د. التوليد المعزز بالبحث (Search Grounding)

يمكن تفعيل البحث على الويب للمساعدة في جلب أحدث المعلومات البصرية أثناء الرسم.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "أنشئ تصميما تصوريا لهاتف ذكي رائد لعام 2026 يتميز بشاشة شفافة",
    "google_search": true,
    "google_image_search": true,
    "ratio": "16:9",
    "resolution": "1k"
  }'
```

### هـ. استدعاء توليد الصور بتنسيق Gemini الأصلي الرسمي (POST /v1/models/{model}:generateContent)

إذا كان تطبيق العميل الخاص بك (مثل Google GenAI SDK أو ComfyUI أو إضافات سير العمل) يعتمد بنية الطلب الأصلية الرسمية من Google، فما عليك سوى استدعاء نقطة النهاية الرسمية بمفتاح API الخاص بك على المنصة:

```bash
curl -X POST https://{{domain}}/v1/models/gemini-3-pro-image:generateContent \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [
          { "text": "حديقة يابانية مشمسة تتساقط فيها أزهار الكرز، إضاءة وظلال فائقة التفاصيل، بأسلوب أنمي ماكوتو شينكاي" }
        ]
      }
    ],
    "generationConfig": {
      "imageConfig": {
        "aspectRatio": "16:9",
        "imageSize": "1K"
      },
      "responseModalities": [
        "IMAGE"
      ]
    }
  }'
```

---

## 2. قاموس المعاملات الكامل

| المعامل | النوع | مطلوب | القيمة الافتراضية | الوصف والقيود |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **نعم** | - | مثل `gemini-3.1-flash-image-preview`. |
| `prompt` | `string` | **نعم** | - | الموجه النصي لوصف المشهد. |
| `image` | `string / array` | لا | - | رابط URL أو Base64 للصورة المرجعية (صورة واحدة أو مصفوفة). |
| `image_urls` | `array` | لا | - | مصفوفة روابط الصور المرجعية؛ بديل لـ `image`، ويُوصى بهذا الحقل عند تعدد الصور. |
| `ratio` | `string` | لا | `"1:1"` | نسبة العرض إلى الارتفاع: `"1:1"` / `"3:4"` / `"4:3"` / `"9:16"` / `"16:9"`. لها أولوية على `size`. |
| `resolution` | `string` | لا | `"1k"` | مستوى الدقة: `"1k"` / `"2k"` / `"4k"`. لها أولوية على `size`. |
| `size` | `string` | لا | - | صيغة متوافقة: وجود نقطتين (مثل `"16:9"`) يحدد النسبة؛ وبدون نقطتين (مثل `"1k"`) يحدد الدقة. **لا تمرر قيم بكسل مثل `"1024x1024"`**. |
| `response_format` | `string` | لا | `"url"` | `"url"` أو `"b64_json"`. |
| `n` | `integer` | لا | `1` | عدد الصور المولدة. |
| `google_search` | `boolean` | لا | `false` | `true` تفعيل / `false` تعطيل بحث Google على الويب. |
| `google_image_search` | `boolean` | لا | `false` | `true` تفعيل / `false` تعطيل البحث المساعد بالصور. |

---

## 3. مثال النتيجة المُرجعة (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_gemini_garden.png"
    }
  ]
}
```
