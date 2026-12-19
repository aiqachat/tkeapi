# واجهات المحادثة والاستجابات

واجهة محادثة متوافقة مع OpenAI. اتبع الأمثلة أدناه للربط مباشرة.

### 1. واجهة إكمال المحادثة (Chat Completions)
* **المسار**: `/v1/chat/completions`
* **طريقة الطلب**: `POST`

#### شرح معاملات الطلب الأساسية
| اسم المعامل | النوع | مطلوب | الوصف |
| :--- | :--- | :--- | :--- |
| `model` | `string` | نعم | اسم النموذج المستهدف، مثل `gpt-4o`, `claude-3-5-sonnet-20241022`, `gemini-1.5-pro` |
| `messages` | `array` | نعم | مصفوفة رسائل المحادثة التاريخية، مثل `[{"role": "user", "content": "مرحبا"}]` |
| `stream` | `boolean` | لا | `true` إرجاع متدفق حرفاً بحرف (SSE) / `false` إرجاع كامل دفعة واحدة (الافتراضي `false`) |
| `temperature` | `number` | لا | درجة حرارة أخذ العينات (0~2)، كلما زادت القيمة زادت العشوائية، يُوصى بـ `0.7` ~ `1.0` |
| `max_tokens` | `integer` | لا | الحد الأقصى لعدد الرموز (Tokens) التي يولدها النموذج |
| `tools` | `array` | لا | قائمة الأدوات القابلة للاستدعاء بواسطة النموذج (Function Calling) |

#### مثال استدعاء عبر سطر الأوامر (Curl)
```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "system", "content": "You are a helpful assistant."},
      {"role": "user", "content": "يرجى شرح مفهوم التشابك الكمي."}
    ],
    "stream": false
  }'
```

### 2. واجهة الاستجابات (Responses)
* **المسار**: `/v1/responses`
* **طريقة الطلب**: `POST`

> [!NOTE]
> إذا كان العميل يستخدم بالفعل تنسيق حمولة Responses، فيمكنه استدعاء `/v1/responses`. تظل الفوترة والحصص وسجلات الاستخدام سارية.

#### مثال الطلب
```json
{
  "model": "gpt-4o",
  "input": [
    {"role": "user", "content": "محتوى الطلب الممرر مباشرة"}
  ],
  "stream": false
} 
```