# Video HappyWan

Model video serba boleh Alibaba Bailian `happywan` (standard) dan `happywan-prime` (pantas) menyokong `480P`–`1080P`, sehingga `45s` dengan audio, teks-ke-video, bingkai mula/akhir, rujukan multimodal, suntingan dan lanjutan. Rujukan rasmi: [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference).

- **Serasi OpenAI (disyorkan)**: Hantar `POST /v1/video/generations`; semak `GET /v1/video/generations/{task_id}` (atau `/v1/tasks/{task_id}`)
- **Laluan Asal Bailian**: Hantar `POST /api/v1/services/aigc/video-generation/video-synthesis` (pengepala `X-DashScope-Async: enable`); semak `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **Lalai & Had**: `1080P`, `duration: -1` (adaptif atau `2`–`45`), `ratio: "adaptive"`, `audio: true` (harga sama dengan/tanpa audio), `output_format: "mp4"`; had: imej ≤ 50, video ≤ 10, audio ≤ 10.
> - **Eksklusif & Imej Tunggal**: `first_frame` / `last_frame` tidak boleh bercampur dengan `reference_*`. Dengan video/audio atau `reference_task_type` (`reference` / `edit` / `extend`), imej tunggal dipetakan ke `reference_image`.

---

## 1. Integrasi Serasi OpenAI (POST)

### A. Teks-ke-Video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Seekor anak kucing berlari di atas bumbung diterangi cahaya bulan dengan neon jauh berkelip, syot sinematik",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. Bingkai Mula/Akhir (dengan Bingkai Terakhir)
> 1 URL = `first_frame`, 2+ URL = `reference_image`; nyatakan `role` untuk bingkai mula/akhir.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Kamera bergerak dari ladang bunga pagi ke matahari terbenam keemasan di atas awan",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. Rujukan Multimodal (Imej + Video + Audio)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Gunakan gerakan video 1 dengan watak imej 1 dan latar imej 2, disegerak dengan audio 1",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. Suntingan & Lanjutan Video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Tukarkan video 1 kepada animasi tanah liat stop-motion sambil mengekalkan gerakan dan audio asal",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **Lanjutan**: tetapkan `reference_task_type` ke `"extend"`, kekalkan `ratio: "adaptive"` dan hantar `videos` sahaja.

---

## 2. Semak Keputusan (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Rujukan Parameter

| Parameter | Jenis | Diperlukan | Lalai | Penerangan |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Ya** | - | `happywan` (standard) atau `happywan-prime` (pantas) |
| `prompt` | `string` | Tidak | - | Prom teks (diperlukan jika tiada `media`) |
| `images` / `image_urls` | `array` | Tidak | - | URL atau `{url, role}` (≤ 50; 1 URL = `first_frame`, 2+ = `reference_image`) |
| `videos` / `audios` | `array` | Tidak | - | URL video / audio rujukan (≤ 10 setiap satu; `reference_video` / `reference_audio`) |
| `reference_task_type` | `string` | Tidak | `"auto"` | `auto`, `reference`, `edit` (`duration=-1`, `ratio="adaptive"`), `extend` (`ratio="adaptive"`, `videos` sahaja) |
| `resolution` / `size` | `string` | Tidak | `"1080P"` | `480P`, `720P`, `1080P` |
| `ratio` | `string` | Tidak | `"adaptive"` | `adaptive`, `16:9`, `9:16`, `4:3`, `3:4`, `1:1`, `21:9` |
| `duration` | `integer` | Tidak | `-1` | `-1` (adaptif) atau integer `2`–`45`s |
| `audio` / `generate_audio` | `boolean` | Tidak | `true` | `true` jana audio / `false` senyap (harga sama) |
| `output_format` | `string` | Tidak | `"mp4"` | `mp4` atau `mov` |
| `return_last_frame` | `boolean` | Tidak | `false` | `true` pulangkan URL terus JPEG bingkai akhir / `false` tidak pulangkan |
| `watermark` / `seed` | `bool/int` | Tidak | `false/-` | `watermark`: `true` tambah tera air / `false` tiada; `seed`: integer benih rawak |

---

## 4. Laluan Asal Bailian (Migrasi SDK)

Pengguna DashScope SDK **hanya perlu menukar Base URL kepada `https://{{domain}}`** dengan token anda (semakan melalui `GET /api/v1/tasks/{task_id}`):

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "Babak tarian jalanan dengan watak imej 1 dan gerakan video 1",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. Contoh Respons

**Serahan**: `{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**Selesai**:
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

Peninjauan tak segerak mungkin memulangkan `"status": "failed"` walaupun dengan HTTP 200; lihat [Kod Ralat Get Laluan & Penyelesaian Masalah]({{error_codes_href}}).
