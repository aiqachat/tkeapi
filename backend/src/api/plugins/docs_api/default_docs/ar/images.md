# واجهة توليد الصور وتعديلها

واجهة توليد صور متوافقة مع OpenAI. استدعِها وفق المعاملات والأمثلة أدناه.

### 1. توليد الصور (Image Generations)
* **المسار**: `/v1/images/generations`
* **طريقة الطلب**: `POST`

#### شرح معاملات الطلب الرئيسية
| اسم المعامل | النوع | مطلوب | الوصف |
| :--- | :--- | :--- | :--- |
| `model` | `string` | نعم | اسم نموذج توليد الصور، مثل `gpt-image-2.5-flare` (OpenAI)، `doubao-seedream-5-0-flash-260915` (Volcengine)، `qwen-image-3.0-pro` (Alibaba Qwen) |
| `prompt` | `string` | نعم | موجه نصي يصف المشهد المطلوب للصورة |
| `n` | `integer` | لا | عدد الصور المولدة (الافتراضي `1`. ملاحظة: يدعم Volcengine Seedream 5.0 Flash / Pro صورة واحدة فقط `n=1`؛ لمجموعة صور استخدم `seedream-5.0-lite` أو 4.5) |
| `size` | `string` | لا | الأبعاد بالبكسل (مثل `1024x1024`، `1536x1024`، `1024x1536`، `auto`)، بديل لـ `resolution` |
| `resolution` | `string` | لا | مستوى الدقة: `1k` / `2k` / `4k` (حسب دعم النموذج)، بديل لـ `size` |
| `response_format` | `string` | لا | `url` (افتراضي) أو `b64_json`. تتكيف البوابة تلقائياً مع المزود الأعلى وتُرجع رابط الصورة أو بيانات Base64 حسب الطلب |
| `output_format` | `string` | لا | صيغة الصورة: `png` / `jpeg` / `webp` |
| `watermark` | `boolean` | لا | `true` مع علامة مائية / `false` بدونها (افتراضي النموذج عند عدم التمرير) |
| `web_search` | `boolean` | لا | `true` تفعيل / `false` تعطيل البحث على الويب (الافتراضي `false`؛ يسري على Volcengine/Gemini) |
| `ratio` | `string` | لا | نسبة الأبعاد: `1:1` / `16:9` / `9:16` / `4:3` / `3:4` / `3:2` / `2:3` / `21:9` (يسري على Gemini وKling وغيرها) |
| `image` | `string / array` | لا | رابط صورة مرجعية أو مصفوفة روابط للتحويل من صورة إلى صورة (امتداد بروتوكول OpenAI يدعم تمرير روابط الصور على الويب مباشرةً، لصورة واحدة أو عدة صور) |
| `image_urls` | `array` | لا | مصفوفة روابط صور مرجعية للتحويل من صورة إلى صورة. تُستخدم عند تحديد عدة صور مرجعية، ويجب أن تكون بصيغة مصفوفة |

> لمزيد من التفاصيل حول صور Alibaba Qwen (`qwen-image-3.0-pro`)، راجع **[توليد صور Qwen]({{doc:wan-image}})**.

#### مثال استدعاء Curl لتوليد الصور (تحويل النص إلى صورة)
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "قط رائد فضاء يطفو في الفضاء، بأسلوب سايبربانك واقعي",
    "size": "1024x1024",
    "n": 1
  }'
```

#### مثال الاستجابة (إرجاع رابط الصورة مباشرة)
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_abc123.png"
    }
  ]
}
```

### 2. تعديل الصور وإعادة الرسم الجزئي (Image Edits)
* **المسار**: `/v1/images/edits`
* **طريقة الطلب**: `POST`

يدعم تمرير صورة الأساس (`Image`) وقناع التعديل (`Mask`) مع موجه نصي للمسح وإعادة الرسم الجزئي. متوافق مع طريقتي تمرير المعاملات التاليتين:

#### أ. طريقة تمرير JSON المبسطة (تمرير رابط الصورة على الويب مباشرة)
هذه ميزة إضافية توسعت فيها البوابة لتبسيط التطوير؛ فلست بحاجة للتعامل مع رفع تدفقات multipart المعقدة، ويمكنك تمرير روابط الصور على الويب مباشرة في حمولة JSON.
*مثال الاستدعاء:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/base_image.png",
    "mask": "https://example.com/assets/mask_image.png",
    "prompt": "أضف قبعة صوفية حمراء محبوكة إلى المنطقة المحددة بالقناع مع الحفاظ على تناسق الإضاءة والظلال مع الخلفية",
    "size": "1024x1024",
    "n": 1
  }'
```

#### ب. طريقة Form-Data القياسية من OpenAI (رفع ملف ثنائي محلي)
متوافق بنسبة 100% مع المواصفات الأصلية الرسمية من OpenAI، ومناسب لحالات رفع العملاء للصور المحلية مباشرة.
*مثال الاستدعاء:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/base_image.png" \
  -F "mask=@/path/to/mask_image.png" \
  -F "prompt=أضف قبعة صوفية حمراء محبوكة إلى المنطقة المحددة بالقناع مع الحفاظ على تناسق الإضاءة والظلال مع الخلفية" \
  -F "size=1024x1024" \
  -F "n=1"
```

### 3. تحويل الصورة إلى صورة (Image-to-Image) والتوليد بالصور المرجعية المتعددة
يمكن تمرير الصور المرجعية عبر `image` أو `image_urls` للتحويل من صورة إلى صورة أو المرجع متعدد الصور (`role` و`type` متكافئان):

* **تحويل صورة واحدة إلى صورة** (عند تمرير صورة واحدة فقط):
  تُستخدم كصورة مرجعية واحدة لتوليد صورة من صورة.
  *مثال الاستدعاء:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "غير لون فراء هذه القطة إلى الأصفر الذهبي، بأسلوب واقعي",
    "image": "https://example.com/assets/cat.png"
  }
  ```

* **التوليد بمرجع متعدد الصور / مرجع العنصر الرئيسي** (عند تمرير عدة صور):
  تُستخدم كمرجع متعدد الصور / مرجع للعنصر الرئيسي.
  *مثال الاستدعاء:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "ادمج تصميم الشخصية من الصورة الأولى في مشهد شارع السايبربانك في الصورة الثانية",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/background.png"
    ]
  }
  ```

* **التصريح الصريح بدور الصورة (اختياري)**:
  إذا أردت تحديد الغرض الدقيق لكل صورة، يمكنك تمرير العناصر ككائنات تحتوي على الحقل `role` أو الحقل المكافئ `type`:
  *مثال الاستدعاء:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "أعد رسم المشهد بالاستناد إلى الشخصية في الصورة الأولى كمرجع",
    "image_urls": [
      {
        "url": "https://example.com/character.png",
        "type": "reference_image"
      }
    ]
  }
  ```
