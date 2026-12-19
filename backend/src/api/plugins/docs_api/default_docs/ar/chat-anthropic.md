# رسائل المحادثة (Anthropic)

مسار متوافق مع Anthropic: `POST /v1/messages`، مناسب للأنظمة المدمجة مع Anthropic SDK أو البروتوكول الأصلي. [Messages API](https://docs.anthropic.com/en/api/messages)

* **المسار**: `https://{{domain}}/v1/messages`
* **المصادقة**: `x-api-key: sk-your_token_here`
* **الترويسة المطلوبة**: `anthropic-version: 2023-06-01`
* **`max_tokens`**: مطلوب

في الإدخال متعدد الوسائط يكون `content` مصفوفة؛ تستخدم الصور `type: image`، وتدعم **base64 فقط** (`source.type = base64`)، ولا يُدعم تمرير روابط URL.

---

## 1. نص فقط

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "مرحبا، عرف بنفسك في جملة واحدة."}
    ]
  }'
```

---

## 2. متعدد الوسائط: صورة + نص (Base64)

يجب أن يكون `data` بصيغة **base64 خام** (دون البادئة `data:image/...;base64,`).

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/jpeg",
              "data": "<raw-base64>"
            }
          },
          { "type": "text", "text": "ماذا يوجد في هذه الصورة؟ اشرح بإيجاز." }
        ]
      }
    ]
  }'
```

`media_type`: `image/jpeg`، `image/png`، `image/gif`، `image/webp`.

---

## 3. متعدد الوسائط: مقارنة عدة صور

تابع إلحاق أجزاء `image` بصيغة base64، ثم ألحق جزء `text`:

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-a>"
            }
          },
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-b>"
            }
          },
          { "type": "text", "text": "قارن بين الاختلافات في هاتين الصورتين." }
        ]
      }
    ]
  }'
```

---

## 4. المعاملات الشائعة

| المعامل | النوع | مطلوب | الوصف |
| :--- | :--- | :--- | :--- |
| `model` | string | نعم | معرف نموذج Claude |
| `messages` | array | نعم | `content`: سلسلة نصية، أو `[text / image(base64)]` |
| `max_tokens` | integer | نعم | الحد الأقصى لطول التوليد |
| `stream` | boolean | لا | `true` إرجاع متدفق (SSE) / `false` دفعة واحدة (الافتراضي `false`) |
| `temperature` | number | لا | 0~1 |
| `system` | string | لا | موجه النظام (حقل على المستوى الأعلى، وليس داخل messages) |

SDK: مكتبة `anthropic` الرسمية، مع تعيين `base_url="https://{{domain}}"` (تضيف `/v1` تلقائياً)، ووضع رمز المنصة (Token) في `api_key`.

> للمحادثات المتوافقة مع OpenAI (`/v1/chat/completions`)، راجع قائمة «المحادثة Chat».
