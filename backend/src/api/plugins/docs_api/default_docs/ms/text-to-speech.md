# API Teks-ke-Pertuturan (Text-to-Speech)

Titik akhir sintesis pertuturan serasi piawaian OpenAI: `POST /v1/audio/speech`.

### 1. Titik Akhir Sintesis Pertuturan
* **Laluan**: `/v1/audio/speech`
* **Kaedah**: `POST`
* **Pengesahan**: `Authorization: Bearer sk-your_token`

#### Parameter Permintaan
| Parameter | Jenis | Wajib | Penerangan |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Ya | Nama model TTS seperti `tts-1`, `tts-1-hd`, `gpt-4o-mini-tts` (turut serasi dengan ID model audio vendor yang disepadukan pada platform) |
| `input` | `string` | Ya | Teks untuk disintesis kepada pertuturan; had panjang bergantung pada spesifikasi model |
| `voice` | `string` | Ya | Pengecam suara: suara piawai OpenAI (`alloy`, `echo`, `fable`, `onyx`, `nova`, `shimmer`, `ash`, `coral`, `sage`) atau ID suara vendor yang sepadan |
| `response_format` | `string` | Tidak | Format audio output: `mp3` (lalai), `opus`, `aac`, `flac`, `wav`, `pcm` |
| `speed` | `number` | Tidak | Pengganda kelajuan pertuturan (julat piawai OpenAI `0.25`–`4.0`, lalai `1.0`) |
| `instructions` | `string` | Tidak | Pilihan, arahan gaya/emosi bahasa semula jadi (untuk model yang menyokong seperti `gpt-4o-mini-tts`) |

#### Contoh Panggilan
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -o output.mp3 \
  -d '{
    "model": "tts-1",
    "input": "Helo, selamat datang ke perkhidmatan teks-ke-pertuturan bersepadu.",
    "voice": "alloy",
    "response_format": "mp3",
    "speed": 1.0
  }'
```

> [!NOTE]
> Titik akhir ini mengembalikan strim audio binari mentah (`Content-Type` ialah `audio/mpeg` atau MIME format berkaitan) yang boleh disimpan terus sebagai fail audio.

> [!TIP]
> Contoh dan parameter model audio Doubao (`doubao-seed-audio-1-5-261128`, `doubao-seed-tts-3.0`, `seed-tts-2.0`, `seed-audio-1.0`) lihat **[Audio & TTS Doubao]({{doc:volc-audio}})**.
> Contoh dan parameter model audio Qwen (`qwen-audio-3.1-tts-flash`, `plus`, `next`) lihat **[Audio & TTS Qwen]({{doc:qwen-audio}})**.
