# Panduan Protokol Asal Kling AI

Laluan protokol asal rasmi Kling. Panggil menggunakan kunci API platform ini. [API Penjanaan Imej](https://klingai.com/document-api/apiReference/model/OmniImage) | [API Penjanaan Video](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. Titik Akhir Model Video (Asal Rasmi)
* **Teks ke Video**: `/text-to-video/{model_id}` (`POST`)
* **Imej ke Video**: `/image-to-video/{model_id}` (`POST`)
* **Rujukan Video ke Video Omni**: `/omni-video/{model_id}` (`POST`)
* **Draf ke Video Akhir**: `/draft-to-video/{model_id}` (`POST`)
* **Pertanyaan Status Tugas**: `/tasks?task_ids={task_id}` (`GET`)

*Nota: Titik akhir pertanyaan menyokong pertanyaan status tugas tunggal atau berkelompok melalui parameter pertanyaan URL `task_ids`.*

### 2. Contoh Asal Kling 4.5 (`kling-4.5`)
Menyokong teks ke video, bingkai mula/mula-akhir dan naik taraf draf (`1080p` akhir, draf `480p` tanpa parameter `draft`, `4`–`45`s, nisbah `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`; imej/video/audio rujukan tidak disokong). Lihat OpenAI dalam [Penjanaan Video Kling]({{doc:kling-video}}).

* **Teks ke Video** (`POST /text-to-video/kling-4.5`; tetapkan `resolution: "480p"` untuk jana draf):
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **Imej ke Video / Bingkai Mula-Akhir** (`POST /image-to-video/kling-4.5`; masukkan `prompt` dalam `contents`, tanpa `aspect_ratio`):
```bash
curl -X POST https://{{domain}}/image-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      { "type": "prompt", "text": "A person walks naturally into a garden with soft light" },
      { "type": "first_frame", "url": "https://example.com/first.png" },
      { "type": "last_frame", "url": "https://example.com/last.png" }
    ],
    "settings": { "duration": 5, "resolution": "1080p" }
  }'
```

* **Draf ke Video Akhir (`1080p`)** (`POST /draft-to-video/kling-4.5`; `draft_id` diambil daripada `/tasks` `data[0].outputs[0].id` atau `id` tugas):
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **Pertanyaan Status Tugas** (`GET /tasks?task_ids={task_id}`, memulangkan format Kling `code: 0`, `data[0].outputs[]`, `usage.output_duration`):
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. Titik Akhir Model Imej
* **Teks/Imej ke Imej Piawai**: `/v1/images/generations` (`POST`)
* **Berbilang Imej ke Imej**: `/v1/images/multi-image2image` (`POST`)
* **Penjanaan Imej Omni**: `/v1/images/omni-image` (`POST`)
* **Pertanyaan Status Tugas**: `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. Rujukan Dokumentasi Rasmi Kling
Untuk struktur muatan permintaan terperinci (seperti kawalan kamera `camera_control`, kawalan nisbah `aspect_ratio`, imej bingkai mula dan akhir, dll.), sila rujuk piawaian rasmi. Anda boleh terus ke dokumentasi rasmi dari sini:
* [Spesifikasi Kling 4.5 Teks ke Video](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [Spesifikasi Kling 4.5 Imej ke Video](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [Spesifikasi Kling 4.5 Draf ke Video](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [Spesifikasi Rasmi Kling OmniVideo](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [Spesifikasi Rasmi Kling OmniImage](https://klingai.com/document-api/apiReference/model/OmniImage)