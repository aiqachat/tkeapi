# Penjanaan Video Kling

Serasi OpenAI: `POST /v1/video/generations`. Laluan asal 4 mod (3.0 / 4.0 / 4.5 / Omni): `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}` (lihat [Panduan Protokol Asal Kling AI]({{doc:kling-ai}})).

* **Serahan**: `POST /v1/video/generations` atau laluan asal `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}`
* **Pertanyaan**: Laluan serasi `GET /v1/video/generations/{task_id}` atau `/v1/tasks/{task_id}`; laluan asal `GET /tasks?task_ids=${task_id}`

---

## 1. Contoh Kod Penyerahan Tugas Penjanaan Video (POST)

* **HTTP Method**: `POST`
* **Laluan Permintaan**: `https://{{domain}}/v1/video/generations`
* **Pengepala Pengesahan**: `Authorization: Bearer sk-your_token`

### A. Teks ke Video Klasik
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Malam hujan di bawah lampu neon bandar yang sibuk, seorang pejalan kaki memegang payung berjalan perlahan di atas jalan bertakung air, gaya filem realistik, cahaya dan bayang berbintik",
    "negative_prompt": "bingkai kabur, kualiti rendah, anggota badan herot, tera air",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Imej ke Video Klasik (Kawalan Bingkai Mula & Akhir)
Hantar 2 URL imej: yang pertama sebagai bingkai mula dan yang kedua sebagai bingkai akhir untuk menjana peralihan lancar antara kedua-duanya.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Pemandangan beralih dengan lancar daripada senyuman individu dalam imej pertama kepada riak terkejut dalam imej kedua, pergerakan realistik dan semula jadi",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### C. Rujukan Gabungan Berbilang Imej (Eksklusif Kling-v3-omni)
`kling-v3-omni` menyokong rujukan berbilang imej. Gunakan bentuk objek untuk menetapkan `role` bagi setiap imej (seperti `first_frame`, `reference_image`).
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Merujuk watak utama wanita daripada imej pertama dan suasana kafe vintaj daripada imej kedua, hasilkan rakaman pergerakan kamera kren yang stabil",
    "images": [
      {
        "url": "https://example.com/character.png",
        "role": "first_frame"
      },
      {
        "url": "https://example.com/coffee_shop.png",
        "role": "reference_image"
      }
    ],
    "duration": 5
  }'
```

### D. Penjanaan Campuran Multimodal Rujukan Imej + Rujukan Video (Eksklusif Kling-v3-omni)
Anda boleh menghantar imej dan video serentak sebagai rujukan. Gunakan `role` (atau `type` yang setara) untuk menentukan kegunaan setiap imej dengan lebih tepat.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Gunakan individu dalam imej pertama sebagai watak utama, tiru gerakan jurus Tai Chi daripada video kedua dengan tepat, pergerakan lancar, gaya realistik definisi tinggi",
    "images": [
      {
        "url": "https://example.com/my_character.png",
        "role": "reference_image"
      }
    ],
    "videos": [
      "https://example.com/taichi_motion.mp4"
    ],
    "duration": 5
  }'
```

### E. Kling 4.5 (`kling-4.5`)
Menyokong teks ke video, bingkai mula/mula-akhir, draf `480p` dan peningkatan `1080p` (`4`–`45`s; imej/video/audio rujukan tidak disokong):

* **Teks / Bingkai Mula-Akhir (`1080p`; abaikan `images` untuk teks; 1 imej = mula, 2 = mula & akhir)**:
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "images": ["https://example.com/first.png", "https://example.com/last.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

* **Draf `480p` & Naik Taraf `1080p`** (`resolution: "480p"` menghidupkan `draft: true` secara automatik, `draft: true` eksplisit masih serasi; hantar `draft_id` atau `draft_task_id` dengan `id` tugas atau `/tasks` `outputs[0].id` semasa naik taraf):
```bash
# 1) Jana draf 480p (hanya resolution: "480p" diperlukan)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in",
    "resolution": "480p",
    "ratio": "16:9",
    "duration": 5
  }'

# 2) Naik taraf draft_id draf ke 1080p (turut menerima draft_task_id)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "draft_id": "video_task_xyz789",
    "resolution": "1080p"
  }'
```

---

## 2. Pengundian Keputusan Tugas (GET)

* **Laluan Permintaan**: `/v1/video/generations/{task_id}` atau `/v1/tasks/{task_id}`
* **Contoh Panggilan**:
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Kamus Parameter Lengkap

| Nama Parameter Serasi OpenAI | Jenis | Wajib | Lalai | Penerangan & Kekangan |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Ya** | - | Nama model penjanaan video, cth. `kling-v3-omni`, `kling-4.5`. |
| `prompt` | `string` | **Ya** | - | Penerangan aksi pemandangan, had maksimum 2,000 aksara. |
| `negative_prompt` | `string` | Tidak | - | Gesaan negatif untuk mengelakkan elemen visual yang tidak diingini atau kecacatan kualiti. |
| `images` / `image_urls` | `array` | Tidak | - | Tatasusunan URL atau objek `{url, role/type}` (1 = mula, 2 = mula & akhir). v3 menyokong `first_frame` / `middle_frame` / `last_frame` / `refer_image`; `kling-4.5` hanya bingkai mula/akhir (tiada imej rujukan). |
| `videos` | `array` | Tidak | - | **(Eksklusif v3-omni)** Tatasusunan pautan/objek rujukan video. |
| `resolution` | `string` | Tidak | `"720p"` | Resolusi: v3 `"720p"`, `"1080p"`, `"4k"`; `kling-4.5` akhir `"1080p"`, `"480p"` aktifkan mod draf secara automatik. |
| `ratio` | `string` | Tidak | `"16:9"` | Nisbah video: `"16:9"`, `"9:16"`, `"1:1"` (`kling-4.5` turut menyokong `"21:9"`, `"4:3"`, `"3:4"`). |
| `duration` | `integer` | Tidak | `5` | Tempoh (saat integer: v3 `3`–`15`, `kling-4.5` `4`–`45`). |
| `draft` | `boolean` | Tidak | `false` | **(kling-4.5 pilihan)** Automatik aktif apabila `"480p"`, `true` eksplisit kekal serasi; abaikan semasa naik taraf. |
| `draft_id` / `draft_task_id` | `string` | Tidak | - | **(kling-4.5)** ID draf semasa naik taraf ke `1080p` (`draft_id` rasmi, `draft_task_id` serasi; terima `id` atau `/tasks` `outputs[0].id`; abaikan `duration`, `ratio`, `draft`, `generate_audio`). |
| `generate_audio` | `boolean` | Tidak | `false` | `true` jana kesan bunyi sepadan / `false` senyap. |
| `camera_control` | `object` | Tidak | - | Kawalan kamera. Boleh mengandungi `pan`, `tilt`, `zoom`, `roll`, dll. |

---

## 4. Contoh Hasil Respons (200 OK)

* **Respons Serahan Tugas**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Respons Pertanyaan Keputusan (Selesai)**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```
