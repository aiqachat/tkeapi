# Audio & TTS Doubao

Menyokong kedua-dua laluan serasi OpenAI (audio binari) dan asli Volcengine (JSONL/SSE/JSON). [Dok Audio 1.5](https://docs.volcengine.com/docs/ark/generate-audio-api?lang=zh) · [Dok 3.0](https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh) · [Dok 2.0](https://www.volcengine.com/docs/6561/1598757)

## Ringkasan Model & Laluan

| Model | Keupayaan | OpenAI (Binari) | Asli Volcengine (Terus) | Suara / Format / Kelajuan | Bil |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `doubao-seed-audio-1-5-261128` (Disyorkan Audio Gen) | ≤6 min, rujukan audio/imej/video, pemisahan trek (≤6), alih suara 30 bahasa | `POST /v1/audio/speech` | `POST /api/v3/contents/generations` (JSON) | 2.0 `speaker://` (≤6); `wav`/`mp3`/`pcm`/`ogg_opus`; `-50`–`100` | `usage.duration_ms` (4 kadar/min) |
| `doubao-seed-tts-3.0` (Syorkan) | 100+ bahasa/dialek, tag emosi, `instructions`, cap masa | `POST /v1/audio/speech` | `POST /api/v3/text-to-speech/{voice_id}/streaming` (JSONL) | **3.0 sahaja**; `mp3`/`ogg_opus`/`pcm`; `0.5`–`2.0` | Aksara input (Han=2, lain=1) |
| `seed-tts-2.0` | Berbilang bahasa klasik, SSE/Chunked, `mix_speaker` | `POST /v1/audio/speech` | `POST /api/v3/tts/unidirectional/sse` (SSE)<br>`POST /api/v3/tts/unidirectional` (Chunked) | Suara 2.0; `mp3`/`wav`/`pcm`/`ogg_opus`; `-50`–`100` | `usage.text_words` huluan |
| `seed-audio-1.0` | Dialog/SFX/ambien (≤120s), rujukan imej/audio | `POST /v1/audio/speech` | `POST /api/v3/tts/create` (JSON) | Pilihan `speaker` 2.0 (`@音频N` wajib); sama | Saat `original_duration` |

> [!TIP]
> Guna `POST /v1/audio/speech` untuk fail audio terus; guna `/api/v3/...` untuk SDK Volcengine, cap masa `alignment`, atau JSON mentah. Pengesahan: `Authorization: Bearer sk-...` atau `X-Api-Key: sk-...` (`X-Api-Key` disyorkan bagi 2.0 asli).

---

## 1. Penjanaan Audio 1.5 (`doubao-seed-audio-1-5-261128`)

Titik akhir segerak Volcengine Ark untuk **teks-ke-audio, rujukan multimodal (audio/imej/video), pemisahan trek (≤6) dan alih suara video (30 bahasa)** (sehingga 6 minit, 10,000 aksara).

### Panggilan Pantas Serasi OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "input": "Female narrator (@音频1): [0.5s:5.0s] Welcome to Doubao Seed Audio 1.5.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "wav",
    "sample_rate": 44100,
    "watermark": false
  }'
```
* `voice` auto-awalan `speaker://`; sokong `image_url` (≤1), `audio_urls` (≤6), `video_url` (≤1), `watermark` (`true` tambah tera air / `false` tiada, lalai `false`). Lalai `wav` / `44100` Hz (`40000` dibuang; `ogg_opus` hanya `48000`).

### Volcengine Ark Natif (`POST /api/v3/contents/generations`)
```bash
# Multimodal ref (reference_audio / reference_image / reference_video), Stem Separation (role: "separate_audio"), or Video Dubbing (role: "dubbing_video" + dubbing_config)
curl -X POST https://{{domain}}/api/v3/contents/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "content": [
      { "type": "text", "text": "Use @音频1 voice with gentle rain ambience: We finally arrived." },
      { "type": "audio_url", "audio_url": { "url": "speaker://zh_female_vv_uranus_bigtts" }, "role": "reference_audio" },
      { "type": "video_url", "video_url": { "url": "https://example.com/scene.mp4" }, "role": "reference_video" }
    ],
    "output_format": "wav",
    "audio_config": { "sample_rate": 44100 },
    "include": ["video_url", "subtitles.srt"]
  }'
```
* Pengebilan mengikut `usage.duration_ms` (dibundarkan ke saat penuh, dikira per minit; tiada caj jika gagal): Teks/Ruj tanpa video `1.00`, Ruj video `6.00`, Alih suara `4.00`, Pemisahan `0.35` CNY/min. URL sah 24 jam.

---

## 2. Doubao Seed TTS 3.0 (`doubao-seed-tts-3.0`)

### Serasi OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "doubao-seed-tts-3.0",
    "input": "Helo, selamat datang ke Doubao Seed TTS 3.0.",
    "voice": "multi_female_tuanzi_v3_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 1.0,
    "instructions": "lembut dan semula jadi"
  }'
```
* Nota serasi: `wav`→`mp3`, `pcm` tanpa `bit_rate`, `instructions` rentetan/tatasusunan; medan `output_format`/`voice_settings` serta `session_id`/`pronunciation_dictionary`/`watermark`/`text_normalization`/`enable_markdown_filter`/`silence_duration` boleh dihantar rata.

### Asli Volcengine (`POST /api/v3/text-to-speech/{voice_id}/streaming`)
```bash
curl -X POST https://{{domain}}/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "text": "Helo, selamat datang ke Doubao Seed TTS 3.0.",
    "model_id": "doubao-seed-tts-3.0",
    "language_code": "auto",
    "output_format": { "format": "mp3", "sample_rate": 24000, "bit_rate": 64000 },
    "voice_settings": { "speed": 1.0, "volume": 1.0, "pitch": 0, "instructions": ["lembut dan semula jadi"] },
    "enable_subtitle": true
  }'
```
* Teruskan strim JSONL (`ready`/`audio` Base64/`alignment`/`final`); `{"event":"error",...}` dalam strim dibayar balik automatik (kos sifar).

| Parameter | Wajib | Penerangan |
| :--- | :--- | :--- |
| `voice_id` (laluan)/`voice` | **Ya** | ID suara 3.0 atau klon (1.0/2.0 tidak disokong) |
| `text` / `input` | **Ya*** | Teks (≤10,000 aksara, tag emosi); eksklusif dengan `ssml` di laluan asli |
| `ssml` | Tidak | SSML di laluan asli (eksklusif dengan `text`) |
| `model_id` / `model` | Tidak* | Wajib pada `/v1/audio/speech` (`doubao-seed-tts-3.0`); pilihan di asli (lalai sama) |
| `language_code` | Tidak | Bahasa/dialek, lalai `auto` (cth. `zh-CN-x-sichuan`) |
| `output_format` | Tidak | `format` (`mp3`/`ogg_opus`/`pcm`), `sample_rate` (`48000` untuk `ogg_opus`, lalai `24000`), `bit_rate` (`64000`/`160000`) |
| `voice_settings` | Tidak | `speed`/`volume` (`0.5`–`2.0`), `pitch` (`-12`–`12`), `instructions` (tatasusunan), `similarity_boost`, `dialect_boost` |
| `enable_subtitle` | Tidak | `true` output cap masa `alignment` / `false` tiada output (lalai `false`, JSONL asli sahaja) |

> [!NOTE]
> **Kiraan Aksara 3.0**: Han/Kanji = **2**, lain-lain = **1**. Contoh: `你好，world!` = **11**, `日本のアニメ` = **8**.

---

## 3. Doubao TTS 2.0 (`seed-tts-2.0`)

### Serasi OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "seed-tts-2.0",
    "input": "Helo, selamat datang ke Doubao TTS 2.0.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 0
  }'
```
* `speed` dipetakan kepada `audio_params.speech_rate` (`-50`–`100`, `0` normal, `100`=2x, `-50`=0.5x); `mix_speaker` disokong.

### Asli Volcengine (`SSE` / `Chunked`)
* **Laluan**: `POST /api/v3/tts/unidirectional/sse` (SSE) atau `/api/v3/tts/unidirectional` (Chunked); tetapkan model melalui `X-Api-Resource-Id` atau `model`.
```bash
curl -X POST https://{{domain}}/api/v3/tts/unidirectional/sse \
  -H "X-Api-Key: sk-your_token" \
  -H "X-Api-Resource-Id: seed-tts-2.0" \
  -H "Content-Type: application/json" \
  -d '{
    "user": { "uid": "demo_user" },
    "req_params": {
      "text": "Helo, selamat datang ke Doubao TTS 2.0.",
      "speaker": "zh_female_vv_uranus_bigtts",
      "audio_params": { "format": "mp3", "sample_rate": 24000, "speech_rate": 0 }
    }
  }'
```
* Teruskan bingkai JSON rasmi (`code: 0/3000` Base64 `data`, `code: 20000000` tamat dengan `usage.text_words`).

---

## 4. Penjanaan Audio 1.0 (`seed-audio-1.0`)

Dialog, kesan bunyi atau ambien (≤120s), dibilkan mengikut saat `original_duration` (tidak dipengaruhi `speech_rate`).

### Serasi OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.mp3 \
  -d '{
    "model": "seed-audio-1.0",
    "input": "Penutur A (wanita lembut) 声音@音频1\nDalam hujan malam, Penutur A berbisik: Akhirnya tiba.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 44100,
    "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0
  }'
```
* Nota serasi: `voice` pilihan; sokong `image_url` (≤1) atau `audio_urls` (≤3), imej eksklusif dengan suara/audio (`400`).

### Asli Volcengine (`POST /api/v3/tts/create`)
```bash
curl -X POST https://{{domain}}/api/v3/tts/create \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "seed-audio-1.0",
    "text_prompt": "Penutur A (wanita lembut) 声音@音频1\nDalam hujan malam, Penutur A berbisik: Akhirnya tiba.",
    "references": [{ "speaker": "zh_female_vv_uranus_bigtts" }],
    "audio_config": { "format": "mp3", "sample_rate": 44100, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
  }'
```

| Parameter | Wajib | Penerangan |
| :--- | :--- | :--- |
| `model` | **Ya** | `seed-audio-1.0` (atau pengepala `X-Api-Resource-Id`) |
| `text_prompt` | **Ya** | Prom (≤3000 aksara); **rujuk setiap `speaker`/audio dalam `references` mengikut turutan sebagai `@音频1`–`@音频3`** |
| `references` | Tidak | `{"speaker":"..."}`, `{"image_url":"..."}` (`image_bytes`, ≤1), `{"audio_url":"..."}` (`audio_data`, ≤3); **imej eksklusif dengan `speaker`/audio** (`400`) |
| `audio_config` | Tidak | `format` (`mp3`/`wav`/`pcm`/`ogg_opus`), `sample_rate` (`48000` bagi `ogg_opus`, `40000` `wav`/`pcm`, `44100` `mp3`), `speech_rate`/`loudness_rate` (`-50`–`100`), `pitch_rate` (`-12`–`12`) |

* Teruskan JSON asal (`audio` Base64 dan/atau `url` sementara, `original_duration`, `duration`).

### Perhatian: Ikat `references` dengan `@音频N` (Berbilang Penutur)
Menghantar `speaker`/audio tanpa `@音频N` mencetuskan `55001309: audio generate internal error`; rujuk 1-ke-1 mengikut turutan:
```json
{
  "model": "seed-audio-1.0",
  "text_prompt": "Penutur A (lelaki suara dalam) 声音@音频1, Penutur B (lelaki suara serak) 声音@音频2\nTelefon bergetar dalam hujan renyai. Penutur A bertanya: \"Cadangan disahkan?\" Penutur B jawab: \"Sedia untuk esok.\" Langkah ringan.",
  "references": [{ "speaker": "zh_male_example_speaker_1" }, { "speaker": "zh_male_example_speaker_2" }],
  "audio_config": { "format": "mp3", "sample_rate": 48000, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
}
```

---

## 5. Rujukan Pantas Suara

Suara 3.0 dan 1.0/2.0 tidak serasi (ID klon disokong). Cari, salin dan pratonton semua suara dalam katalog di bawah.

| Model | Suara Popular |
| :--- | :--- |
| **TTS 3.0 (ZH)** | Tuanzi `multi_female_tuanzi_v3_uranus_bigtts` · Xiaotian `multi_male_taocheng_v3_uranus_bigtts` · Yunzhou `multi_male_m191_v3_uranus_bigtts` |
| **TTS 3.0 (Dialek/EN)** | Kantonis `multi_male_cantonesemalevoicedb_3_v3_uranus_bigtts` · Sichuan `multi_female_sichuandialectfemalevoicedb_3_v3_uranus_bigtts` · Jamie `multi_male_jamie_v3_uranus_bigtts` |
| **TTS 2.0 / Audio 1.0 / 1.5** | Vivi `zh_female_vv_uranus_bigtts` · Xiaohe `zh_female_xiaohe_uranus_bigtts` · Ahu `zh_male_wennuanahu_uranus_bigtts` · Xiaoming `zh_male_jieshuoxiaoming_uranus_bigtts` |
