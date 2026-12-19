# MiniMax-Videogenerierung

OpenAI-kompatibel: `POST /v1/video/generations`. Nativer Pfad: `/v2/video_generation`. [Video-Generierungs-API](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

MiniMax H3 unterstützt Text-to-Video, Start-/Endbild-Image-to-Video sowie multimodale Referenz-Videogenerierung aus Bild/Video/Audio. Es werden nun zwei Aufrufmodi unterstützt:

- OpenAI-kompatibel: Einreichen über `POST /v1/video/generations`, Abfragen (Polling) über `GET /v1/video/generations/{task_id}`
- Offiziell nativ (MiniMax): Einreichen über `POST /v2/video_generation`, Abfragen (Polling) über `GET /v2/query/video_generation/{task_id}`

> **Sich gegenseitig ausschließende Modi**: Start-/Endbild-Generierung (`first_frame`/`last_frame`) und Referenz-Generierung (`reference_image`/`reference_video`/`reference_audio`) können nicht kombiniert werden.

---

## 1. OpenAI-kompatible Integration (POST)

* **HTTP Method**: `POST`
* **Anfragepfad**: `https://{{domain}}/v1/video/generations`
* **Authentifizierungs-Header**: `Authorization: Bearer sk-your_token`

### A. Text-to-Video

Für Text-to-Video ist `ratio` erforderlich und darf nicht `adaptive` sein.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Epischer Space-Opera-Trailer: Eine Kapitänin steht allein vor dem Panoramafenster, die Flotte springt in den Hyperraum, die Brücke bebt, sie bleibt zurück",
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Image-to-Video (Startbild / Start- & Endbild)

1 Bild entspricht standardmäßig dem Startbild; 2 Bilder entsprechen standardmäßig Start- + Endbild. Sie können `role` auch explizit angeben.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Kamerafahrt auf die Person im Hintergrund zu, dichterer Dampf steigt aus der Ramen-Schüssel auf, flüssige und natürliche Bewegung",
    "images": [
      "https://example.com/first_frame.png",
      "https://example.com/last_frame.png"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

Beispiel mit expliziter Rolle:

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Die Person dreht sich langsam um und lächelt, leichte Kamerafahrt nach vorn",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "resolution": "768P",
    "duration": 6
  }'
```

### C. Multi-Bild-Referenz-Videogenerierung

Verwenden Sie `role: "reference_image"` (oder das gleichwertige Feld `type`). Im Referenzmodus dürfen keine Start-/Endbilder übergeben werden.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Charakterdesign aus Bild 1 und Café-Szene aus Bild 2 übernehmen, ruhige Kranfahrt, die Figur trägt Kaffee und nimmt Platz",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/cafe.png", "role": "reference_image" }
    ],
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Multimodale Referenz-Generierung (Bild + Video + Audio)

Erfordert mindestens ein Referenzbild oder ein Referenzvideo; Audio allein wird nicht unterstützt.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Die Figur sagt: Geh mit dem Wind, lebe im Moment. Klangfarbe folgt dem Referenzaudio, Bewegung folgt dem Referenzvideo",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": [
      "https://example.com/motion_ref.mp4"
    ],
    "audios": [
      "https://example.com/voice_ref.mp3"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

---

## 2. OpenAI-kompatibles Polling-Ergebnis (GET)

* **Anfragepfad**: `/v1/video/generations/{task_id}` oder `/v1/tasks/{task_id}`

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Beispiele für offizielle native MiniMax-Routen

Native Routen eignen sich ideal für Clients, die bereits mit dem offiziellen MiniMax-SDK bzw. dessen Request-Payloads integriert sind – ersetzen Sie einfach die Base-URL und die Authentifizierung, ohne auf das OpenAI-kompatible Format umzuschreiben.

### A. Native Aufgabeneinreichung

* **Anfragepfad**: `/v2/video_generation`

```bash
curl -X POST https://{{domain}}/v2/video_generation \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "content": [
      { "type": "text", "text": "Verregnete Großstadtnacht mit Neonlichtern, langsame Kamerafahrt nach vorn, die Person dreht sich um und blickt in die Kamera" },
      { "type": "image_url", "image_url": { "url": "https://example.com/first_frame.png" }, "role": "first_frame" }
    ],
    "resolution": "2K",
    "duration": 5,
    "aigc_watermark": true
  }'
```

### B. Native Aufgabenabfrage

* **Anfragepfad**: `/v2/query/video_generation/{task_id}`

```bash
curl -X GET https://{{domain}}/v2/query/video_generation/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 4. Vollständige Parameterreferenz

| Parameter | Typ | Erforderlich | Standardwert | Beschreibung & Einschränkungen |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Ja** | - | Videomodell; auf dem V2-Kanal derzeit `MiniMax-H3` (maßgeblich ist der tatsächlich auf der Plattform gelistete Modellname). |
| `prompt` | `string` | Erforderlich für OpenAI-kompatibel | - | Textbeschreibung. Wird bei Nutzung des OpenAI-kompatiblen Pfads verwendet. |
| `images` / `image_urls` | `array` | Nein | - | Bild-URLs oder `{url, role}`. Standard: 1 → `first_frame`, 2 → Start-/Endbild, 3+ → `reference_image`. Mögliche Rollen: `first_frame`/`last_frame`/`reference_image` (`type` ist gleichwertig). Maximal 9 Referenzbilder. |
| `videos` | `array` | Nein | - | Referenzvideo-URLs oder -Objekte; Standard `role=reference_video`, max. 3 Clips, ca. 2–15 s pro Clip, Gesamtdauer ≤15 s. |
| `audios` | `array` | Nein | - | Referenzaudio; Standard `role=reference_audio`, max. 3 Clips; darf nicht als einzige Referenz verwendet werden. |
| `content` | `array` | Empfohlen für nativ | - | Multimodales Array; sind zusätzlich flache Felder vorhanden, hat `content` Vorrang. Ideal für die offizielle native MiniMax-Route. |
| `resolution` | `string` | **Ja*** | - | `768P` oder `2K`. |
| `duration` | `integer` | **Ja*** | - | Generierungsdauer in Sekunden, wählbar `4`–`15`. |
| `ratio` | `string` | Bedingt | - | Bei Text-to-Video erforderlich und nicht `adaptive`: `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`. Bei Image-to-Video durch Eingabebild bestimmt (`adaptive`). Bei Referenz-Generierung optional, Standard `adaptive`. |
| `watermark` / `aigc_watermark` | `boolean` | Nein | `false` | `true` mit Wasserzeichen / `false` ohne Wasserzeichen (beide Felder gleichwertig). |
| `callback_url` | `string` | Nein | - | Callback-URL für Aufgabenstatus. |

\* Bitte übergeben Sie `resolution` / `duration` explizit.

---

## 5. Antwortbeispiel

* **Antwort beim Einreichen der Aufgabe**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Antwort der Ergebnisabfrage (Abgeschlossen)**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/minimax_h3.mp4"
    }
  ]
}
```
