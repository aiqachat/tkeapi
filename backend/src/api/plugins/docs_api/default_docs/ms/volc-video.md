# Penjanaan Video Seedance

Serasi OpenAI: `POST /v1/video/generations`. Laluan natif: `/api/v3/contents/generations/tasks`. [API Penjanaan Video](https://www.volcengine.com/docs/82379/1520757)

## Gambaran Keseluruhan Keupayaan

| Keupayaan | Sub-item | Seedance 2.5 | Seedance 2.0 | Seedance 2.0 fast | Seedance 2.0 mini |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Model ID** | — | `doubao-seedance-2-5-260628` | `doubao-seedance-2-0-260128` | `doubao-seedance-2-0-fast-260128` | `doubao-seedance-2-0-mini-260615` |
| **Teks-ke-Video** | — | ✓ | ✓ | ✓ | ✓ |
| **Bingkai Pertama-ke-Video** | — | ✓ | ✓ | ✓ | ✓ |
| **Bingkai Mula-Akhir-ke-Video** | — | ✓ | ✓ | ✓ | ✓ |
| **Rujukan Semua Mod** | Rujukan imej | ✓ | ✓ | ✓ | ✓ |
| **Rujukan Semua Mod** | Rujukan video | ✓ | ✓ | ✓ | ✓ |
| **Rujukan Semua Mod** | Rujukan audio | ✓ | ✗ (perlu digandingkan dengan imej/video) | ✗ (perlu digandingkan dengan imej/video) | ✗ (perlu digandingkan dengan imej/video) |
| **Rujukan Semua Mod** | Rujukan gabungan (imej+audio / imej+video / video+audio / imej+video+audio) | ✓ | ✓ | ✓ | ✓ |
| **Suntingan Video** | — | ✓ | ✓ | ✓ | ✓ |
| **Pelanjutan Video** | — | ✓ | ✓ | ✓ | ✓ |
| **Penjanaan Video Beraudio** | — | ✓ | ✓ | ✓ | ✓ |
| **Aset Rujukan Maksimum** | — | 50 (30 imej + 10 video + 10 trek audio) | 15 (9 imej + 3 video + 3 trek audio) | 15 (9 imej + 3 video + 3 trek audio) | 15 (9 imej + 3 video + 3 trek audio) |
| **Alat Carian Web** | — | ✓ | ✓ | ✓ | ✓ |
| **Mod Draf** | — | ✓ | ✗ | ✗ | ✗ |
| **Pulangkan Bingkai Terakhir** | — | ✓ | ✓ | ✓ | ✓ |
| **Spesifikasi Video Output** | Resolusi output | 480p (8-bit), 720p (8-bit), 1080p (10-bit) | 480p (8-bit), 720p (8-bit), 1080p (8-bit), 4k (10-bit) | 480p (8-bit), 720p (8-bit) | 480p (8-bit), 720p (8-bit) |
| **Spesifikasi Video Output** | Nisbah aspek output | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive |
| **Spesifikasi Video Output** | Tempoh output | 4~30s; -1 (model memilih tempoh optimum secara automatik dalam julat sah) | 4~15s; -1 (model memilih tempoh optimum secara automatik dalam julat sah) | 4~15s; -1 (model memilih tempoh optimum secara automatik dalam julat sah) | 4~15s; -1 (model memilih tempoh optimum secara automatik dalam julat sah) |
| **Spesifikasi Video Output** | Format video output | mp4, mov | mp4 | mp4 | mp4 |
| **Inferens Luar Talian** | — | ✗ | ✗ | ✗ | ✗ |

## Senario & Contoh Permintaan

Tempoh `4`–`30` atau `-1`, resolusi `480p`/`720p`/`1080p`, sehingga 50 rujukan (30 imej + 10 video + 10 trek audio).

| Senario | Badan | Kekangan 2.5 |
| :--- | :--- | :--- |
| Teks-ke-Video | `prompt` sahaja | Tiada |
| Bingkai Pertama / Bingkai Mula-Akhir | `images`: `first_frame` / `last_frame` | `ratio=adaptive` |
| Rujukan-ke-Video | `reference_*` + `omni_reference_task_type=auto` | Video rujukan disyorkan 4–30s |
| Sunting | `reference_video` + `omni_reference_task_type=edit` | `ratio=adaptive`, `duration=-1` |
| Lanjut | `reference_video` + `omni_reference_task_type=extend` | `ratio=adaptive`; tempoh 4–30 atau `-1` |
| Pratonton Draf (Draft) | `draft=true` | Hanya menyokong `480p` (sandaran automatik jika ditinggalkan), dibilkan pada kadar 480p standard, sah selama 7 hari |
| Draf ke Video Akhir | `draft_task_id` + `resolution` | Mewarisi gesaan dan aset draf secara automatik; nyatakan resolusi sasaran untuk video akhir |

```http
POST https://{{domain}}/v1/video/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### Teks-ke-Video
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Seekor anak kucing berbaju kot merah menangkap kepingan salji di dalam salji, syot makro sinematik",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```
`duration` boleh ditetapkan kepada `30` atau `-1` (pilihan automatik model).

### Imej-ke-Video (Bingkai Pertama / Bingkai Mula-Akhir)
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Adegan beralih daripada matahari terbit ke ribut petir sambil seorang gadis menyebut cheese ke arah kamera, syot kamera mengorbit",
  "images": [
    {"url": "https://example.com/first.png", "role": "first_frame"},
    {"url": "https://example.com/last.png", "role": "last_frame"}
  ],
  "ratio": "adaptive",
  "duration": 5,
  "generate_audio": true
}
```
Untuk bingkai pertama sahaja, abaikan item `last_frame`. Dua URL tulen juga diinferens sebagai bingkai pertama/terakhir.

### Rujukan-ke-Video
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Kekalkan watak selaras dengan imej rujukan, ikuti pergerakan daripada video rujukan, dan padankan rentak audio rujukan",
  "images": [{"url": "https://example.com/char.png", "role": "reference_image"}],
  "videos": [{"url": "https://example.com/motion.mp4", "role": "reference_video"}],
  "audios": [{"url": "https://example.com/bgm.mp3", "role": "reference_audio"}],
  "ratio": "16:9",
  "duration": 12,
  "generate_audio": true,
  "omni_reference_task_type": "auto"
}
```
Anda boleh menghantar imej sahaja, video sahaja, atau audio sahaja (2.5). `role` dan `type` adalah setara.

### Suntingan Video
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Tukar baju kot kepada warna merah sambil mengekalkan komposisi dan pergerakan kamera",
  "videos": [{"url": "https://example.com/edit.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": -1,
  "generate_audio": true,
  "omni_reference_task_type": "edit",
  "output_format": "mov"
}
```

### Pelanjutan Video
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Teruskan cerita sambil watak terus berjalan menyusuri jalanan",
  "videos": [{"url": "https://example.com/clip.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": 11,
  "generate_audio": true,
  "omni_reference_task_type": "extend",
  "output_format": "mov"
}
```

### Pratonton Draf & Penjanaan Video Akhir (Mod Draf)

Seedance 2.5 menyokong mod draf dua peringkat: mula-mula jana draf pratonton 480p berkos rendah, kemudian hasilkan video akhir HD apabila berpuas hati.

#### Peringkat 1: Jana Draf Pratonton 480p
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Seekor anak kucing berbaju kot merah menangkap kepingan salji di dalam salji, syot makro sinematik",
  "draft": true
}
```
> **Petua**: Dengan `"draft": true`, tiada resolusi diperlukan—sistem menghantar pada `480p` secara lalai dan mengebil pada kadar video 480p standard. Setelah dihantar, anda menerima ID tugasan draf yang sah selama **7 hari**.

#### Peringkat 2: Hasilkan Video Akhir HD daripada Draf
```json
{
  "model": "doubao-seedance-2-5",
  "draft_task_id": "cgt-xxxxxxxx",
  "resolution": "1080p"
}
```
> **Petua**: Hantar `draft_task_id` (ID tugasan draf daripada 7 hari lalu) dan `resolution` sasaran anda (seperti `720p` / `1080p`). Model mewarisi gesaan, aset rujukan, nisbah aspek dan benih draf secara automatik tanpa perlu menghantar semula parameter.

`omni_reference_task_type`: `auto` (diinferens daripada gesaan; gagal secara tak segerak jika kekangan dilanggar) / `edit` / `extend` (disahkan semasa penghantaran). Gesaan mesti sepadan dengan jenis (edit: ubah/ganti/tambah/buang; extend: lanjutkan/teruskan/sambung).

`output_format`: `mp4` (lalai, keserasian meluas) / `mov` (disyorkan untuk suntingan, pelanjutan dan penggredan warna pasca).

Parameter pilihan lazim: `web_search`, `watermark`, `return_last_frame`, `seed`. Jika tatasusunan `content` rasmi disediakan, keseluruhan muatan diteruskan secara langsung—jangan tindihkan `prompt`/`images` di atasnya.

### Respons (Serasi OpenAI)

`POST /v1/video/generations` segera memulangkan ID tugasan:

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "pending",
  "created": 1719441600
}
```

`GET /v1/video/generations/{id}` apabila selesai:

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "completed",
  "created": 1719441600,
  "data": [{ "url": "https://example.com/output/seedance.mp4" }],
  "usage": {
    "prompt_tokens": 128,
    "completion_tokens": 256,
    "total_tokens": 384
  }
}
```

Dapatkan video output daripada `data[0].url`. `usage` melaporkan penggunaan token OpenAI, atau 0 jika tidak dipulangkan oleh huluan. Apabila gagal, `status` ialah `failed` bersama `error`.

## Kamus Parameter Lengkap

| Parameter | Jenis | Wajib | Penerangan |
| :--- | :--- | :--- | :--- |
| `model` | string | Ya | Disyorkan: `doubao-seedance-2-5` |
| `prompt` | string | Ya | Niat adegan / suntingan / pelanjutan |
| `images` / `image_urls` | array | Tidak | URL atau `{url, role}`: `first_frame` / `last_frame` / `reference_image` |
| `videos` | array | Tidak | `{url, role: "reference_video"}` |
| `audios` | array | Tidak | `{url, role: "reference_audio"}`; 2.5 menyokong audio sahaja |
| `resolution` | string | Tidak | 2.5: `480p` / `720p` / `1080p` |
| `ratio` | string | Tidak | `21:9` `16:9` `4:3` `1:1` `3:4` `9:16` `adaptive` |
| `duration` | integer | Tidak | 2.5: `4`–`30` atau `-1` (pilihan automatik model) |
| `omni_reference_task_type` | string | Tidak | Jenis tugasan multimodal: `auto` / `edit` / `extend`. `edit`/`extend` disahkan semasa penghantaran; `auto` gagal secara tak segerak jika had dilanggar |
| `output_format` | string | Tidak | `mp4` (lalai) / `mov` (disyorkan untuk suntingan & pelanjutan) |
| `generate_audio` | boolean | Tidak | `true` jana runut audio (lalai) / `false` senyap |
| `watermark` | boolean | Tidak | `true` tambah tera air / `false` tiada tera air (lalai) |
| `return_last_frame` | boolean | Tidak | `true` pulangkan pautan bingkai akhir / `false` tidak pulangkan (lalai) |
| `web_search` | boolean | Tidak | `true` aktifkan / `false` matikan carian web (lalai) |
| `seed` | integer | Tidak | Integer benih rawak (`-1` atau tiada untuk rawak) |
| `camera_fixed` | boolean | Tidak | `true` kunci kamera / `false` pergerakan kamera bebas (lalai) |
| `content` | array | Tidak | Tatasusunan multimodal rasmi; diteruskan terus jika disediakan |
| `draft` | boolean | Tidak | `true` pratonton draf 480p / `false` video akhir biasa (lalai) |
| `draft_task_id` | string | Tidak | ID tugasan draf yang dirujuk semasa menukar draf kepada video akhir (sah selama 7 hari) |

`role` dan `type` adalah setara.

---

## 2.0 dan Lebih Awal

`doubao-seedance-2-0` (dan fast/mini): gantikan `model` dalam contoh di atas dengan ID yang sepadan. Tempoh ialah `4`–`15` atau `-1`; resolusi mencapai `4k` (kecuali fast/mini); mod bingkai pertama tidak mewajibkan `adaptive`; maksimum 15 rujukan (9 imej + 3 video + 3 trek audio), audio sahaja tidak disokong.

```json
{
  "model": "doubao-seedance-2-0",
  "prompt": "Seekor anak kucing berbaju kot merah menangkap kepingan salji di dalam salji, syot makro sinematik",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 5,
  "generate_audio": true
}
```
