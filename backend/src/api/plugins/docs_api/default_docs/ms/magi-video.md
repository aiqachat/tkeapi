# Video MAGI-2

Model video audio-visual `magi-2` daripada Sand.ai menyokong **output 1080p, tempoh integer 4–30 saat dan audio segerak lalai**, merangkumi teks-ke-video, kawalan bingkai mula/akhir serta rujukan pelbagai mod (imej, video, audio).

* **Serasi OpenAI**: Hantar `POST /v1/video/generations`, semak `GET /v1/video/generations/{task_id}` (atau `/v1/tasks/{task_id}`)
* **Asli Sand.ai**: Hantar `POST /v2/generations`, semak `GET /v2/generations/{id}`
* **Serasi Ark Sand.ai**: Hantar `POST /compatible/ark/api/v3/contents/generations/tasks`, semak `GET /compatible/ark/api/v3/contents/generations/tasks/{id}` (lihat **[MAGI-2 Asli]({{doc:magi-native}})**)

> [!NOTE]
> * **Lalai**: Resolusi tetap `1080p` (diskalakan mengikut luas piksel setara ≈ `1920×1080`); tempoh `4`–`30`s atau `-1` adaptif (lalai `5`); `generate_audio` / `generateAudio` lalai `true`.
> * **URL Media**: Mesti URL `https://` awam (≤ 10 imej, ≤ 5 video jumlah ≤ 30s, ≤ 5 audio jumlah ≤ 30s).
> * **Kawalan Bingkai lwn Multi-Imej**: Hantar 1 imej atau `role: "first_frame"` / `"last_frame"` dalam `images` untuk bingkai; ≥ 2 URL biasa (atau `role: "reference_image"`) sebagai rujukan berbilang imej.
> * **Jangan Hantar `watermark`**: Protokol rasmi menolak `watermark`; hasil siap memulangkan pautan terus tanpa pengesahan.

---

## 1. Hantar Tugas (POST)

* **POST**: `https://{{domain}}/v1/video/generations`
* **Header Pengesahan**: `Authorization: Bearer sk-your_token_here`

### A. Teks-ke-Video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Jalan Tokyo siberpunk pada malam hujan, papan neon terpantul di jalan basah, kamera bergerak perlahan dengan bunyi hujan dan lalu lintas jauh",
    "duration": 5,
    "ratio": "16:9",
    "resolution": "1080p",
    "generate_audio": true
  }'
```

### B. Bingkai Mula / Akhir
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Peralihan sinematik yang lancar dari puncak bersalji waktu subuh ke lautan awan senja keemasan, kamera naik perlahan dengan bunyi angin lembut",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "duration": 8,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

### C. Rujukan Pelbagai Mod
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Kekalkan rupa watak dari imej rujukan dan gerakan kamera dari video rujukan, berjalan santai di pelantar kayu pantai dengan melodi latar",
    "images": ["https://example.com/character_1.png", "https://example.com/scene_ref.png"],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/bgm_ref.mp3"],
    "duration": 10,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

---

## 2. Semak Keputusan (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/task_01jxyz... \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Rujukan Parameter

| Serasi OpenAI | Natif Sand.ai (`/v2/generations`) | Serasi Ark (`/compatible/ark/...`) | Jenis | Wajib | Lalai | Penerangan & Had |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `model` | `string` | **Ya** | - | ID model, contohnya `magi-2`. |
| `prompt` | `parts[type="text"].text` | `content[type="text"].text` | `string` | Syarat | - | Penerangan babak dan pergerakan (maks 15,000 aksara; wajib untuk teks-ke-video, pilihan pada Ark rasmi apabila media disertakan namun sebahagian saluran perantara masih mewajibkannya). |
| `images` / `image_urls` | `parts[type="reference_image"].image.url` | `content[type="image_url"]` (`role: "first_frame" \| "last_frame" \| "reference_image"`) | `array` | Tidak | - | URL imej atau objek `{url, role}` (maks 10; 1 = bingkai mula, menyokong `first_frame` / `last_frame` / `reference_image`, ≥ 2 URL biasa = rujukan berbilang). |
| `videos` | `parts[type="reference_video"].video.url` | `content[type="video_url"].video_url.url` | `array` | Tidak | - | URL video rujukan (maks 5; 2–30s setiap satu, jumlah ≤ 30s). |
| `audios` | `parts[type="reference_audio"].audio.url` | `content[type="audio_url"].audio_url.url` | `array` | Tidak | - | URL audio rujukan (maks 5; jumlah ≤ 30s). |
| `duration` | `duration` | `duration` | `integer` | Tidak | `5` | Tempoh video dalam saat (integer `4`–`30` atau `-1` adaptif). |
| `ratio` | `aspectRatio` | `ratio` | `string` | Tidak | `"16:9"` | Nisbah aspek: `"21:9"`, `"16:9"`, `"4:3"`, `"1:1"`, `"3:4"`, `"9:16"` atau `"adaptive"` (natif menyokong `w:h`). |
| `resolution` | `resolution` | `resolution` | `string` | Tidak | `"1080p"` | Resolusi output (`"1080p"` sahaja; dikira mengikut luas piksel setara, cth. `21:9` ≈ `2206×946`). |
| `generate_audio` | `generateAudio` | `generate_audio` | `boolean` | Tidak | `true` | `true` jana audio / `false` senyap. |
| `enhance_prompt` | `enhancePrompt` | `enhance_prompt` | `boolean` | Tidak | `false` | `true` aktifkan / `false` matikan penambahbaikan prompt. |
| `seed` | `seed` | `seed` | `integer` | Tidak | `-1` | Benih rawak (`-1` rawak atau `0`–`4294967295`). |
| - | - | `omni_reference_task_type` | `string` | Tidak | - | Mod rujukan pelbagai mod (pilihan Ark, cth. `"auto"`). |
| `safety_identifier` | `safetyIdentifier` | `safety_identifier` | `string` | Tidak | - | Pengecam keselamatan pengguna akhir (1–64 aksara ASCII boleh cetak tanpa ruang, dipulangkan sama semasa semakan). |

---

## 4. Contoh Respons

```json
{
  "id": "task_01jxyz1234567890",
  "object": "video.generation",
  "status": "completed",
  "created": 1796378400,
  "data": [{ "url": "https://cdn.example.com/videos/magi2_output.mp4" }]
}
```
