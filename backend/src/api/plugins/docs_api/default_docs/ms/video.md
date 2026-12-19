# API Penjanaan Video

Titik akhir video tak segerak serasi OpenAI `/v1/video/generations`. Kebanyakan model video adalah tak segerak: **hantar tugasan** dahulu, kemudian **tinjau hasilnya**.

### 1. Hantar Tugasan Video
* **Laluan**: `/v1/video/generations`
* **Kaedah Permintaan**: `POST`

#### Penerangan Parameter Teras
| Nama Parameter | Jenis | Wajib | Penerangan |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Ya | Nama model penjanaan video, cth. `doubao-seedance-2-5`, `kling-v3-omni`, `happywan-prime`, `pixverse-v7-jm`, `wan3.0-video` (Alibaba Bailian) |
| `prompt` | `string` | Ya | Teks gesaan yang menerangkan pergerakan dan visual video |
| `negative_prompt` | `string` | Tidak | Gesaan negatif untuk mengecualikan elemen visual yang tidak diingini |
| `images` / `image_urls` | `array` | Tidak | Tatasusunan objek/URL imej rujukan (`image_urls` bertindak sama sepenuhnya dengan `images`). Menyokong URL HTTP atau Base64. 1 imej lazimnya ialah bingkai pertama; 2 imej menentukan bingkai mula & akhir; 3 atau lebih digunakan untuk rujukan berbilang imej (Kling/Volcengine, dll.) |
| `videos` | `array` | Tidak | Tatasusunan URL video rujukan untuk penjanaan video-ke-video atau kawalan pergerakan (cth., rujukan video Kling Omni / rujukan video Bytefor) |
| `audios` | `array` | Tidak | Tatasusunan URL audio rujukan untuk runut bunyi atau rujukan audio (cth., Volcengine Ark / Bytefor, dll.) |
| `files` | `array` | Tidak | URL fail rujukan (Wan, dll.; role lalai `file`) |
| `links` | `array` | Tidak | URL laman web rujukan (Wan, dll.; role lalai `link`) |
| `resolution` | `string` | Tidak | Tahap resolusi: `480p` / `720p` / `1080p` / `2k` / `4k` (penyesuaian automatik spesifikasi pembekal) |
| `ratio` | `string` | Tidak | Nisbah aspek: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` / `21:9` / `adaptive` (adaptif; Seedance 2.5 bingkai pertama/suntingan/pelanjutan wajib `adaptive`) |
| `duration` | `integer` | Tidak | Tempoh (saat integer, cth. `5`, `10`; Seedance 2.5 sokong `4`–`30` atau `-1` pintar, 2.0 ialah `4`–`15` atau `-1`) |
| `generate_audio` | `boolean` | Tidak | `true` jana kesan bunyi/suara / `false` senyap (lalai model jika tidak dihantar) |
| `watermark` | `boolean` | Tidak | `true` tambah tera air / `false` tiada tera air (lalai `false`; berkesan untuk Volcengine/Bailian/Kling/MiniMax) |
| `web_search` | `boolean` | Tidak | `true` aktifkan / `false` matikan carian web (lalai `false`; berkesan untuk Volcengine, dll.) |
| `seed` | `integer` | Tidak | Integer benih rawak (cth. `12345`, nilai sama menghasilkan visual serupa; `-1` atau tiada untuk rawak) |

> Untuk video Alibaba Wan (`wan3.0-video`) serta `files`/`links`, lihat **"Video WAN"**; untuk **[HappyWan]({{doc:happywan-video}})** (`happywan` / `happywan-prime`), lihat **"Video HappyWan"**; untuk **[PixVerse V7]({{doc:pixverse-video}})** (`pixverse-v7-jm`), lihat **"Video PixVerse"**.

#### Contoh Penghantaran Tugasan
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedance-2-5-260628",
    "prompt": "Membuka pintu klasik Eropah untuk menyingkap istana fantasi di atas lautan awan, pandangan udara, perincian 4K",
    "resolution": "1080p",
    "duration": 5
  }'
```

#### Respons Penghantaran (Dapatkan Task ID)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

### 2. Tinjau Hasil Tugasan
* **Laluan**: `/v1/video/generations/{task_id}` atau `/v1/tasks/{task_id}`
* **Kaedah Permintaan**: `GET`

#### Contoh Respons Pertanyaan (Penjanaan Berjaya)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```

### 3. Batalkan Tugasan Video
* **Laluan**: `/v1/video/generations/{task_id}` atau `/v1/tasks/{task_id}`
* **Kaedah Permintaan**: `DELETE`
* **Penerangan**: Batalkan tugasan yang belum selesai. Untuk ComfyUI laman ini: prapotongan yang dibekukan hanya dipulangkan selepas nod mengesahkan pelaksanaan telah dihentikan dan tiada video dihasilkan lagi; jika penjanaan sudah berjaya, pembatalan akan gagal dan caj dikenakan seperti biasa. Untuk Volcengine Ark, gunakan `DELETE /api/v3/contents/generations/tasks/{task_id}` natif

```bash
curl -X DELETE https://{{domain}}/v1/video/generations/video_task_abc123xyz789 \
  -H "Authorization: Bearer sk-your_token"
```

### 4. Spesifikasi Jenis Imej Multimodal (images)
Untuk "Imej-ke-Video" atau "Video Rujukan Berbilang Imej", get laluan menyediakan antara muka multimodal serasi OpenAI yang sangat fleksibel. Anda boleh menghantar satu atau lebih imej melalui `images` (atau `image_urls`) dan menentukan peranan setiap imej dalam penjanaan video (seperti bingkai pertama, bingkai terakhir, atau imej rujukan) dalam salah satu daripada dua cara berikut:

#### ① Mod Inferens Bilangan Pintar (Mod Minimal)
Jika anda menghantar **senarai rentetan URL imej tulen**, get laluan akan membuat inferens jenisnya secara automatik berdasarkan bilangan imej yang dibekalkan:
* **Hanya 1 imej dihantar**: Dikenal pasti secara automatik sebagai **Bingkai Pertama video (First Frame / Start Frame)**.
* **Tepat 2 imej dihantar**: Imej pertama dikenal pasti sebagai **Bingkai Pertama**, dan imej kedua dikenal pasti sebagai **Bingkai Terakhir (Last Frame / End Frame)**.
* **3 imej atau lebih dihantar**: Semua imej dikenal pasti secara automatik sebagai **Imej Rujukan Berbilang Imej (Reference Image)**.

*Contoh Panggilan:*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "Adegan beralih dengan lancar daripada imej pertama ke pemandangan gaya klasik Cina dalam imej kedua",
  "images": [
    "https://example.com/first_frame.png",
    "https://example.com/last_frame.png"
  ]
}
```

#### ② Mod Pengisytiharan Peranan Eksplisit (Mod Lanjutan)
Jika anda mahukan kawalan tepat terhadap peranan setiap imej, atau mahu menetapkan satu imej sebagai bingkai terakhir atau imej rujukan, hantar elemen tatasusunan sebagai **objek dengan medan `role` (atau `type`)**:
* **Bingkai pertama**: `"role": "first_frame"` atau `"role": "first"`
* **Bingkai tengah**: `"role": "middle_frame"` (mod penjanaan berbilang bingkai utama, cth., Kling 4.0)
* **Bingkai terakhir**: `"role": "last_frame"`, `"role": "last"`, atau `"role": "tail"` (utamakan `"last_frame"`)
* **Imej rujukan**: `"role": "refer_image"` atau `"role": "reference_image"`

*Contoh Panggilan:*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "Seekor anjing husky sedang berlari",
  "images": [
    {
      "url": "https://example.com/dog_reference.png",
      "role": "reference_image"
    }
  ]
}
```
Hantar parameter mengikut konvensyen peranan di atas.