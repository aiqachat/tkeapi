# واجهة تحويل النص إلى كلام (Text-to-Speech)

نقطة نهاية تحويل النص إلى كلام المتوافقة مع معيار OpenAI: `POST /v1/audio/speech`.

### 1. تحويل النص إلى كلام
* **المسار**: `/v1/audio/speech`
* **طريقة الطلب**: `POST`
* **المصادقة**: `Authorization: Bearer sk-your_token`

#### معاملات الطلب
| المعامل | النوع | مطلوب | الوصف |
| :--- | :--- | :--- | :--- |
| `model` | `string` | نعم | اسم نموذج TTS مثل `tts-1` أو `tts-1-hd` أو `gpt-4o-mini-tts` (يدعم أيضاً معرفات نماذج الصوت المدمجة من المزودين الآخرين) |
| `input` | `string` | نعم | النص المراد تحويله إلى صوت؛ يعتمد الحد الأقصى للطول على مواصفات النموذج |
| `voice` | `string` | نعم | معرف الصوت: أصوات OpenAI القياسية (`alloy`, `echo`, `fable`, `onyx`, `nova`, `shimmer`, `ash`, `coral`, `sage`) أو معرف الصوت الخاص بالمزود |
| `response_format` | `string` | لا | صيغة الصوت الناتج: `mp3` (افتراضي)، `opus`، `aac`، `flac`، `wav`، `pcm` |
| `speed` | `number` | لا | مضاعف سرعة النطق (نطاق OpenAI القياسي `0.25`–`4.0`، الافتراضي `1.0`) |
| `instructions` | `string` | لا | اختياري، تعليمات الأسلوب والنبرة باللغة الطبيعية (للنماذج الداعمة مثل `gpt-4o-mini-tts`) |

#### مثال الاستدعاء
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -o output.mp3 \
  -d '{
    "model": "tts-1",
    "input": "مرحباً، أهلاً بك في خدمة تحويل النص إلى كلام الموحدة.",
    "voice": "alloy",
    "response_format": "mp3",
    "speed": 1.0
  }'
```

> [!NOTE]
> تعيد هذه النقطة تدفقاً صوتياً ثنائياً خاماً مباشرة (`Content-Type` بقيمة `audio/mpeg` أو نوع MIME المطابق) ويمكن حفظه كملف صوتي للتشغيل فوراً.

> [!TIP]
> أمثلة ومعاملات نماذج Doubao الصوتية (`doubao-seed-audio-1-5-261128` / `doubao-seed-tts-3.0` / `seed-tts-2.0` / `seed-audio-1.0`) في **[صوتيات Doubao]({{doc:volc-audio}})**.
> أمثلة ومعاملات نماذج Qwen الصوتية (`qwen-audio-3.1-tts-flash` / `plus` / `next`) في **[الصوت و TTS Qwen]({{doc:qwen-audio}})**.
