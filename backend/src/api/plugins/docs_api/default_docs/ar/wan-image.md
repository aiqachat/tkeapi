# توليد الصور عبر Qwen

متوافق مع OpenAI: `POST /v1/images/generations`. المسار الأصلي: `/api/v1/services/aigc/multimodal-generation/generation`. [واجهة برمجة تطبيقات توليد الصور](https://help.aliyun.com/zh/model-studio/qwen-image-generation-and-editing-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_2_0_0.4ef45598uDMl78)

> يرجى الرجوع إلى «قائمة النماذج المفتوحة» في المنصة لمعرفة معرفات النماذج الدقيقة. في المسار المتوافق مع OpenAI استخدم **`prompt` + `image` / `image_urls`**؛ ولا يُدعم كل من `messages` و`style` و`quality`.

---

## 1. التكامل المتوافق مع OpenAI (POST)

* **المسار**: `https://{{domain}}/v1/images/generations`
* **المصادقة**: `Authorization: Bearer sk-your_token`

### A. توليد الصورة من النص

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "مشهد ليلي لمدينة سايبربانك، انعكاسات نيون، واقعية فائقة الوضوح، تكوين سينمائي",
    "size": "1024*1024",
    "n": 1,
    "response_format": "url"
  }'
```

### B. مرجع صورة واحدة / توليد الصورة من الصورة

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "الشخصية من الصورة المرجعية تقف بجانب نافذة مكتبة وتنظر إلى البعيد، إضاءة طبيعية سينمائية",
    "image": "https://example.com/assets/character_face.jpg",
    "size": "1024*1024",
    "n": 1
  }'
```

### ج. التوليد بالاعتماد على صور مرجعية متعددة

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "استخدم مظهر الشخصية من الصورة الأولى وأجواء المشهد من الصورة الثانية، أسلوب رسم توضيحي موحد، ضوء طبيعي دافئ",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/scene.png"
    ],
    "size": "1280*720",
    "n": 2
  }'
```

### D. الموجه السلبي

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "مشهد ليلي لمدينة سايبربانك، انعكاسات نيون، واقعية فائقة الوضوح",
    "negative_prompt": "ضبابي، جودة منخفضة، مشوه، علامة مائية",
    "size": "1024*1024",
    "n": 1
  }'
```

---

## 2. قاموس المعاملات المتوافق مع OpenAI

| المعامل | النوع | مطلوب | الوصف |
| :--- | :--- | :---: | :--- |
| `model` | `string` | نعم | مثل `qwen-image-3.0-pro` |
| `prompt` | `string` | نعم | الوصف البصري |
| `negative_prompt` | `string` | لا | الموجه السلبي |
| `image` | `string / array` | لا | رابط الصورة المرجعية؛ سلسلة نصية واحدة أو مصفوفة روابط |
| `image_urls` | `array` | لا | مصفوفة روابط مرجعية لعدة صور (مكافئة لمصفوفة `image`؛ اختر أيهما) |
| `size` | `string` | لا | مثل `1024*1024` أو `1280*720`؛ يتم تحويل `1024x1024` تلقائياً إلى `*` |
| `n` | `integer` | لا | عدد الصور المراد توليدها، الافتراضي `1` |
| `response_format` | `string` | لا | `url` (افتراضي، رابط الصورة) أو `b64_json` (ترميز Base64) |

---

## 3. المسارات الأصلية لـ Alibaba Bailian (موجز)

| القدرة | المسار |
| :--- | :--- |
| إرسال صورة | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| استعلام غير متزامن | `GET /api/v1/tasks/{task_id}` |

تُمرّر الحمولات التي تحتوي بالفعل على البنية الرسمية `input` / `parameters` كما هي؛ تتطلب المهام غير المتزامنة الترويسة `X-DashScope-Async: enable`.

---

## 4. مثال الاستجابة (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/qwen_img_1.png" },
    { "url": "https://example.com/output/qwen_img_2.png" }
  ]
}
```
