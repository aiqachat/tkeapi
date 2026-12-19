# Video PixVerse V7

Model penjanaan video PixVerse V7 (`pixverse-v7-jm`) menyokong teks-ke-video, imej-ke-video bingkai pertama serta rujukan berbilang mod (imej / video / audio) melalui protokol tak segerak yang serasi dengan OpenAI.

- **Serasi OpenAI**: Hantar menerusi `POST /v1/video/generations`, semak status menerusi `GET /v1/video/generations/{task_id}` (atau `GET /v1/tasks/{task_id}`)

> [!NOTE]
> - **Spesifikasi Lalai & Julat Disokong**: Lalai kepada `resolution: "720p"` (`480p`, `720p`, `1080p`, `2k`; **`4k` tidak disokong**), `ratio: "16:9"` (`16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3`; **`adaptive` tidak disokong**), dan `duration: 5` (`4`–`60` saat integer).
> - **Sekatan Mod & Media**: **Bingkai akhir (`last_frame`) tidak disokong**. Mod bingkai pertama hanya membenarkan 1 imej dan tidak boleh dicampur dengan media rujukan. Dalam `images`, 1 URL biasa lalai kepada `first_frame`, manakala 2+ URL biasa atau bersama `videos`/`audios` lalai kepada `reference_image` (untuk 1 imej rujukan tanpa video/audio, nyatakan `{ "url": "...", "role": "reference_image" }` secara eksplisit). Jumlah aset rujukan ≤ 40 (imej ≤ 30; video ≤ 5 klip, 3–30s setiap satu, jumlah ≤ 30s; audio ≤ 5 trek, 3–30s setiap satu, jumlah < 30s; audio tidak boleh dihantar bersendirian). URL awam mesti boleh dimuat turun terus tanpa pengesahan.
> - **Pengebilan & Tempoh Simpanan**: Dibilkan mengikut `(tempoh output + jumlah tempoh video rujukan) × kadar resolusi` (bingkai pertama, imej rujukan dan audio rujukan percuma). Apabila `videos` dihantar, `usage` selesai menyertakan `input_video_duration`, `output_video_duration`, dan jumlah `duration`. URL video hasil sah sehingga 72 jam; muat turun dengan segera.

---

## 1. Hantar Tugasan Penjanaan Video (POST)

### A. Teks-ke-Video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Matahari terbenam di tepi laut, ombak menghempas batu pantai, kamera bergerak perlahan ke sisi, pencahayaan sinematik",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Imej-ke-Video Bingkai Pertama
> Hanya menyokong 1 imej bingkai pertama dan tidak boleh dicampur dengan imej rujukan, video atau audio (`last_frame` tidak disokong).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Watak berpaling dan berjalan ke arah kamera dalam cahaya siang semula jadi",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. Rujukan Berbilang Mod (Imej + Video + Audio)
> Audio tidak boleh dihantar bersendirian dan mesti digabungkan dengan `images` atau `videos`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Gunakan watak daripada imej rujukan, ikuti pergerakan kamera daripada video rujukan serta rentak audio di jalan malam hujan",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. Semak Keputusan Tugasan (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Rujukan Parameter

| Parameter | Jenis | Wajib | Lalai | Keterangan |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Ya** | - | ID model, cth. `pixverse-v7-jm` |
| `prompt` | `string` | **Ya** | - | Teks gesaan, sehingga 20,000 aksara |
| `images` / `image_urls` | `array` | Tidak | - | Bingkai pertama (1) atau imej rujukan (≤ 30, URL awam atau Base64); 1 URL lalai `first_frame`, 2+ atau dengan `videos`/`audios` lalai `reference_image`; nyatakan `role: "reference_image"` bagi 1 imej rujukan tunggal; `last_frame` tidak disokong |
| `videos` | `array` | Tidak | - | URL HTTP/HTTPS awam video rujukan (≤ 5 klip, 3–30s setiap satu, jumlah ≤ 30s) |
| `audios` | `array` | Tidak | - | URL HTTP/HTTPS awam audio rujukan (≤ 5 trek, 3–30s setiap satu, jumlah < 30s; mesti bersama `images` atau `videos`, percuma) |
| `resolution` | `string` | Tidak | `"720p"` | Resolusi: `480p`, `720p`, `1080p`, `2k` (`4k` tidak disokong) |
| `ratio` | `string` | Tidak | `"16:9"` | Nisbah aspek: `16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3` (`adaptive` tidak disokong) |
| `duration` | `integer` | Tidak | `5` | Tempoh output dalam saat integer (`4`–`60`) |
| `callback_url` | `string` | Tidak | - | URL panggil balik selesai tak segerak (HTTPS boleh dicapai awam) |

---

## 4. Contoh Respons

**Hantar**: `{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**Selesai** (cth. output 8s + video rujukan 6s):
```json
{
  "id": "vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b",
  "object": "video.generation",
  "status": "completed",
  "created": 1783819200,
  "data": [{ "url": "https://example.com/output/pixverse_v7.mp4" }],
  "usage": {
    "SR": 720,
    "ratio": "9:16",
    "input_video_duration": 6,
    "output_video_duration": 8,
    "duration": 14
  }
}
```

Peninjauan tak segerak mungkin memulangkan `"status": "failed"` walaupun dengan HTTP 200; lihat [Kod Ralat Get Laluan & Penyelesaian Masalah]({{error_codes_href}}).