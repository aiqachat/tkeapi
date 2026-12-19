# دليل واجهة برمجة التطبيقات الأصلية لـ Anthropic Claude

مسار متوافق مع Anthropic Messages. يمكنك إرسال حمولة طلبات Claude مباشرةً (مثل `claude-3-5-sonnet-20241022`). [وثائق Messages API الرسمية](https://docs.anthropic.com/en/api/messages)

### 1. حوار توليد الرسائل (Messages API)
* **مسار الطلب**: `/v1/messages`
* **طريقة الطلب**: `POST`

#### شرح معاملات الطلب الأساسية
* **model** (string, مطلوب)
  تحديد اسم نموذج Claude، مثل `claude-3-5-sonnet-20241022`.
* **messages** (array, مطلوب)
  مصفوفة بيانات المحادثات التاريخية، ببنية مثل `[{"role": "user", "content": "مرحبا"}]`.
* **max_tokens** (integer, مطلوب)
  الحد الأقصى لعدد الرموز (Tokens) المولدة. ملاحظة: يشترط بروتوكول Anthropic الرسمي تعبئة هذا المعامل.
* **system** (string, اختياري)
  موجه النظام (System Prompt)، ويُستخدم لتحديد دور النموذج وسلوكه.
* **stream** (boolean, اختياري)
  `true` إرجاع متدفق حرفاً بحرف (SSE) / `false` إرجاع كامل دفعة واحدة (الافتراضي `false`).
* **temperature** (number, اختياري)
  درجة حرارة أخذ العينات، وتتراوح بين `0.0` و`1.0`.

#### مثال الاستدعاء (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "مرحبا، يرجى وصف خصائصك الأساسية في جملة واحدة."}
    ]
  }'
```

### 2. طرق مصادقة الواجهة
عند استدعاء واجهة Claude الأصلية، تدعم البوابة ترويستي المصادقة التاليتين:
1. **المصادقة الموحدة عبر Bearer Token (موصى به)**:
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **ترويسة مفتاح API الرسمي من Anthropic**:
   ```http
   x-api-key: sk-your_token
   ```