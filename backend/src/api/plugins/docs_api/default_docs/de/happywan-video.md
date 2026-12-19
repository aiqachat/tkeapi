# HappyWan-Video

Alibaba Bailians All-in-One-Videomodelle `happywan` (Standard) und `happywan-prime` (Schnell) unterstützen `480P`–`1080P`, bis zu `45s` mit Ton, Text-to-Video, Keyframes, multimodale Referenzen, Bearbeitung und Verlängerung. Offiziell: [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference).

- **OpenAI-kompatibel (empfohlen)**: Einreichen `POST /v1/video/generations`; Abfragen `GET /v1/video/generations/{task_id}` (oder `/v1/tasks/{task_id}`)
- **Natives Bailian-Passthrough**: Einreichen `POST /api/v1/services/aigc/video-generation/video-synthesis` (Header `X-DashScope-Async: enable`); Abfragen `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **Standards & Limits**: Standard `1080P`, `duration: -1` (adaptiv oder `2`–`45`), `ratio: "adaptive"`, `audio: true` (gleicher Preis mit/ohne Ton), `output_format: "mp4"`; Limits: Bilder ≤ 50, Videos ≤ 10, Audios ≤ 10.
> - **Ausschluss & Einzelbild-Mapping**: Start-/End-Frames (`first_frame` / `last_frame`) und Referenzen (`reference_*`) dürfen nicht gemischt werden. Bei Videos/Audios oder `reference_task_type` (`reference` / `edit` / `extend`) wird ein einzelnes Bild zu `reference_image`.

---

## 1. OpenAI-kompatible Integration (POST)

### A. Text-to-Video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Ein Kätzchen läuft über ein mondbeschienenes Dach, Neonlichter flackern fern, kinoreife Kamerafahrt",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. Start-/End-Frame (mit letztem Frame)
> 1 URL = `first_frame`, 2+ URLs = `reference_image`; für Keyframes explizites `role` angeben.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Sanfte Kamerafahrt vom Blumenfeld zum goldenen Sonnenuntergang über den Wolken",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. Multimodale Referenz (Bild + Video + Audio)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Bewegung aus Video 1 mit Figur aus Bild 1 und Szene aus Bild 2, synchron zu Audio 1",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. Videobearbeitung & Verlängerung
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Video 1 in Stop-Motion-Knetstil verwandeln, Bewegung und Originalton behalten",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **Verlängerung**: `reference_task_type` auf `"extend"` setzen, `ratio: "adaptive"` beibehalten und nur `videos` senden.

---

## 2. Ergebnis abfragen (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Parameterreferenz

| Parameter | Typ | Erforderlich | Standard | Beschreibung |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Ja** | - | `happywan` (Standard) oder `happywan-prime` (Schnell) |
| `prompt` | `string` | Nein | - | Text-Prompt (erforderlich ohne `media`) |
| `images` / `image_urls` | `array` | Nein | - | URL oder `{url, role}`-Array (≤ 50; 1 URL = `first_frame`, 2+ = `reference_image`) |
| `videos` / `audios` | `array` | Nein | - | Referenzvideo- / Audio-URLs (je ≤ 10; `reference_video` / `reference_audio`) |
| `reference_task_type` | `string` | Nein | `"auto"` | `auto`, `reference`, `edit` (`duration=-1`, `ratio="adaptive"`), `extend` (`ratio="adaptive"`, nur `videos`) |
| `resolution` / `size` | `string` | Nein | `"1080P"` | `480P`, `720P`, `1080P` |
| `ratio` | `string` | Nein | `"adaptive"` | `adaptive`, `16:9`, `9:16`, `4:3`, `3:4`, `1:1`, `21:9` |
| `duration` | `integer` | Nein | `-1` | `-1` (adaptiv) oder ganzzahlig `2`–`45` Sek. |
| `audio` / `generate_audio` | `boolean` | Nein | `true` | `true` Tonspur erzeugen / `false` stumm (gleicher Preis) |
| `output_format` | `string` | Nein | `"mp4"` | `mp4` oder `mov` |
| `return_last_frame` | `boolean` | Nein | `false` | `true` Direkt-URL des letzten Frames (JPEG) zurückgeben / `false` nicht zurückgeben |
| `watermark` / `seed` | `bool/int` | Nein | `false/-` | `watermark`: `true` mit Wasserzeichen / `false` ohne; `seed`: ganzzahliger Zufalls-Seed |

---

## 4. Natives Bailian-Passthrough (SDK-Migration)

DashScope-SDK-Nutzer setzen **nur Base-URL auf `https://{{domain}}`** samt Token (Abfrage über `GET /api/v1/tasks/{task_id}`):

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "Streetdance-Szene mit Figur aus Bild 1 und Bewegung aus Video 1",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. Antwortbeispiele

**Einreichung**: `{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**Abgeschlossen**:
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

Beim asynchronen Polling kann auch bei HTTP 200 `"status": "failed"` zurückgegeben werden; siehe [Häufige Gateway-Fehlercodes & Fehlerbehebung]({{error_codes_href}}).
