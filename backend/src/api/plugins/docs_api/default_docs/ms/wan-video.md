# Penjanaan Video WAN

Serasi OpenAI: `POST /v1/video/generations`. Laluan natif: `/api/v1/services/aigc/video-generation/video-synthesis`. [API Penjanaan Video](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_3_1_0.204b56c3vDOeBa&scm=20140722.H_3049634._.OR_help-T_cn~zh-V_1)

- Hantar: `POST /v1/video/generations`
- Tinjau: `GET /v1/video/generations/{task_id}` atau `GET /v1/tasks/{task_id}`

> **Mod Saling Eksklusif**: Bingkai mula/akhir (`first_frame` / `last_frame`) dan aset rujukan (`reference_*`, `file`, `link`) tidak boleh digabungkan.

---

## 1. Penyepaduan Serasi OpenAI (POST)

* **Laluan**: `https://{{domain}}/v1/video/generations`
* **Pengesahan**: `Authorization: Bearer sk-your_token`

### A. Teks-ke-Video

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Seekor anjing golden retriever berlari di celah daun musim luruh keemasan, gerak perlahan sinematik, cahaya matahari menembusi hutan",
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Imej-ke-Video (Bingkai Pertama / Bingkai Mula & Akhir)

1 imej → bingkai pertama; 2 imej → bingkai mula & akhir. Anda juga boleh menentukan `{ "url", "role" }` secara eksplisit (`role` boleh ditulis sebagai `type`).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Kamera bergerak masuk perlahan sambil subjek berpaling secara semula jadi, pencahayaan dan bayang yang tekal",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "720P",
    "duration": 5
  }'
```

### C. Penjanaan Video Rujukan Berbilang Imej

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Gunakan penampilan watak daripada imej 1 dan pemandangan jalanan daripada imej 2, syot penjejakan lancar, watak berjalan secara semula jadi",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/street.png", "role": "reference_image" }
    ],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Rujukan Multimodal Imej + Video + Audio

Memerlukan sekurang-kurangnya satu imej rujukan atau satu video rujukan; **audio sahaja tidak disokong**.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Pergerakan watak mengikut video rujukan dengan penyegerakan bibir sepadan dengan audio rujukan",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/voice_ref.mp3"],
    "resolution": "1080P",
    "duration": 5
  }'
```

### E. Rujukan Fail / Pautan Laman Web

`files` dan `links` ialah medan sambungan rata OpenAI; dipetakan secara lalai kepada peranan `file` dan `link`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Jana video penerangan berdasarkan dokumen rujukan dan kandungan halaman produk",
    "files": ["https://example.com/brief.pdf"],
    "links": ["https://example.com/product-page"],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

---

## 2. Keputusan Peninjauan (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Kamus Parameter Serasi OpenAI

| Parameter | Jenis | Wajib | Penerangan |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Ya | cth., `wan3.0-video` |
| `prompt` | `string` | Ya | Penerangan teks |
| `images` / `image_urls` | `array` | Tidak | Lihat "Format Media" dan jadual `role` di bawah |
| `videos` | `array` | Tidak | Video rujukan; `role` lalai `reference_video` |
| `audios` | `array` | Tidak | Audio rujukan; `role` lalai `reference_audio`; tidak boleh digunakan sebagai satu-satunya rujukan |
| `files` | `array` | Tidak | URL fail rujukan; `role` lalai `file` |
| `links` | `array` | Tidak | URL laman web rujukan; `role` lalai `link` |
| `resolution` / `size` | `string` | Tidak | Tahap resolusi: `480P` / `720P` / `1080P` (`size` ditukar automatik ke huruf besar) |
| `ratio` | `string` | Tidak | Nisbah aspek: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` |
| `duration` | `integer` | Tidak | Tempoh (saat integer, cth. `5`, `10`, lalai `5`) |

**Format Media** (terpakai untuk `images` / `videos` / `audios` / `files` / `links`):

- Rentetan URL tulen: `"https://..."`
- Objek dengan `role`: `{ "url": "https://...", "role": "reference_image" }` (`role` boleh ditulis sebagai `type`)

**`role` Lalai `images` Mengikut Bilangan** (apabila tidak dinyatakan secara eksplisit):

| Bilangan | `role` Lalai |
| :--- | :--- |
| 1 | `first_frame` |
| 2 | `first_frame` + `last_frame` |
| 3+ | Semua `reference_image` |

**Semua Nilai `role`**:

| role | Medan Sumber | Penerangan |
| :--- | :--- | :--- |
| `first_frame` | `images` / `image_urls` | Bingkai pertama |
| `last_frame` | `images` / `image_urls` | Bingkai terakhir |
| `reference_image` | `images` / `image_urls` | Imej rujukan |
| `reference_video` | `videos` | Video rujukan (lalai Wan) |
| `reference_audio` | `audios` | Audio rujukan |
| `file` | `files` | Fail rujukan |
| `link` | `links` | Laman web rujukan |

---

## 4. Laluan Natif Alibaba Bailian (Ringkas)

| Keupayaan | Laluan |
| :--- | :--- |
| Serahan Video | `POST /api/v1/services/aigc/video-generation/video-synthesis` |
| Pertanyaan Tugas | `GET /api/v1/tasks/{task_id}` |

Muatan yang sudah mengandungi struktur `input` / `parameters` rasmi diteruskan secara langsung tanpa perubahan; tugasan tak segerak memerlukan `X-DashScope-Async: enable`.

---

## 5. Contoh Respons

**Hantar**:

```json
{
  "id": "video_task_001",
  "task_id": "video_task_001",
  "status": "pending"
}
```

**Selesai**:

```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/wan_video.mp4" }]
}
```

Peninjauan tak segerak mungkin memulangkan `"status": "failed"` walaupun dengan HTTP 200; lihat [Kod Ralat Get Laluan & Penyelesaian Masalah]({{error_codes_href}}).
