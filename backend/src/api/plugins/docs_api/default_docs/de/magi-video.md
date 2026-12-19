# MAGI-2-Video

Das audiovisuelle Modell `magi-2` von Sand.ai bietet **1080p-Auflösung, ganzzahlige Längen von 4–30 s und standardmäßig synchronisiertes Audio** für Text-zu-Video, Start-/Endbild-Steuerung sowie multimodale Referenzen (Bild, Video, Audio).

* **OpenAI-kompatibel**: Erstellen `POST /v1/video/generations`, Abfragen `GET /v1/video/generations/{task_id}` (oder `/v1/tasks/{task_id}`)
* **Sand.ai Nativ**: Erstellen `POST /v2/generations`, Abfragen `GET /v2/generations/{id}`
* **Sand.ai Ark-kompatibel**: Erstellen `POST /compatible/ark/api/v3/contents/generations/tasks`, Abfragen `GET /compatible/ark/api/v3/contents/generations/tasks/{id}` (siehe **[Native MAGI-2-API]({{doc:magi-native}})**)

> [!NOTE]
> * **Standards**: Feste `1080p`-Auflösung (skaliert nach äquivalenter Pixelfläche ≈ `1920×1080`); ganzzahlige `duration` `4`–`30` s oder `-1` adaptiv (Standard `5`); `generate_audio` / `generateAudio` standardmäßig `true`.
> * **Medien-URLs**: Nur öffentliche `https://`-URLs (≤ 10 Bilder, ≤ 5 Videos gesamt ≤ 30 s, ≤ 5 Audios gesamt ≤ 30 s).
> * **Frame-Steuerung vs. Multi-Bild**: 1 Bild oder `role: "first_frame"` / `"last_frame"` in `images` für Start-/Endbild; ≥ 2 reine URLs (oder `role: "reference_image"`) für Multi-Bild-Referenz.
> * **Kein `watermark`**: `watermark` nicht senden; fertige Aufgaben liefern direkte URLs ohne Authentifizierung.

---

## 1. Aufgabe erstellen (POST)

* **POST**: `https://{{domain}}/v1/video/generations`
* **Auth-Header**: `Authorization: Bearer sk-your_token_here`

### A. Text-zu-Video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Verregnete Cyberpunk-Straße in Tokio bei Nacht, Neonlichter spiegeln sich auf nassem Asphalt, langsame Kamerafahrt mit Regen- und Stadtgeräuschen",
    "duration": 5,
    "ratio": "16:9",
    "resolution": "1080p",
    "generate_audio": true
  }'
```

### B. Start- / Endbild
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Sanfter filmischer Übergang von einem stillen Schneegipfel im Morgengrauen zu einem goldenen Wolkenmeer bei Sonnenuntergang mit leichtem Wind",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "duration": 8,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

### C. Multimodale Referenz
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Charakteraussehen aus den Referenzbildern und Kamerabewegung aus dem Referenzvideo beibehalten, Spaziergang auf einem Küstensteg mit Hintergrundmelodie",
    "images": ["https://example.com/character_1.png", "https://example.com/scene_ref.png"],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/bgm_ref.mp3"],
    "duration": 10,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

---

## 2. Ergebnis abfragen (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/task_01jxyz... \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Parameterübersicht

| OpenAI-kompatibel | Sand.ai Native (`/v2/generations`) | Ark-kompatibel (`/compatible/ark/...`) | Typ | Pflicht | Standard | Beschreibung & Limits |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `model` | `string` | **Ja** | - | Modell-ID, z. B. `magi-2`. |
| `prompt` | `parts[type="text"].text` | `content[type="text"].text` | `string` | Bed. | - | Szenen- und Bewegungsbeschreibung (max. 15.000 Zeichen; Pflicht bei Text-zu-Video, bei Medien/Frames im offiziellen Ark optional, manche Relays verlangen es weiterhin). |
| `images` / `image_urls` | `parts[type="reference_image"].image.url` | `content[type="image_url"]` (`role: "first_frame" \| "last_frame" \| "reference_image"`) | `array` | Nein | - | Bild-URLs oder `{url, role}`-Objekte (max. 10; 1 = Startframe, unterstützt `first_frame` / `last_frame` / `reference_image`, ≥ 2 reine URLs = Multi-Referenz). |
| `videos` | `parts[type="reference_video"].video.url` | `content[type="video_url"].video_url.url` | `array` | Nein | - | Referenzvideo-URLs (max. 5; je 2–30 s, gesamt ≤ 30 s). |
| `audios` | `parts[type="reference_audio"].audio.url` | `content[type="audio_url"].audio_url.url` | `array` | Nein | - | Referenzaudio-URLs (max. 5; gesamt ≤ 30 s). |
| `duration` | `duration` | `duration` | `integer` | Nein | `5` | Videolänge in Sekunden (Ganzzahl `4`–`30` oder `-1` adaptiv). |
| `ratio` | `aspectRatio` | `ratio` | `string` | Nein | `"16:9"` | Seitenverhältnis: `"21:9"`, `"16:9"`, `"4:3"`, `"1:1"`, `"3:4"`, `"9:16"` oder `"adaptive"` (nativ auch `w:h`). |
| `resolution` | `resolution` | `resolution` | `string` | Nein | `"1080p"` | Ausgabeauflösung (nur `"1080p"`, nach äquivalenter Pixelfläche skaliert, z. B. `21:9` ca. `2206×946`). |
| `generate_audio` | `generateAudio` | `generate_audio` | `boolean` | Nein | `true` | `true` Audio erzeugen / `false` stumm. |
| `enhance_prompt` | `enhancePrompt` | `enhance_prompt` | `boolean` | Nein | `false` | `true` Prompt-Verbesserung ein / `false` aus. |
| `seed` | `seed` | `seed` | `integer` | Nein | `-1` | Zufalls-Seed (`-1` zufällig oder `0`–`4294967295`). |
| - | - | `omni_reference_task_type` | `string` | Nein | - | Multimodaler Referenzmodus (Ark optional, z. B. `"auto"`). |
| `safety_identifier` | `safetyIdentifier` | `safety_identifier` | `string` | Nein | - | Endnutzer-Sicherheitskennung (1–64 druckbare ASCII-Zeichen ohne Leerzeichen, wird bei Abfrage unverändert zurückgegeben). |

---

## 4. Antwortbeispiel

```json
{
  "id": "task_01jxyz1234567890",
  "object": "video.generation",
  "status": "completed",
  "created": 1796378400,
  "data": [{ "url": "https://cdn.example.com/videos/magi2_output.mp4" }]
}
```
