# Protokol Asli MAGI-2 & Serasi Ark

Halakan Base URL klien Sand.ai atau SDK Ark ke platform ini dan gantikan kunci API untuk terus memanggil MAGI-2. [Dokumen Sand.ai](https://platform.sand.ai/docs/get-started)

### 1. Titik Akhir Rasmi
* **Penghantaran Natif Sand.ai**: `POST /v2/generations`
* **Semakan Natif Sand.ai**: `GET /v2/generations/{id}`
* **Penghantaran Serasi Ark**: `POST /compatible/ark/api/v3/contents/generations/tasks`
* **Semakan Serasi Ark**: `GET /compatible/ark/api/v3/contents/generations/tasks/{id}`
* **Header Pengesahan**: `Authorization: Bearer sk-your_token_here`

### 2. Status & Kekangan
* **Asli (`/v2/generations/{id}`)**: `queued`, `processing`, `succeeded` (`output.videoUrl`), `failed`, `canceled`.
* **Ark (`/compatible/ark/.../{id}`)**: `queued`, `running`, `succeeded` (`content.video_url`), `failed`, `cancelled`, `expired`.
* **Kekangan**: Tetap `1080p` (mengikut luas piksel setara ≈ `1920×1080`), `4`–`30`s atau `-1` adaptif, menyokong nisbah `adaptive`, audio aktif secara lalai, `safetyIdentifier` / `safety_identifier` dipulangkan verbatim semasa semakan, URL `https://` awam sahaja, jangan hantar `watermark`.

### 3. Contoh

#### A. Rujukan Pelbagai Mod Natif Sand.ai (`POST /v2/generations`)
```bash
curl -X POST https://{{domain}}/v2/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "parts": [
      { "type": "text", "text": "Penari berpakaian sutera merah menari di lorong batu berlentera diiringi petikan guqin" },
      { "type": "reference_image", "image": { "url": "https://example.com/dancer.png" } },
      { "type": "reference_audio", "audio": { "url": "https://example.com/guqin.mp3" } }
    ],
    "duration": 6,
    "aspectRatio": "16:9",
    "resolution": "1080p",
    "generateAudio": true
  }'
```

#### B. Bingkai Mula & Akhir Serasi Ark (`POST /compatible/ark/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/compatible/ark/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "content": [
      { "type": "text", "text": "Kabus pagi beransur hilang sambil kamera meluncur lancar ke tasik pergunungan bermandikan cahaya matahari" },
      { "type": "image_url", "image_url": { "url": "https://example.com/start.png" }, "role": "first_frame" },
      { "type": "image_url", "image_url": { "url": "https://example.com/end.png" }, "role": "last_frame" }
    ],
    "duration": 5,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

> [!TIP]
> Untuk SDK Ark rasmi, tetapkan `base_url` kepada `https://{{domain}}/compatible/ark/api/v3`; semak melalui `GET /v2/generations/{id}` atau `/compatible/ark/api/v3/contents/generations/tasks/{id}`. Lihat **[Video MAGI-2]({{doc:magi-video}})** untuk senarai penuh parameter.
