# Penjanaan Video MiniMax

Serasi OpenAI: `POST /v1/video/generations`. Laluan natif: `/v2/video_generation`. [API Penjanaan Video](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

MiniMax H3 menyokong penjanaan teks-ke-video, imej-ke-video bingkai mula dan akhir, serta rujukan multimodal imej/video/audio-ke-video. Kini dua mod panggilan disokong:

- Serasi OpenAI: hantar melalui `POST /v1/video/generations`, tinjau melalui `GET /v1/video/generations/{task_id}`
- Natif rasmi MiniMax: hantar melalui `POST /v2/video_generation`, tinjau melalui `GET /v2/query/video_generation/{task_id}`

> **Mod Saling Eksklusif**: Penjanaan bingkai mula/akhir (`first_frame`/`last_frame`) dan penjanaan rujukan (`reference_image`/`reference_video`/`reference_audio`) tidak boleh digabungkan.

---

## 1. Penyepaduan Serasi OpenAI (POST)

* **HTTP Method**: `POST`
* **Laluan Permintaan**: `https://{{domain}}/v1/video/generations`
* **Pengepala Pengesahan**: `Authorization: Bearer sk-your_token`

### A. Teks-ke-Video

Untuk teks-ke-video, `ratio` adalah wajib dan tidak boleh ditetapkan kepada `adaptive`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Treler opera angkasa epik: seorang kapten wanita berdiri sendirian di hadapan tingkap pemerhatian ketika armada melompat pergi, anjungan bergegar, meninggalkannya di belakang",
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Imej-ke-Video (Bingkai Pertama / Bingkai Mula & Akhir)

1 imej lalai kepada bingkai pertama; 2 imej lalai kepada bingkai pertama + bingkai akhir. Anda juga boleh menentukan `role` secara eksplisit.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Kamera bergerak masuk ke arah figura di latar belakang sambil wap dari mangkuk ramen naik lebih tebal, pergerakan lancar dan semula jadi",
    "images": [
      "https://example.com/first_frame.png",
      "https://example.com/last_frame.png"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

Contoh peranan eksplisit:

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Subjek perlahan-lahan berpaling dan tersenyum sambil kamera bergerak masuk dengan lembut",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "resolution": "768P",
    "duration": 6
  }'
```

### C. Penjanaan Video Rujukan Berbilang Imej

Gunakan `role: "reference_image"` (atau medan `type` yang setara). Bingkai mula/akhir tidak boleh dihantar bersama mod rujukan.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Menggunakan penampilan watak daripada imej 1 dan suasana kafe daripada imej 2, pergerakan kamera jib yang lancar sambil watak membawa kopi dan duduk",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/cafe.png", "role": "reference_image" }
    ],
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Penjanaan Rujukan Multimodal Imej + Video + Audio

Memerlukan sekurang-kurangnya satu imej rujukan atau satu video rujukan; audio sahaja tidak disokong.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Watak berkata: Ikutlah arus angin, nikmati saat ini. Warna suara mengikut audio rujukan, pergerakan mengikut video rujukan",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": [
      "https://example.com/motion_ref.mp4"
    ],
    "audios": [
      "https://example.com/voice_ref.mp3"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

---

## 2. Keputusan Peninjauan Serasi OpenAI (GET)

* **Laluan Permintaan**: `/v1/video/generations/{task_id}` atau `/v1/tasks/{task_id}`

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Contoh Laluan Natif Rasmi MiniMax

Laluan natif sesuai untuk klien yang telah disepadukan dengan SDK rasmi / muatan permintaan MiniMax—cuma gantikan Base URL dan pengesahan tanpa perlu menulis semula ke dalam format serasi OpenAI.

### A. Penghantaran Tugasan Natif

* **Laluan Permintaan**: `/v2/video_generation`

```bash
curl -X POST https://{{domain}}/v2/video_generation \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "content": [
      { "type": "text", "text": "Malam neon bandar yang hujan, kamera bergerak masuk perlahan sambil seseorang berpaling melihat ke arah lensa" },
      { "type": "image_url", "image_url": { "url": "https://example.com/first_frame.png" }, "role": "first_frame" }
    ],
    "resolution": "2K",
    "duration": 5,
    "aigc_watermark": true
  }'
```

### B. Pertanyaan Tugasan Natif

* **Laluan Permintaan**: `/v2/query/video_generation/{task_id}`

```bash
curl -X GET https://{{domain}}/v2/query/video_generation/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 4. Kamus Parameter Lengkap

| Nama Parameter | Jenis | Wajib | Lalai | Penerangan & Kekangan |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Ya** | - | Model video; kini `MiniMax-H3` pada saluran V2 (rujuk nama model tersenarai sebenar pada platform). |
| `prompt` | `string` | Wajib untuk serasi OpenAI | - | Gesaan teks. Digunakan apabila memanggil melalui laluan serasi OpenAI. |
| `images` / `image_urls` | `array` | Tidak | - | URL imej atau `{url, role}`. Lalai: 1 → `first_frame`, 2 → bingkai mula/akhir, 3+ → `reference_image`. Peranan: `first_frame`/`last_frame`/`reference_image` (`type` adalah setara). Sehingga 9 imej rujukan. |
| `videos` | `array` | Tidak | - | URL atau objek video rujukan; lalai kepada `role=reference_video`, sehingga 3 klip, ~2–15s setiap klip, jumlah tempoh ≤15s. |
| `audios` | `array` | Tidak | - | Audio rujukan; lalai kepada `role=reference_audio`, sehingga 3 klip; tidak boleh digunakan sebagai satu-satunya rujukan. |
| `content` | `array` | Disyorkan untuk Natif | - | Tatasusunan multimodal; diutamakan berbanding medan rata jika kedua-duanya hadir. Sesuai untuk laluan natif rasmi MiniMax. |
| `resolution` | `string` | **Ya*** | - | `768P` atau `2K`. |
| `duration` | `integer` | **Ya*** | - | Tempoh video dalam saat; pilihan `4`–`15`. |
| `ratio` | `string` | Bersyarat | - | Wajib dan bukan `adaptive` untuk teks-ke-video: `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`. Ditentukan oleh imej input untuk imej-ke-video (`adaptive`). Pilihan untuk rujukan-ke-video, lalai kepada `adaptive`. |
| `watermark` / `aigc_watermark` | `boolean` | Tidak | `false` | `true` tambah tera air / `false` tiada tera air (kedua-dua medan setara). |
| `callback_url` | `string` | Tidak | - | URL panggil balik status tugasan. |

\* Sila hantar `resolution` / `duration` secara eksplisit.

---

## 5. Contoh Respons

* **Respons Serahan Tugas**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Respons Pertanyaan Keputusan (Selesai)**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/minimax_h3.mp4"
    }
  ]
}
```
