# API für Videogenerierung

OpenAI-kompatibler asynchroner Video-Endpunkt `/v1/video/generations`. Die meisten Videomodelle arbeiten asynchron: zuerst **Aufgabe einreichen**, dann **Ergebnisse abfragen (Polling)**.

### 1. Video-Aufgabe einreichen
* **Pfad**: `/v1/video/generations`
* **Anfragemethode**: `POST`

#### Kernparameter
| Parameter | Typ | Erforderlich | Beschreibung |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Ja | Name des Videogenerierungs-Modells, z. B. `doubao-seedance-2-5`, `kling-v3-omni`, `happywan-prime`, `pixverse-v7-jm`, `wan3.0-video` (Alibaba Bailian) |
| `prompt` | `string` | Ja | Prompt-Text zur Beschreibung von Videobewegung und Bildinhalt |
| `negative_prompt` | `string` | Nein | Negativ-Prompt zum Ausschließen unerwünschter Bildelemente |
| `images` / `image_urls` | `array` | Nein | Array von Referenzbild-Objekten/-URLs (`image_urls` verhält sich identisch zu `images`). Unterstützt HTTP-URLs oder Base64. 1 Bild dient üblicherweise als Startbild, 2 Bilder legen Start- und Endbild fest, 3 oder mehr dienen als Multi-Bild-Referenz (Kling/Volcengine usw.) |
| `videos` | `array` | Nein | Array von Referenzvideo-URLs für Video-to-Video-Generierung oder Bewegungssteuerung (z. B. Kling Omni Videoreferenz / Bytefor Videoreferenz) |
| `audios` | `array` | Nein | Array von Referenzaudio-URLs für Begleitmusik oder Audioreferenz (z. B. Volcengine Ark / Bytefor usw.) |
| `files` | `array` | Nein | Referenzdatei-URLs (Wan usw.; Standardrolle `file`) |
| `links` | `array` | Nein | Referenz-Webseiten-URLs (Wan usw.; Standardrolle `link`) |
| `resolution` | `string` | Nein | Auflösungsstufe: `480p` / `720p` / `1080p` / `2k` / `4k` (automatische Anbieteranpassung) |
| `ratio` | `string` | Nein | Seitenverhältnis: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` / `21:9` / `adaptive` (adaptiv; bei Seedance 2.5 für Startbild/Bearbeitung/Verlängerung `adaptive` erforderlich) |
| `duration` | `integer` | Nein | Dauer (ganze Sekunden, z. B. `5`, `10`; Seedance 2.5 unterstützt `4`–`30` oder `-1` automatisch, 2.0: `4`–`15` oder `-1`) |
| `generate_audio` | `boolean` | Nein | `true` Soundeffekte/Ton erzeugen / `false` stumm (ohne Angabe Modellstandard) |
| `watermark` | `boolean` | Nein | `true` mit Wasserzeichen / `false` ohne Wasserzeichen (Standard `false`; wirksam bei Volcengine/Bailian/Kling/MiniMax) |
| `web_search` | `boolean` | Nein | `true` Websuche ein / `false` aus (Standard `false`; wirksam bei Volcengine usw.) |
| `seed` | `integer` | Nein | Ganzzahliger Zufalls-Seed (z. B. `12345`, gleicher Wert reproduzierbar; `-1` oder ohne Angabe = zufällig) |

> Details zu Alibaba Wan Video (`wan3.0-video`) sowie `files`/`links` finden Sie unter **„Wan-Videogenerierung“**; zu **[HappyWan]({{doc:happywan-video}})** (`happywan` / `happywan-prime`) unter **„HappyWan-Video“**; zu **[PixVerse V7]({{doc:pixverse-video}})** (`pixverse-v7-jm`) unter **„PixVerse-Video“**.

#### Beispiel für Aufgabeneinreichung
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedance-2-5-260628",
    "prompt": "Ein klassisches europäisches Portal öffnet sich und gibt den Blick frei auf ein fantastisches Schloss über einem Wolkenmeer, Luftaufnahme, 4K-Detailgrad",
    "resolution": "1080p",
    "duration": 5
  }'
```

#### Antwort bei Einreichung (Task-ID abrufen)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

### 2. Ergebnis per Polling abfragen
* **Pfad**: `/v1/video/generations/{task_id}` oder `/v1/tasks/{task_id}`
* **Anfragemethode**: `GET`

#### Beispiel für Abfrageantwort (Generierung erfolgreich)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```

### 3. Video-Aufgabe abbrechen
* **Pfad**: `/v1/video/generations/{task_id}` oder `/v1/tasks/{task_id}`
* **Anfragemethode**: `DELETE`
* **Beschreibung**: Bricht eine noch nicht abgeschlossene Aufgabe ab. Für ComfyUI dieser Plattform gilt: Die eingefrorene Vorabbuchung wird erst erstattet, nachdem der Node bestätigt hat, dass die Ausführung gestoppt wurde und noch kein Video ausgegeben wurde; war die Generierung bereits erfolgreich, schlägt der Abbruch fehl und die Gebühr wird regulär berechnet. Für Volcengine Ark verwenden Sie bitte das native `DELETE /api/v3/contents/generations/tasks/{task_id}`

```bash
curl -X DELETE https://{{domain}}/v1/video/generations/video_task_abc123xyz789 \
  -H "Authorization: Bearer sk-your_token"
```

### 4. Festlegung des Bildtyps bei multimodalen Bildern (images)
Bei „Image-to-Video“ oder „Multi-Bild-Referenzvideo“ bietet das Gateway eine äußerst flexible, OpenAI-kompatible multimodale Schnittstelle. Sie können ein oder mehrere Bilder über den Parameter `images` (oder `image_urls`) übergeben und die Rolle jedes Bildes bei der Videogenerierung (z. B. Startbild, Endbild, Referenzbild) auf zwei Arten festlegen:

#### ① Intelligente Erkennung über die Bildanzahl (Minimalmodus)
Wenn Sie lediglich eine **Liste reiner Bild-URL-Strings** übergeben, leitet das Gateway den Typ automatisch anhand der Anzahl der übergebenen Bilder ab:
* **1 Bild übergeben**: Das System erkennt es automatisch als **Video-Startbild (First Frame / Start Frame)**.
* **Genau 2 Bilder übergeben**: Das erste Bild wird automatisch als **Startbild** und das zweite Bild automatisch als **Endbild (Last Frame / End Frame)** erkannt.
* **3 oder mehr Bilder übergeben**: Alle Bilder werden automatisch als **Multi-Bild-Referenzbilder (Reference Image)** erkannt.

*Aufrufbeispiel:*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "Fließender Übergang vom ersten Bild zur historischen chinesischen Szene im zweiten Bild",
  "images": [
    "https://example.com/first_frame.png",
    "https://example.com/last_frame.png"
  ]
}
```

#### ② Explizite Rollendeklaration (Erweiterter Modus)
Wenn Sie die Rolle jedes Bildes exakt steuern oder ein einzelnes Bild als Endbild bzw. Referenzbild festlegen möchten, übergeben Sie die Array-Elemente als **Objekte mit dem Feld `role` (oder `type`)**:
* **Startbild**: `"role": "first_frame"` oder `"role": "first"`
* **Zwischenbild**: `"role": "middle_frame"` (Multi-Keyframe-Generierungsmodus, z. B. Kling 4.0)
* **Endbild**: `"role": "last_frame"`, `"role": "last"` oder `"role": "tail"` (bevorzugt `"last_frame"`)
* **Referenzbild**: `"role": "refer_image"` oder `"role": "reference_image"`

*Aufrufbeispiel:*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "Ein rennender Husky",
  "images": [
    {
      "url": "https://example.com/dog_reference.png",
      "role": "reference_image"
    }
  ]
}
```
Übergeben Sie die Parameter einfach gemäß den obigen Rollenkonventionen.