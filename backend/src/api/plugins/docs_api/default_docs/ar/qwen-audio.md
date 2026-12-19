# الصوت و TTS Qwen

يدعم المسار المتوافق مع OpenAI (صوت ثنائي) ومسار Alibaba DashScope الأصلي (JSON كامل). [التوثيق الرسمي](https://help.aliyun.com/zh/model-studio/qwen-tts)

## مرجع سريع للنماذج والمسارات

| النموذج | القدرات | متوافق OpenAI (ثنائي) | DashScope الأصلي (JSON) | المواصفات | الفوترة |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `qwen-audio-3.1-tts-flash` | TTS سريع، `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | أصوات 3.1؛ `mp3`/`wav`/`pcm`؛ `16000`/`24000`/`48000` | رموز الإدخال/الإخراج |
| `qwen-audio-3.1-tts-plus` | TTS عالي التعبير، `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | نفس الأعلى | أحرف (غير ASCII=2، ASCII=1) |
| `qwen-audio-3.1-tts-next` | توليد صوت شامل (حوارات/مؤثرات/ستيريو/≤3 مراجع) | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | بلا صوت ثابت؛ `wav`/`mp3`/`pcm`؛ `24000`/`48000`؛ 1/2 قناة | رموز الإدخال/الإخراج |

> [!TIP]
> للملف الصوتي المباشر: `POST /v1/audio/speech`؛ لـ JSON الأصلي (`request_id`/`output.audio`/`usage`) أو DashScope SDK: `/api/v1/services/audio/tts/SpeechSynthesizer`. المصادقة: `Authorization: Bearer sk-your_token`.

---

## 1. تحويل النص إلى كلام 3.1 (`qwen-audio-3.1-tts-flash` / `plus`)

### متوافق مع OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": "مرحباً بك في Qwen TTS 3.1.",
    "voice": "longanhuan_v3.1",
    "response_format": "mp3",
    "sample_rate": 24000,
    "instructions": "نبرة دافئة وطبيعية بإيقاع متزن"
  }'
```
* بدّل إلى `qwen-audio-3.1-tts-plus` للتعبير الأعلى؛ عند ترك `voice` أو تمرير أصوات OpenAI/Doubao يُعاد تعيينه إلى `longanhuan_v3.1`؛ الافتراضي `mp3`/`24000`.

### DashScope الأصلي (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": { "text": "مرحباً بك في Qwen TTS 3.1.", "voice": "longanhuan_v3.1", "format": "mp3", "sample_rate": 24000, "instructions": "نبرة دافئة وطبيعية بإيقاع متزن" }
  }'
```
* يمرر JSON الأصلي (`request_id`، `output.audio.url`/`data`، `usage`)؛ ويعتمد `plus` على `usage.characters` (غير ASCII=**2**، ASCII=**1**).

---

## 2. توليد الصوت (`qwen-audio-3.1-tts-next`)

يولّد حوارات متعددة المتحدثين وأجواء ستيريو ومؤثرات صوتية (≤3 مقاطع مرجعية اختيارية).

### متوافق مع OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": "مقهى ليلي ممطر، @voice1 يقول بدفء: مضى وقت طويل. يبدأ عزف بيانو هادئ.",
    "audio_urls": ["https://example.com/voice.wav"],
    "response_format": "wav",
    "sample_rate": 48000,
    "channels": 2
  }'
```
* `audio_urls` اختياري (≤3)؛ الافتراضي `wav`/`48000`/`channels: 2` (ستيريو، أو `1` أحادي).

### DashScope الأصلي (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": {
      "text_prompt": "شارع ممطر، @voice1 يسأل بهدوء: هل تأكدت الخطة؟ @voice2 يبتسم: تمت المراجعة، نبدأ غداً.",
      "references": [{ "audio_url": "https://example.com/a.wav" }, { "audio_url": "https://example.com/b.wav" }],
      "format": "wav", "sample_rate": 48000, "channels": 2
    }
  }'
```
* يحوّل `@音频1`–`@音频3` تلقائياً إلى `@voice1`–`@voice3`، ويكمل وسوم `@voiceN` بالبداية عند تمرير مراجع دون ذكرها.

---

## 3. مرجع الأصوات السريع

لـ `flash`/`plus` فقط (`next` يُوجَّه بالوصف أو `references`). الدليل أدناه يعرض **Qwen 3.1** افتراضياً مع البحث والنسخ والاستماع.

| الفئة | أصوات شائعة (انقر للنسخ) |
| :--- | :--- |
| **صيني نسائي** | Longanhuan `longanhuan_v3.1` · Longanqian `longanqian_v3.1` · Longanlingxin `longanlingxin_v3.1` · Longanfengyue `longanfengyue_v3.1` · Longanyun `longanyun_v3.1` |
| **صيني رجالي** | Xunanchuan `xunanchuan_v3.1` · Longanran `longanran_v3.1` · Longanyang `longanyang_v3.1` |
| **إنجليزي / متعدد اللغات** | Beth `beth_v3.1` · Betty `betty_v3.1` · Cally `cally_v3.1` |
