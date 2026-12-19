# PixVerse-Video (V7)

Das Videomodell PixVerse V7 (`pixverse-v7-jm`) unterstützt Text-to-Video, Startframe-Image-to-Video sowie multimodale Referenzgenerierung (Bild / Video / Audio) über das asynchrone OpenAI-kompatible Protokoll.

- **OpenAI-kompatibel**: Übermittlung per `POST /v1/video/generations`, Abfrage per `GET /v1/video/generations/{task_id}` (oder `GET /v1/tasks/{task_id}`)

> [!NOTE]
> - **Standardwerte & unterstützte Bereiche**: Standardmäßig `resolution: "720p"` (`480p`, `720p`, `1080p`, `2k`; **`4k` wird nicht unterstützt**), `ratio: "16:9"` (`16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3`; **`adaptive` wird nicht unterstützt**) und `duration: 5` (`4`–`60` ganze Sekunden).
> - **Modus- & Medienregeln**: **Endframes (`last_frame`) werden nicht unterstützt**. Im Startframe-Modus ist genau 1 Bild erlaubt und eine Mischung mit Referenzmedien unzulässig. In `images` wird 1 einfache URL standardmäßig als `first_frame` gewertet, während 2+ einfache URLs oder Anfragen mit `videos`/`audios` als `reference_image` gelten (für ein einzelnes Referenzbild ohne Video/Audio explizit `{ "url": "...", "role": "reference_image" }` übergeben). Insgesamt max. 40 Referenzmedien (Bilder ≤ 30; Videos ≤ 5 mit je 3–30 s und gesamt ≤ 30 s; Audio ≤ 5 mit je 3–30 s und gesamt < 30 s; Audio allein ist unzulässig). Öffentliche URLs müssen ohne Authentifizierung direkt abrufbar sein.
> - **Abrechnung & Aufbewahrung**: Abrechnung nach `(Ausgabelänge + Gesamtlänge Referenzvideos) × Auflösungssatz` (Startframe, Referenzbilder und Referenzaudio sind kostenlos). Bei Übergabe von `videos` enthält das finale `usage`-Objekt `input_video_duration`, `output_video_duration` und die gesamte `duration`. Ergebnis-URLs bleiben bis zu 72 Stunden gültig; bitte zeitnah herunterladen.

---

## 1. Videogenerierungs-Auftrag senden (POST)

### A. Text-to-Video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Sonnenuntergang am Meer, Wellen schlagen gegen Küstenfelsen, langsamer Kameraschwenk zur Seite, filmisches Licht",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Startframe-Image-to-Video
> Unterstützt nur genau 1 Startframe-Bild ohne Mischung mit Referenzbildern, Videos oder Audio (`last_frame` wird nicht unterstützt).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Die Person dreht sich um und geht bei natürlichem Tageslicht auf die Kamera zu",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. Multimodale Referenz (Bild + Video + Audio)
> Audio darf nicht allein übergeben werden und muss mit `images` oder `videos` kombiniert werden.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Figur aus dem Referenzbild übernehmen, Kameraführung des Referenzvideos und Rhythmus des Audios auf einer regennassen Straße bei Nacht nutzen",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. Auftragsstatus abfragen (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Parameterübersicht

| Parameter | Typ | Erforderlich | Standard | Beschreibung |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Ja** | - | Modell-ID, z. B. `pixverse-v7-jm` |
| `prompt` | `string` | **Ja** | - | Prompt-Text (bis zu 20.000 Zeichen) |
| `images` / `image_urls` | `array` | Nein | - | Startframe (1) oder Referenzbilder (≤ 30, öffentliche URL oder Base64); 1 URL standardmäßig `first_frame`, 2+ oder mit `videos`/`audios` als `reference_image`; für 1 einzelnes Referenzbild `role: "reference_image"` angeben; `last_frame` nicht unterstützt |
| `videos` | `array` | Nein | - | Öffentliche HTTP/HTTPS-URLs der Referenzvideos (≤ 5 Clips, je 3–30 s, gesamt ≤ 30 s) |
| `audios` | `array` | Nein | - | Öffentliche HTTP/HTTPS-URLs der Referenzaudios (≤ 5 Tracks, je 3–30 s, gesamt < 30 s; nur mit `images` oder `videos`, kostenlos) |
| `resolution` | `string` | Nein | `"720p"` | Auflösung: `480p`, `720p`, `1080p`, `2k` (`4k` nicht unterstützt) |
| `ratio` | `string` | Nein | `"16:9"` | Seitenverhältnis: `16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3` (`adaptive` nicht unterstützt) |
| `duration` | `integer` | Nein | `5` | Ausgabelänge in ganzen Sekunden (`4`–`60`) |
| `callback_url` | `string` | Nein | - | Webhook-URL für asynchronen Abschluss (öffentlich erreichbares HTTPS) |

---

## 4. Antwortbeispiele

**Übermittlung**: `{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**Abgeschlossen** (z. B. 8 s Ausgabe + 6 s Referenzvideo):
```json
{
  "id": "vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b",
  "object": "video.generation",
  "status": "completed",
  "created": 1783819200,
  "data": [{ "url": "https://example.com/output/pixverse_v7.mp4" }],
  "usage": {
    "SR": 720,
    "ratio": "9:16",
    "input_video_duration": 6,
    "output_video_duration": 8,
    "duration": 14
  }
}
```

Beim asynchronen Polling kann auch bei HTTP 200 `"status": "failed"` zurückgegeben werden; siehe [Häufige Gateway-Fehlercodes & Fehlerbehebung]({{error_codes_href}}).