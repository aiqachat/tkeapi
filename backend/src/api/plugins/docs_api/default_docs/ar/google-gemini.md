# دليل واجهة برمجة التطبيقات الأصلية لـ Google Gemini

إذا كنت تستخدم Google SDK أو تنسيق طلبات Gemini، فاستدعِ المسارات أدناه باستخدام مفتاح API الخاص بك على المنصة. [وثائق Gemini API الرسمية](https://ai.google.dev/gemini-api/docs/generate-content/image-generation?hl=zh-cn)

### 1. توليد النصوص (Non-stream)
* **المسار الأصلي الرسمي**: `/v1/models/{model}:generateContent` (متوافق مع `/v1beta/models/{model}:generateContent`)
* **طريقة الطلب**: `POST`

### 2. التوليد المتدفق (Streaming)
* **المسار الأصلي الرسمي**: `/v1/models/{model}:streamGenerateContent` (متوافق مع `/v1beta/models/{model}:streamGenerateContent`)
* **طريقة الطلب**: `POST`

#### مثال حمولة الطلب الأساسية
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [
        {
          "text": "يرجى تقمص دور مساعد السفر الشخصي الخاص بي وتخطيط مسار رحلة لمدة 3 أيام لمشاهدة أزهار الكرز في كيوتو."
        }
      ]
    }
  ],
  "systemInstruction": {
    "parts": [
      {
        "text": "أنت مخطط رحلات محترف بأسلوب ودود ومرح."
      }
    ]
  },
  "generationConfig": {
    "temperature": 0.4,
    "maxOutputTokens": 2000,
    "responseMimeType": "text/plain"
  }
}
```

### 3. واجهة التفاعل الموحدة Interactions (v1 / v1beta)
* **المسار الأصلي الرسمي**: `/v1/interactions` (متوافق مع `/v1beta/interactions`)
* **طريقة الطلب**: `POST`

واجهة التفاعل الموحدة الجديدة من Google Gemini، تتيح تحديد `model` (أو `agent`) و`input` مباشرةً (نص، أو متعدد الوسائط، أو تفاعل متعدد الجولات)، مع دعم `system_instruction` و`tools` و`response_format` وغيرها من المعاملات الأصلية.

#### مثال حمولة الطلب الأساسية
```json
{
  "model": "gemini-2.5-flash",
  "input": "يرجى مساعدتي في وضع خطة رحلة لمدة 3 أيام لمشاهدة أزهار الكرز في كيوتو.",
  "system_instruction": "أنت مخطط رحلات محترف بأسلوب ودود ومرح.",
  "stream": false
}
```

#### طرق المصادقة (اختر واحدة من ثلاث)
* الترويسة القياسية: `Authorization: Bearer sk-your_token`
* ترويسة Google: `X-Goog-Api-Key: sk-your_token`
* معامل ذيل URL: `?key=sk-your_token`