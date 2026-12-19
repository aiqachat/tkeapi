# توليد صور Seedream

متوافق مع OpenAI: `POST /v1/images/generations`. المسار الأصلي: `/api/v3/images/generations`. [وثائق Seedream 5.5 الرسمية](https://docs.volcengine.com/docs/ark/seedream-5-5?lang=zh) · [Image Generation API](https://www.volcengine.com/docs/82379/1541523)

> [!IMPORTANT]
> **أبرز الفروقات بين النماذج**:
> * **Seedream 5.5 (`doubao-seedream-5-5-261028`)** [الأحدث]: يطوّر **ثبات التعديل متعدد الجولات**، و**صور RGBA الشفافة الأصلية** للنص-إلى-صورة والصورة-إلى-صورة (حتى 10 صور مرجعية عادية دون اشتراط قناة ألفا)، و**تفكيك الطبقات الدقيق** (خلفية 1 + حتى **99** طبقة عبر `layer_decomposition_options.max_images`) و**التعرف النصي المنسّق OCR** (`text_recognition: true`). الافتراضي: `output_format: "png"` و`background: "auto"`. **لا يدعم توليد المجموعات (`n > 1`) أو البحث أو البث**.
> * **Seedream 5.0 Flash (`doubao-seedream-5-0-flash-260915`)** [سريع] / **5.0 Pro (`doubao-seedream-5-0-pro-260628`)**: صور مفردة، تعديل تفاعلي، تفكيك طبقات (1 + حتى 16 طبقة)، وخلفية شفافة (صورة PNG شفافة واحدة فقط). الافتراضي: `jpeg` و`opaque`. **لا يدعم المجموعات أو OCR أو البحث أو البث**.
> * **Seedream 5.0 Lite (`doubao-seedream-5-0-260128`) / 4.5 (`doubao-seedream-4-5-251128`)** [مجموعات]: يدعم **توليد المجموعات (`n: 2~15`)** والبحث (5.0 Lite فقط) والبث؛ لا يدعم الطبقات أو RGBA أو OCR.

---

## 1. أمثلة الطلبات (POST)

* **المسار**: `https://{{domain}}/v1/images/generations`
* **المصادقة**: `Authorization: Bearer sk-your_token`

### A. توليد صورة مفردة (يُوصى بـ Seedream 5.5 / 5.0 Flash)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "كلب شيبا إينو يرتدي زياً احتفالياً أحمر تحت فوانيس حمراء، أسلوب رسم دافئ",
    "size": "2K",
    "watermark": false
  }'
```

### B. توليد مجموعة صور (5.0 Lite / 4.5 فقط)

بتمرير `n` (2–15) تحوّل البوابة الطلب تلقائياً إلى `sequential_image_generation: "auto"` و`sequential_image_generation_options: {"max_images": n}`. **غير مدعوم في 5.5 / 5.0 Flash / 5.0 Pro**.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-0-260128",
    "prompt": "قصة مصورة من 4 إطارات لقطة صغيرة تستكشف غابة سحرية",
    "size": "2K",
    "n": 4,
    "watermark": false
  }'
```

### C. صورة-إلى-صورة / التعديل المتسق متعدد الجولات

تدعم 5.5 / 5.0 Flash / 5.0 Pro من 1 إلى 10 صور مرجعية (مع إحداثيات `<bbox>x1 y1 x2 y2</bbox>`)؛ وتدعم Lite / 4.5 من 1 إلى 14 صورة. مع **Seedream 5.5** يُفضّل استخدام صور RGB مع `background: "opaque"` لضمان أعلى ثبات بين الجولات.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "أضف نظارات شمسية دائرية كلاسيكية للشخصية مع الحفاظ على ملامح الوجه وتسريحة الشعر والملابس والخلفية والتكوين كما هي",
    "image": [
      "https://example.com/assets/portrait_round1.png"
    ],
    "size": "2K",
    "output_format": "png",
    "background": "opaque",
    "watermark": false
  }'
```

### D. صور RGBA شفافة أصلية (`background: "transparent"`)

* **Seedream 5.5**: يدعم **نص-إلى-RGBA** و**صورة-إلى-RGBA** (حتى 10 مراجع عادية دون خلفية شفافة مسبقاً).
* **Seedream 5.0 Flash / Pro**: صورة PNG شفافة واحدة فقط.
* عند تعيين `background: "transparent"` يجب ضبط `output_format: "png"` (`jpeg` يسبب خطأ).

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "حامل أكريليك شفاف بطابع احتفالي مع إطار أبيض رفيع، خلفية شفافة",
    "size": "2K",
    "output_format": "png",
    "background": "transparent",
    "watermark": false
  }'
```

### E. تفكيك الطبقات الدقيق وOCR المنسّق (`layer_decomposition`)

* **Seedream 5.5**: صورة واحدة ← **خلفية 1 (`z_index=0`) + حتى 99 طبقة PNG شفافة**. استخدم `layer_decomposition_options.max_images` (`2–100`، الافتراضي `30`) و`text_recognition: true` لاستخراج OCR المنسّق لطبقات النص المنتظم.
* **Seedream 5.0 Flash / Pro**: خلفية 1 + حتى 16 طبقة؛ بدون `layer_decomposition_options` أو OCR.
* ملاحظة: **لا تمرّر `background`** أثناء تفكيك الطبقات (يسبب خطأ). `output_format` يخص الخلفية فقط والطبقات دائماً PNG شفافة، و`size` الافتراضي `auto`.

```json
{
  "model": "doubao-seedream-5-5-261028",
  "prompt": "فكّك نص العنوان والرسم الرئيسي والعناصر الزخرفية إلى طبقات مستقلة مع استكمال الخلفية طبيعياً",
  "image": "https://example.com/poster.png",
  "layer_decomposition": true,
  "layer_decomposition_options": {
    "max_images": 30,
    "text_recognition": true
  },
  "size": "auto",
  "output_format": "png",
  "watermark": false
}
```

---

## 2. قاموس المعاملات

| المعامل | النوع | مطلوب | الافتراضي | الوصف والقيود |
| :--- | :--- | :--- | :--- | :--- |
| `model` | string | **نعم** | - | `doubao-seedream-5-5-261028`، `doubao-seedream-5-0-flash-260915`، `doubao-seedream-5-0-pro-260628`، `doubao-seedream-5-0-260128` |
| `prompt` | string | مشروط | - | الوصف أو تعليمات التعديل (اختياري للتفكيك التلقائي) |
| `image` / `image_urls` | string / array | لا | - | رابط أو Base64 بأحرف صغيرة (`data:image/png;base64,...`). 5.5/5.0: 1–10 صور (≤30 MB، `[196, 6000×6000]`)؛ الطبقات: صورة `png/jpeg` واحدة (`[512×512, 6000×6000]`)؛ Lite/4.5: 1–14 |
| `size` / `resolution` | string | لا | `"2K"` (`"auto"` للطبقات) | الوضع 1: `1K`/`1.5K`/`2K` (مع `auto` للطبقات؛ Lite `2K`/`3K`/`4K`). الوضع 2 (توليد فقط): أبعاد `WxH` ضمن `[921600, 4624220]` ونسبة `[1/16, 16]` |
| `n` | integer | لا | `1` | عدد الصور (1–15). `n > 1` لـ 5.0 Lite / 4.5 فقط |
| `sequential_image_generation` | string | لا | `"disabled"` | `"auto"` / `"disabled"` (Lite / 4.5 فقط) |
| `sequential_image_generation_options` | object | لا | - | مثل `{"max_images": 4}` (Lite / 4.5 فقط) |
| `layer_decomposition` | boolean | لا | `false` | `true` تفعيل تفكيك الطبقات / `false` توليد عادي (5.5: 1 أساس+≤99؛ 5.0 Flash/Pro: ≤16) |
| `layer_decomposition_options` | object | لا | - | **Seedream 5.5 فقط**: `max_images` (integer، `[2, 100]`، الافتراضي `30`، أساس+طبقات)؛ `text_recognition` (boolean: `true` تفعيل / `false` تعطيل OCR للنصوص الغنية، الافتراضي `false`) |
| `background` | string | لا | 5.5:`"auto"`<br>5.0:`"opaque"` | `auto` / `transparent` / `opaque`. **لتوليد الصور فقط**؛ `transparent` يتطلب `output_format: "png"` |
| `output_format` | string | لا | 5.5:`"png"`<br>5.0:`"jpeg"` | `png` / `jpeg` (للخلفية فقط عند تفكيك الطبقات) |
| `response_format` | string | لا | `"url"` | `url` (صالح 24 ساعة) أو `b64_json` |
| `watermark` | boolean | لا | `true` | `true` علامة مائية "AI" أسفل اليمين / `false` بدون علامة مائية |
| `web_search` | boolean | لا | `false` | `true` تفعيل / `false` تعطيل البحث على الويب (**5.0 Lite فقط**؛ غير مدعوم في 5.5 / 5.0 Flash / Pro) |
| `stream` | boolean | لا | `false` | `true` بث متدفق / `false` دفعة واحدة (5.0 Lite / 4.5 فقط؛ غير مدعوم في 5.5 / 5.0 Flash / Pro) |
| `seed` | integer | لا | - | عدد صحيح للبذرة العشوائية (عشوائي عند عدم التمرير؛ القيمة نفسها تكرر النتيجة) |

---

## 3. بنية الاستجابة وOCR المنسّق

* **عادي**: `data[].url` (صالح 24 ساعة) أو `data[].b64_json`.
* **الطبقات**: مصفوفة مرتبة حسب `z_index` (`0` = الخلفية؛ البقية PNG شفافة مع `bounding_box.absolute` و`normalized` ضمن `[0, 1000]`).
* **OCR المنسّق (Seedream 5.5 فقط)**: تُرجع طبقات النص المنتظم `data[].text_recognition` (`text` و`lines[].bounding_box` و`lines[].runs[]` مع `text` و`style`: `similar_font_family`، `foreground_color`، `bold`، `italic`، `underline`، `strikethrough`، `shadow`، `translucent`).

---

## 4. مقارنة النماذج

| الميزة | Seedream 5.5 (الأحدث) | Seedream 5.0 Flash | Seedream 5.0 Pro | Seedream 5.0 Lite | Seedream 4.5 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Model ID** | `doubao-seedream-5-5-261028` | `doubao-seedream-5-0-flash-260915` | `doubao-seedream-5-0-pro-260628` | `doubao-seedream-5-0-260128` | `doubao-seedream-4-5-251128` |
| **صورة مفردة** | ✅ | ✅ | ✅ | ✅ | ✅ |
| **مجموعة (`n > 1`)** | ❌ (n=1) | ❌ (n=1) | ❌ (n=1) | ✅ (≤15) | ✅ (≤15) |
| **الصور المرجعية** | 1–10 | 1–10 | 1–10 | 1–14 | 1–14 |
| **RGBA (نص)** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **RGBA (صورة)** | ✅ (≤10 عادية) | ⚠️ PNG شفاف واحد | ⚠️ PNG شفاف واحد | ❌ | ❌ |
| **تفكيك الطبقات** | ✅ (1 + ≤99) | ✅ (1 + ≤16) | ✅ (1 + ≤16) | ❌ | ❌ |
| **حد الطبقات (`max_images`)** | ✅ (2–100، افتراضي 30) | ❌ | ❌ | ❌ | ❌ |
| **OCR المنسّق** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **البحث / البث** | ❌ / ❌ | ❌ / ❌ | ❌ / ❌ | ✅ / ✅ | ❌ / ✅ |
| **التنسيق / الخلفية الافتراضية** | `png` / `auto` | `jpeg` / `opaque` | `jpeg` / `opaque` | `jpeg` / — | `jpeg` / — |
