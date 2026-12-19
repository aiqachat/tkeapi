# Audio & TTS Qwen

Menyokong OpenAI serasi (audio binari) dan Alibaba DashScope asli (JSON penuh). [Dokumen Rasmi](https://help.aliyun.com/zh/model-studio/qwen-tts)

## Rujukan Pantas Model & Laluan

| Model | Keupayaan | Serasi OpenAI (Binari) | Asli DashScope (JSON) | Spesifikasi | Pengebilan |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `qwen-audio-3.1-tts-flash` | TTS pantas, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Suara 3.1; `mp3`/`wav`/`pcm`; `16000`/`24000`/`48000` | Token input/output |
| `qwen-audio-3.1-tts-plus` | TTS ekspresif tinggi, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Sama di atas | Aksara (bukan ASCII=2, ASCII=1) |
| `qwen-audio-3.1-tts-next` | Penjanaan audio (dialog/SFX/ambien stereo/≤3 rujukan) | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Tanpa suara tetap; `wav`/`mp3`/`pcm`; `24000`/`48000`; 1/2 saluran | Token input/output |

> [!TIP]
> Audio binari terus guna `POST /v1/audio/speech`; JSON asli (`request_id`/`output.audio`/`usage`) atau SDK DashScope guna `/api/v1/services/audio/tts/SpeechSynthesizer`. Pengesahan: `Authorization: Bearer sk-your_token`.

---

## 1. Sintesis Pertuturan 3.1 (`qwen-audio-3.1-tts-flash` / `plus`)

### Serasi OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": "Hai, selamat datang ke Qwen TTS 3.1.",
    "voice": "longanhuan_v3.1",
    "response_format": "mp3",
    "sample_rate": 24000,
    "instructions": "Mesra semula jadi, tempo sederhana"
  }'
```
* Tukar `qwen-audio-3.1-tts-plus` untuk versi ekspresif; `voice` kosong atau suara OpenAI/Doubao kembali ke `longanhuan_v3.1`; lalai `mp3`/`24000`.

### Asli DashScope (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": { "text": "Hai, selamat datang ke Qwen TTS 3.1.", "voice": "longanhuan_v3.1", "format": "mp3", "sample_rate": 24000, "instructions": "Mesra semula jadi, tempo sederhana" }
  }'
```
* Lulus terus JSON asli (`request_id`, `output.audio.url`/`data`, `usage`); `plus` utamakan `usage.characters` (bukan ASCII=**2**, ASCII=**1**).

---

## 2. Penjanaan Audio (`qwen-audio-3.1-tts-next`)

Menjana dialog berbilang watak, ambien stereo dan kesan bunyi (≤3 audio rujukan pilihan).

### Serasi OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": "Kafe malam hujan, @voice1 berkata mesra: Lama tidak berjumpa. Piano lembut mula bermain.",
    "audio_urls": ["https://example.com/voice.wav"],
    "response_format": "wav",
    "sample_rate": 48000,
    "channels": 2
  }'
```
* `audio_urls` pilihan (≤3); lalai `wav`/`48000`/`channels: 2` (stereo, boleh pilih `1` mono).

### Asli DashScope (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": {
      "text_prompt": "Jalan hujan, @voice1 bertanya tenang: Pelan disahkan? @voice2 senyum menjawab: Disemak, mula esok.",
      "references": [{ "audio_url": "https://example.com/a.wav" }, { "audio_url": "https://example.com/b.wav" }],
      "format": "wav", "sample_rate": 48000, "channels": 2
    }
  }'
```
* Menukar `@音频1`–`@音频3` ke `@voice1`–`@voice3` secara automatik, dan menambah `@voiceN` di awal jika rujukan diberi tanpa sebutan.

---

## 3. Rujukan Pantas Suara

Untuk `flash`/`plus` sahaja (`next` dikawal prom atau `references`). Katalog di bawah memilih **Qwen 3.1** secara lalai dengan carian, salin dan pratonton.

| Kategori | Suara Popular (Klik Salin) |
| :--- | :--- |
| **Wanita Cina** | Longanhuan `longanhuan_v3.1` · Longanqian `longanqian_v3.1` · Longanlingxin `longanlingxin_v3.1` · Longanfengyue `longanfengyue_v3.1` · Longanyun `longanyun_v3.1` |
| **Lelaki Cina** | Xunanchuan `xunanchuan_v3.1` · Longanran `longanran_v3.1` · Longanyang `longanyang_v3.1` |
| **Inggeris / Pelbagai Bahasa** | Beth `beth_v3.1` · Betty `betty_v3.1` · Cally `cally_v3.1` |
