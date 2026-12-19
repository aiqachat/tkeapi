# إكمال المحادثة (Chat)

متوافق مع OpenAI: `POST /v1/chat/completions`. وصول موحد إلى نماذج اللغة الكبيرة الرائدة.

* **المسار**: `https://{{domain}}/v1/chat/completions`
* **المصادقة**: `Authorization: Bearer sk-your_token_here`

في الإدخال متعدد الوسائط، غير `content` من سلسلة نصية إلى مصفوفة؛ راجع الأمثلة أدناه لمعرفة `type` لكل جزء. يعتمد دعم الصور/الصوت/الفيديو على النموذج المختار.

---

## 1. نص فقط

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "user", "content": "مرحبا، عرف بنفسك في جملة واحدة."}
    ],
    "stream": false
  }'
```

---

## 2. متعدد الوسائط: صورة + نص

`type: image_url`، ويدعم `url` روابط HTTP(S) أو `data:image/...;base64,...`.

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "ماذا يوجد في هذه الصورة؟ اشرح بإيجاز." },
          {
            "type": "image_url",
            "image_url": { "url": "https://example.com/cat.jpg" }
          }
        ]
      }
    ]
  }'
```

عند إرسال صور متعددة، ألحق أجزاء `image_url` إضافية.

---

## 3. متعدد الوسائط: صوت + نص

صيغتان شائعتان (اختر حسب قدرات النموذج):

**أ. أسلوب OpenAI عبر `input_audio` (base64)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o-audio-preview",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "ماذا يقول هذا المقطع الصوتي؟ لخصه باللغة العربية." },
          {
            "type": "input_audio",
            "input_audio": {
              "data": "<base64-audio>",
              "format": "wav"
            }
          }
        ]
      }
    ]
  }'
```

**ب. أسلوب URL عبر `audio_url` (تدعمه بعض القنوات)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-audio-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "يرجى تفريغ هذا المقطع الصوتي نصيا وتلخيصه." },
          {
            "type": "audio_url",
            "audio_url": { "url": "https://example.com/sample.wav" }
          }
        ]
      }
    ]
  }'
```

> تحويل النص إلى كلام (TTS) يستخدم نقطة نهاية مستقلة `POST /v1/audio/speech`، ولا يندرج ضمن تعدد وسائط `messages` في المحادثة.

---

## 4. متعدد الوسائط: فيديو + نص (لبعض النماذج)

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-video-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "لخص المحتوى الرئيسي لهذا الفيديو." },
          {
            "type": "video_url",
            "video_url": { "url": "https://example.com/demo.mp4" }
          }
        ]
      }
    ]
  }'
```

---

## 5. المعاملات الشائعة

| المعامل | النوع | مطلوب | الوصف |
| :--- | :--- | :--- | :--- |
| `model` | string | نعم | معرف النموذج |
| `messages` | array | نعم | `content`: سلسلة نصية أو `[text / image_url / input_audio / audio_url / video_url]` |
| `stream` | boolean | لا | `true` إرجاع متدفق (SSE) / `false` دفعة واحدة (الافتراضي `false`) |
| `temperature` | number | لا | 0~2 |
| `max_tokens` | integer | لا | الحد الأقصى لطول التوليد |

SDK: مكتبة `openai` الرسمية، مع تعيين `base_url="https://{{domain}}/v1"`، ووضع رمز المنصة (Token) في `api_key`.
