# API Peningkatan Pemprosesan Media Volcengine MediaKit

Platform ini menyepadukan perkhidmatan pemprosesan Volcengine AI MediaKit secara mendalam, menyediakan algoritma penyuntingan media lanjutan seperti peningkatan kualiti video, interpolasi bingkai pintar video, pemulihan perincian, dan pemadaman sari kata pintar. Oleh sebab pemprosesan peningkatan video mengambil masa yang lama, semua tugasan menggunakan mekanisme pengiraan tak segerak.

### Dokumentasi Rasmi
Sila rujuk dokumen rasmi Volcengine untuk butiran parameter dan keupayaan:
* [Dokumen Rasmi AI MediaKit](https://docs.volcengine.com/docs/6448/2279230?lang=en)

### 1. Gambaran Keseluruhan Titik Akhir Media Terbuka
* **Peningkatan Kualiti Video (Edisi Standard/Profesional)**: `/api/v1/tools/enhance-video` (`POST`)
* **Peningkatan Kualiti Video (Edisi Pantas)**: `/api/v1/tools/enhance-video-fast` (`POST`)
* **Peningkatan Kualiti Video (Edisi Model Besar Generatif)**: `/api/v1/tools/enhance-video-generative` (`POST`)
* **Pemadaman Sari Kata Video**: `/api/v1/tools/erase-video-subtitle` (`POST`)
* **Pertanyaan Status Tugasan (Umum)**: `/api/v1/tasks/{task_id}` (`GET`)

### 2. Contoh Penghantaran Tugasan Peningkatan Kualiti Video
* **Laluan**: `/api/v1/tools/enhance-video`
* **Kaedah Permintaan**: `POST`

#### Format Payload Permintaan
```json
{
  "model": "vve-sd",
  "video_url": "https://example.com/assets/input_video.mp4",
  "mode": "standard",
  "scene": "aigc",
  "resolution": "1080p",
  "fps": 60
}
```
* `model`: Nama model pratetap untuk peningkatan pemprosesan media. Contohnya: `vve-sd` (Peningkatan Kualiti Video Standard), `vve-pf` (Edisi Profesional), `vve-ft` (Edisi Pantas), `vve-gt` (Peningkatan Model Besar Generatif), `vvs-er` (Pemadaman Sari Kata), `vvs-ep` (Pemadaman Sari Kata Terperinci)
* `video_url`: Alamat rangkaian video asal yang akan diproses (mestilah pautan terus yang boleh diakses secara awam)
* `resolution`: Resolusi super sasaran. Pilihan: `720p`, `1080p`, `2k`, `4k`
* `fps`: Kadar bingkai sasaran (menyokong interpolasi sehingga 60 fps)

#### Respons Penghantaran
```json
{
  "task_id": "vve_task_1729495831000",
  "status": "pending"
}
```

### 3. Meninjau Keputusan Tugasan Video
* **Laluan**: `/api/v1/tasks/vve_task_1729495831000`
* **Kaedah Permintaan**: `GET`

#### Contoh Respons
```json
{
  "task_id": "vve_task_1729495831000",
  "status": "success",
  "result": {
    "video_url": "https://example.com/output/enhanced_video.mp4",
    "duration": 15.5,
    "resolution": "1920x1080",
    "fps": 60
  }
}
```

### 4. Mekanisme Pengebilan & Pemotongan Media
Tugasan media Volcengine MediaKit tergolong dalam kategori "Video" dan menggunakan model "pengebilan mengikut tempoh (CNY/saat)". Peraturan potongan ditentukan oleh peraturan "Pengebilan Resolusi Super Video Rasmi Volcengine MediaKit" yang ditetapkan oleh sistem, dengan harga berperingkat berdasarkan **resolusi sasaran** dan **kadar bingkai sasaran**. Hanya apabila tugasan tak segerak berjaya dilaksanakan (`status = "success"`), get laluan akan melengkapkan penyelesaian dan pemotongan kuota dengan tepat berdasarkan tempoh video sebenar yang diproses (`duration`).