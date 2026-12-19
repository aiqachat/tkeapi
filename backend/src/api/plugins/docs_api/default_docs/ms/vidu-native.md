# Panduan Penyepaduan Protokol Natif Vidu

Jika aplikasi klien anda menggunakan SDK rasmi Vidu atau muatan permintaan natif, anda boleh menghalakan Base URL terus ke platform ini dan menggunakan titik akhir rasmi Vidu dengan lancar. [Dokumentasi Pembangun Vidu](https://platform.vidu.cn/docs)

### 1. Titik Akhir Model Video (Asal Rasmi)
* **Teks-ke-Video**: `POST /ent/v2/text2video` (Memerlukan model yang menyokong teks-ke-video, cth. `viduq2`)
* **Imej-ke-Video**: `POST /ent/v2/img2video` (Disokong oleh `viduq4-preview`, `viduq2`, dll.)
* **Bingkai Mula-Akhir-ke-Video**: `POST /ent/v2/start-end2video` (Memerlukan model yang menyokong bingkai mula-akhir, cth. `viduq2`)
* **Rujukan-ke-Video**: `POST /ent/v2/reference2video` (Disokong oleh model rujukan berbilang subjek/audio seperti `viduq4-preview`)
* **Semak Status Tugasan & Tinjau Hasil**: `GET /ent/v2/tasks/{id}/creations`

### 2. Pengesahan & Spesifikasi Umum
* **Kaedah Pengesahan**: Hantar token Bearer dalam pengepala permintaan HTTP:
  ```http
  Authorization: Bearer sk-your_token_here
  ```
* **Respons Penghantaran Tugasan**: Mengandungi ID tugasan `task_id`, jenis tugasan `type`, status `state: "created"`, nama model `model` dan parameter yang dihantar;
* **Respons Peninjauan**: Memulangkan `id`, `type`, `state` (`"success"` / `"failed"` / `"processing"` / `"queueing"`), `err_code`, dan tatasusunan `creations` dengan `id`, `url`, dan `cover_url`.

### 3. Contoh Permintaan Natif (Curl)

#### A. Hantar Tugasan Imej-ke-Video (cth. viduq4-preview)
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Gadis dalam gambar menoleh dan tersenyum lembut sambil angin meniup rambutnya, pencahayaan sinematik yang realistik",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### B. Hantar Tugasan Teks-ke-Video (Memerlukan model yang menyokong teks-ke-video)
```bash
curl -X POST https://{{domain}}/ent/v2/text2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq2",
    "prompt": "Anak anjing Shiba Inu comel berlari dengan gembira di padang rumput hijau di bawah sinar matahari yang cerah, ultra-realistik",
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### C. Tinjau Status Tugasan
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

### 4. Nota Keserasian
* Jika menggunakan klien serasi OpenAI standard, anda boleh menggunakan `/v1/video/generations`;
* Jika menggunakan SDK rasmi Vidu atau skrip rasmi, panggil `/ent/v2/*` secara terus;
* Kedua-dua laluan protokol berkongsi kebenaran token, penghalaan saluran pengimbangan beban dan penyelesaian pengebilan yang bersepadu.
