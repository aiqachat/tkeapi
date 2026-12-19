# Panduan API Natif Volcengine Ark

Jika klien anda sudah menggunakan laluan permintaan Volcengine Ark, halakan Base URL ke platform ini dan gunakan Kunci API platform anda—tidak perlu menulis semula muatan kepada format OpenAI.

### 1. Sembang & Respons Natif (Chat & Responses)
* **Titik Akhir Sembang**: `/api/v3/chat/completions`
* **Titik Akhir Respons Natif**: `/api/v3/responses`
* **Kaedah Permintaan**: `POST`

Menyokong Muatan Permintaan Volcengine Ark. Untuk spesifikasi parameter, lihat [Dokumentasi Rasmi Volcengine Ark](https://www.volcengine.com/docs/82379/1298454). [API Sembang & Respons](https://www.volcengine.com/docs/82379/1298454)

### 2. Penjanaan Imej Natif (Image Generations)
* **Titik Akhir**: `/api/v3/images/generations`
* **Kaedah Permintaan**: `POST`

Utamakan edisi pantas `doubao-seedream-5-0-flash-260915` atau edisi ketepatan tinggi `doubao-seedream-5-0-pro-260628` (kedua-duanya menyokong imej tunggal, penguraian lapisan `layer_decomposition`, dan saluran alfa `background`). **Nota: Kedua-dua Flash dan Pro hanya menyokong imej tunggal (penjanaan berkumpulan / `sequential_image_generation` dilarang sama sekali, jika dikonfigurasikan akan menyebabkan ralat)**; untuk penjanaan berkumpulan gunakan `doubao-seedream-5-0-260128`. Badan senario terdapat dalam panduan "Penjanaan Imej doubao-seedream". [API Imej](https://www.volcengine.com/docs/82379/1541523)

### 3. Tugasan Penjanaan Video Natif (Video Studio)
* **Hantar Tugasan**: `/api/v3/contents/generations/tasks` (`POST`)
* **Semak Status Tugasan**: `/api/v3/contents/generations/tasks/{task_id}` (`GET`)
* **Batalkan/Padam Tugasan**: `/api/v3/contents/generations/tasks/{task_id}` (`DELETE`)
* **Senaraikan Sejarah Tugasan**: `/api/v3/contents/generations/tasks` (`GET`)

Utamakan `doubao-seedance-2-5`. `role` bagi `content`: `first_frame` / `last_frame` / `reference_image` / `reference_video` / `reference_audio`. [API Video](https://www.volcengine.com/docs/82379/1520757)

2.5: tempoh `4`–`30` atau `-1`; tetapkan `omni_reference_task_type` (`auto`/`edit`/`extend`); `output_format` ialah `mp4`/`mov`. Suntingan memerlukan `ratio=adaptive` dan `duration=-1`; bingkai pertama/pelanjutan memerlukan `ratio=adaptive`. Badan senario terdapat dalam panduan "Penjanaan Video Seedance". Model lama seperti 2.0 terdapat di penghujung halaman tersebut.

```json
{
  "model": "doubao-seedance-2-5",
  "content": [
    {"type": "text", "text": "Watak daripada imej rujukan berjalan menyusuri jalanan selepas hujan"},
    {"type": "image_url", "image_url": {"url": "https://example.com/ref.png"}, "role": "reference_image"}
  ],
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```

### 4. Sintesis Pertuturan & Penjanaan Audio (TTS & Audio)
* **Audio Gen 1.5 (Segerak)**: `/api/v3/contents/generations` (`POST`) — `doubao-seed-audio-1-5-261128` (Bearer); teks, rujukan audio/imej/video, pemisahan trek (`separate_audio`), alih suara 30 bahasa (`dubbing_video`); caj/min mengikut `usage.duration_ms` 4 kadar (0 jika gagal).
* **TTS 3.0 (Strim JSONL)**: `/api/v3/text-to-speech/{voice_id}/streaming` (`POST`) — `doubao-seed-tts-3.0` (`X-Api-Key` / Bearer); suara 3.0 dalam laluan, sokong `instructions` & cap masa; caj aksara (Han=2, lain=1).
* **TTS 2.0 (SSE / Chunked)**: `/api/v3/tts/unidirectional/sse` · `/api/v3/tts/unidirectional` (`POST`) — pengesahan `X-Api-Key`, model melalui `X-Api-Resource-Id` atau `model`; pulang bingkai JSON Base64.
* **Audio Gen 1.0 (Segerak)**: `/api/v3/tts/create` (`POST`) — `seed-audio-1.0` (`X-Api-Key` / Bearer); rujuk `references` mengikut urutan `@音频1`–`@音频3`, imej eksklusif dengan audio/suara; caj saat `original_duration`.

> [!TIP]
> Guna `/v1/audio/speech` untuk audio binari terus; contoh `curl`, jadual parameter dan panduan `@音频N` di **[Audio & TTS Doubao]({{doc:volc-audio}})**.

### 5. API Pembenaman Multimodal (Multimodal Embeddings)
* **Titik Akhir**: `/api/v3/embeddings/multimodal` (`POST`)

Menyokong Muatan Permintaan Volcengine Ark sepenuhnya untuk pengekstrakan vektor ciri multimodal, dengan pengebilan berasingan yang terperinci bagi penggunaan token teks dan token imej.

### 6. Tugasan Penjanaan 3D Natif (3D Generation)
* **Hantar / Pertanyaan / Batal**: Titik akhir natif `/api/v3/contents/generations/tasks` (`POST`) dan `/api/v3/contents/generations/tasks/{task_id}` (`GET`/`DELETE`) menghalakan tugas secara automatik mengikut jenis model; titik akhir serasi OpenAI ialah `/v1/3d/generations` dan `/v1/3d/generations/{task_id}`.
* **Model Disokong**: `doubao-seed3d-2-0-260328` (Imej tunggal ke 3D), `hyper3d-gen2-260112` (Teks / Imej ke 3D), `hitem3d-2-0-251223` (Imej / Berbilang Sudut ke 3D).
* **Parameter Utama**: `file_format` (`glb` / `obj` / `usd` / `usdz`), `subdivision_level` (`low` / `medium` / `high`), `seed`, `callback_url`; aset yang dijana dipulangkan dalam `content.file_url` dan dibilkan mengikut `usage.completion_tokens`.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "content": [
    {"type": "image_url", "image_url": {"url": "https://example.com/object.png"}}
  ],
  "subdivision_level": "medium",
  "file_format": "glb"
}
```

> [!TIP]
> Lihat spesifikasi serasi OpenAI di **[Penjanaan 3D]({{doc:3d}})**, serta contoh Seed3D / Hyper3D / Hitem3D dan kamus parameter di **[Penjanaan 3D Volcengine]({{doc:volc-3d}})**.
