# Penjanaan Video Vidu

Model unggul Vidu `viduq4-preview` mengkhusus dalam **penjanaan imej-ke-video (dipacu bingkai pertama) dan penjanaan video berbilang rujukan/audio (`reference2video`)** berdefinisi tinggi.

Kedua-dua laluan protokol disokong sepenuhnya:
* **Protokol Serasi OpenAI**: Hantar `POST /v1/video/generations`, Semak `GET /v1/video/generations/{task_id}`;
* **Protokol Natif Vidu**: Hantar `POST /ent/v2/img2video`, `POST /ent/v2/reference2video`, Semak `GET /ent/v2/tasks/{id}/creations`.

> [!NOTE]
> **Sempadan Keupayaan Model**:
> `viduq4-preview` dikhususkan untuk penjanaan imej-ke-video dan rujukan subjek berkualiti tinggi, serta **tidak menyokong teks-ke-video tulen (text2video) atau penjanaan bingkai mula-akhir (start-end2video)**.
> * Sekurang-kurangnya 1 imej rujukan mesti disediakan dalam `images` semasa menghantar permintaan;
> * Untuk teks-ke-video atau peralihan bingkai mula-akhir, sila pilih model Vidu yang menyokongnya (seperti `viduq2`) dan panggil titik akhir yang sepadan (`POST /ent/v2/text2video` atau `POST /ent/v2/start-end2video`).

---

## 1. Contoh Kod Penyerahan Tugas Penjanaan Video (POST)

* **HTTP Method**: `POST`
* **Pengepala Pengesahan**: `Authorization: Bearer sk-your_token_here`
* **Content-Type**: `application/json`

### A. Imej-ke-Video Klasik (Dipacu Bingkai Pertama)
Sediakan 1 imej sebagai bingkai permulaan, dipacu oleh gesaan teks untuk pergerakan semula jadi dan pergerakan kamera.

**Permintaan Antara Muka Serasi OpenAI:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Gadis dalam gambar menoleh dan tersenyum lembut sambil angin meniup rambutnya, bayang pokok bergoyang, pencahayaan sinematik yang realistik",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5,
    "generate_audio": true
  }'
```

**Permintaan Titik Akhir Natif Rasmi Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Gadis dalam gambar menoleh dan tersenyum lembut sambil angin meniup rambutnya, bayang pokok bergoyang, pencahayaan sinematik yang realistik",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "duration": 5,
    "audio": true
  }'
```

### B. Video Rujukan Berbilang Subjek & Input Audio (reference2video)
Menyokong berbilang imej rujukan watak/subjek serta input runut audio `audios` (serasi OpenAI) atau `sounds` (natif Vidu) untuk membimbing tindakan dan suasana.

**Permintaan Antara Muka Serasi OpenAI:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Merujuk penampilan watak utama dalam imej pertama, mempersembahkan tarian pedang di hutan buluh klasik mengikut rentak muzik latar",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "audios": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p"
  }'
```

**Permintaan Titik Akhir Natif Rasmi Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/reference2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Merujuk penampilan watak utama dalam imej pertama, mempersembahkan tarian pedang di hutan buluh klasik mengikut rentak muzik latar",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "sounds": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p",
    "off_peak": true
  }'
```

---

## 2. Pengundian Keputusan Tugas (GET)

* **Titik Akhir Pertanyaan Natif Rasmi**: `/ent/v2/tasks/{id}/creations`
* **Titik Akhir Pertanyaan Serasi OpenAI**: `/v1/video/generations/{task_id}` atau `/v1/tasks/{task_id}`

### Contoh Permintaan
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Kamus Parameter Lengkap

| Parameter Serasi OpenAI | Parameter Rasmi Vidu | Jenis | Wajib | Lalai | Penerangan & Kekangan |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `string` | **Ya** | - | Nama model penjanaan video: cth., `viduq4-preview`. |
| `images` / `image_urls` | `images` | `array` | **Ya** | - | URL imej rujukan. 1 untuk bingkai pertama (`img2video`); 1 hingga beberapa untuk rujukan subjek (`reference2video`). (Nota: `viduq4-preview` tidak menyokong bingkai mula-akhir). |
| `prompt` | `prompt` | `string` | Tidak | - | Penerangan pergerakan visual dan tindakan kamera. |
| `audios` | `sounds` | `array` | Tidak | - | URL rujukan audio (`reference2video` sahaja). |
| `resolution` | `resolution` | `string` | Tidak | `"540p"` | Resolusi video: `"540p"`, `"720p"`, `"1080p"`. |
| `ratio` | `aspect_ratio` | `string` | Tidak | `"16:9"` | Nisbah aspek: `"16:9"`, `"9:16"`, `"1:1"`. |
| `duration` | `duration` | `integer` | Tidak | `5` | Tempoh video dalam saat (3, 5, 8, dll.). |
| `generate_audio` | `audio` | `boolean` | Tidak | `false` | `true` jana kesan bunyi dan muzik / `false` senyap. |
| - | `off_peak` | `boolean` | Tidak | `false` | `true` aktifkan penjanaan luar puncak (kos lebih rendah) / `false` keutamaan biasa. |
| `seed` | `seed` | `integer` | Tidak | - | Integer benih rawak (`0` atau tiada untuk rawak, nilai sama boleh diulang). |

---

## 4. Contoh Hasil Respons (200 OK)

* **Respons Penghantaran Rasmi (POST)**:
```json
{
  "task_id": "1250000000-vidu999",
  "type": "img2video",
  "state": "created",
  "model": "viduq4-preview",
  "prompt": "Gadis dalam gambar menoleh dan tersenyum...",
  "duration": 5,
  "created_at": "2026-10-12T11:24:00.000Z"
}
```

* **Respons Pertanyaan Rasmi (Selesai) (GET)**:
```json
{
  "id": "1250000000-vidu999",
  "type": "img2video",
  "state": "success",
  "err_code": "",
  "err_msg": "",
  "creations": [
    {
      "id": "1250000000-vidu999_0",
      "url": "https://example.com/output/vidu_video.mp4",
      "cover_url": "https://example.com/output/vidu_cover.jpg"
    }
  ]
}
```
