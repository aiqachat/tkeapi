# توليد 3D Volcengine

متوافق مع OpenAI: `POST /v1/3d/generations`؛ المسار الأصلي: `POST /api/v3/contents/generations/tasks`. [واجهة توليد 3D](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## نظرة عامة على القدرات

| المعيار | Seed3D | Hyper3D | Hitem3D |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **نص إلى 3D** | ✗ (صورة مفردة فقط) | ✓ (Prompt بالإنجليزية فقط) | ✗ (تتطلب صورة) |
| **صورة مفردة إلى 3D** | ✓ | ✓ | ✓ |
| **صور / زوايا متعددة إلى 3D** | ✗ | ✓ | ✓ |
| **صيغ الملفات الناتجة** | `glb` (افتراضي) / `obj` / `usd` / `usdz` | `glb` (افتراضي) / `obj` / `fbx` / `usdz` وغيرها | `1=obj` (افتراضي) / `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **الفوترة** | `usage.completion_tokens` (استرداد عند الفشل أو الإلغاء بالانتظار) | كما على اليمين | كما على اليمين |

## سيناريوهات وأمثلة الطلبات

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D صورة مفردة إلى 3D (`doubao-seed3d-2-0-260328`)
> **ملاحظة**: يدعم صورة مفردة فقط؛ لا يدعم النص الصرف أو الصور المتعددة.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. Hyper3D نص / صورة إلى 3D (`hyper3d-gen2-260112`)
> **ملاحظة**: نص إنجليزي فقط (أضف `images` لصورة واحدة أو عدة صور)؛ مرّر الحقول بالمستوى الأعلى عبر مسار OpenAI.

```json
{
  "model": "hyper3d-gen2-260112",
  "prompt": "A futuristic cybernetic robotic cat figurine, studio lighting",
  "material": "PBR",
  "mesh_mode": "Quad",
  "subdivision_level": "high",
  "file_format": "glb",
  "bbox_condition": [100, 100, 100],
  "hd_texture": true,
  "seed": 42
}
```

### C. Hitem3D زوايا متعددة إلى 3D (`hitem3d-2-0-251223`)
> **ملاحظة**: يدعم صورة مفردة أو زوايا متعددة؛ مرّر الحقول بالمستوى الأعلى في OpenAI، وتُحوّل الصيغ مثل `"glb"` تلقائياً إلى الأرقام `1..5`.

```json
{
  "model": "hitem3d-2-0-251223",
  "images": [
    "https://example.com/front.png",
    "https://example.com/side.png",
    "https://example.com/back.png"
  ],
  "resolution": "1536",
  "face": 2000000,
  "request_type": 3,
  "file_format": "glb"
}
```

### D. التمرير الأصلي لـ Volcengine (`/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed3d-2-0-260328",
    "content": [
      { "type": "image_url", "image_url": { "url": "https://example.com/object.png" } }
    ],
    "file_format": "glb",
    "subdivision_level": "medium"
  }'
```
* **استعلام**: `GET /api/v3/contents/generations/tasks/{task_id}` · **إلغاء**: `DELETE /api/v3/contents/generations/tasks/{task_id}` · **قائمة**: `GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## أمثلة الاستجابة والاستطلاع

### استجابة متوافقة مع OpenAI (`GET /v1/3d/generations/{id}`)
```json
{
  "id": "cgt-20260401000000-abcde",
  "object": "3d.generation",
  "status": "completed",
  "created": 1775000000,
  "data": [{ "url": "https://example.com/output/model.zip" }],
  "usage": { "prompt_tokens": 0, "completion_tokens": 12000, "total_tokens": 12000 }
}
```

### استجابة Volcengine الأصلية (`GET /api/v3/contents/generations/tasks/{id}`)
```json
{
  "id": "cgt-20260401000000-abcde",
  "model": "doubao-seed3d-2-0-260328",
  "status": "succeeded",
  "content": { "file_url": "https://example.com/output/model.zip" },
  "usage": { "completion_tokens": 12000, "total_tokens": 12000 },
  "created_at": 1775000000,
  "updated_at": 1775000180
}
```
> الروابط الناتجة ذات صلاحية محدودة — يُرجى تنزيلها فور الاكتمال (أو تفعيل تخزين الكائنات للحصول على روابط دائمة).

## قاموس المعاملات الكامل

| المعامل | النوع | ينطبق على | الوصف |
| :--- | :--- | :--- | :--- |
| `model` | `string` | عام | مطلوب، معرّف النموذج (متوافق مع الأسماء المخصصة ونقاط Ark `ep-xxx`) |
| `prompt` | `string` | Hyper3D | نص وصفي بالإنجليزية |
| `images` / `image_urls` | `array` | عام | روابط صور أو Base64 (صورة واحدة في Seed3D، متعددة في Hyper3D/Hitem3D) |
| `file_format` | `string \| integer` | عام | Seed3D: `glb` (افتراضي)/`obj`/`usd`/`usdz`؛ Hyper3D: `glb` (افتراضي) إلخ (`fileformat`/`ff` مقبولة)؛ Hitem3D: `1=obj` (افتراضي)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz` (تُحوّل النصوص تلقائياً) |
| `subdivision_level` | `string` | Seed3D / Hyper3D | مستوى التفصيل: `low` / `medium` (افتراضي) / `high` (يقبل Hyper3D كذلك `subdivisionlevel`/`sl`) |
| `seed` | `integer` | Hyper3D | بذرة عشوائية |
| `material` | `string` | Hyper3D | نوع الخامة، الافتراضي `"PBR"` (`Shaded` / `All` إلخ) |
| `mesh_mode` | `string` | Hyper3D | بنية الشبكة، الافتراضي `"Quad"` (`Raw` إلخ) |
| `quality_override` | `number` | Hyper3D | حد مخصص لعدد الأوجه |
| `addons` | `string` | Hyper3D | إضافات تحسين الإكساء، مثل `"HighPack"` |
| `use_original_alpha` | `boolean` | Hyper3D | حفظ شفافية Alpha، الافتراضي `false` |
| `bbox_condition` | `integer[]` | Hyper3D | أبعاد الصندوق المحيط، مثل `[100, 100, 100]` |
| `TAPose` | `boolean` | Hyper3D | وضعية التجهيز القياسية A/T-Pose، الافتراضي `false` |
| `hd_texture` | `boolean` | Hyper3D | إكساء عالي الدقة (HD)، الافتراضي `false` |
| `resolution` | `string` | Hitem3D | الدقة، الافتراضي `"1536"` (`"512"`/`"1024"`/`"1536"`/`"1536pro"`) |
| `face` | `integer` | Hitem3D | عدد الأوجه المستهدف، مثل `2000000` |
| `request_type` | `integer` | Hitem3D | نوع طلب التوليد، الافتراضي `3` |
| `multi_images_bit` | `string` | Hitem3D | قناع بتات اتجاه الصور متعددة الزوايا |
| `callback_url` | `string` | عام | رابط Webhook عند الاكتمال (يتطلب HTTPS عام) |
| `content` | `array` | أصلي | مصفوفة متعددة الوسائط أصلية لمسار `/api/v3/contents/generations/tasks` |

> في مسار OpenAI مرّر المعاملات بالمستوى الأعلى مباشرة؛ وفي المسار الأصلي اكتب خيارات Hyper3D / Hitem3D بصيغة `--<flag> <value>` داخل `content.text`.
