# توليد الصور عبر Kling

متوافق مع OpenAI: `POST /v1/images/generations`. المسارات الأصلية: `/v1/images/generations` و`/v1/images/omni-image`.

---

## 1. أمثلة شيفرة إرسال مهمة توليد الصور (POST)

* **HTTP Method**: `POST`
* **مسار الطلب**: `https://{{domain}}/v1/images/generations`
* **ترويسة المصادقة**: `Authorization: Bearer sk-your_token`

### أ. توليد الصور الكلاسيكي من النص (مع التحكم في النسبة والموجه السلبي)

يمكنك التحكم في نتائج التوليد عبر تحديد نسبة الأبعاد والدقة والموجه السلبي.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "شارع مدينة صاخب في ليلة ممطرة مع انعكاس أضواء النيون على الرصيف المبلل، أسلوب خيال علمي واقعي، إضاءة سينمائية خافتة، دقة 4K",
    "negative_prompt": "جودة منخفضة، ضبابي، تشوه في البنية، مشوه، قبيح",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### ب. تحويل الصورة إلى صورة والمرجع متعدد العناصر (Image-to-Image / Subject Image)

مرر `image` / `image_urls` لتوليد صورة من صورة أو بالاعتماد على عنصر مرجعي (صورة واحدة للتحويل من صورة إلى صورة، وعدة صور لمرجع العناصر).
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "أعد رسم تصميم الشخصية الكرتونية من الصورة الأولى وادمجها في الخلفية مع الحفاظ على ثبات الوضعية",
    "image_urls": [
      "https://example.com/assets/cartoon_char.png",
      "https://example.com/assets/background_scene.png"
    ],
    "ratio": "3:4",
    "n": 1
  }'
```

---

## 2. قاموس المعاملات الكامل

| المعامل | النوع | مطلوب | القيمة الافتراضية | الوصف والقيود |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **نعم** | - | نموذج توليد الصور، مثل `kling-v3-omni`. |
| `prompt` | `string` | **نعم** | - | موجه وصف المشهد، بحد أقصى 2,000 حرف. |
| `negative_prompt` | `string` | لا | - | الموجه السلبي. |
| `ratio` / `aspect_ratio` | `string` | لا | `"1:1"` | نسبة الأبعاد. الخيارات المتاحة: `"1:1"`، `"16:9"`، `"9:16"`، `"4:3"`، `"3:4"`. |
| `resolution` / `size` | `string` | لا | `"1k"` | مستوى الدقة: `"1k"` / `"2k"`. |
| `image` | `string / array` | لا | - | رابط الصورة المرجعية (سلسلة نصية أو مصفوفة). |
| `image_urls` | `array` | لا | - | مصفوفة روابط الصور المرجعية. |
| `n` | `integer` | لا | `1` | عدد الصور المولدة، عادةً `1`–`4`. |
| `watermark` | `boolean` | لا | `false` | `true` مع علامة مائية / `false` بدون علامة مائية. |
| `response_format` | `string` | لا | `"url"` | `"url"` أو `"b64_json"`. |

---

## 3. مثال النتيجة المُرجعة (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_kling_city.png"
    }
  ]
}
```
