# Vidu-Videogenerierung

Das Flaggschiff-Videomodell `viduq4-preview` von Vidu ist auf hochauflösendes **Image-to-Video (Startbild-gesteuert) sowie Multi-Motiv-/Audio-Referenz-Videogenerierung (reference2video)** spezialisiert.

Beide Protokollpfade werden von der Plattform vollständig unterstützt:
* **OpenAI-kompatibles Protokoll**: Einreichen über `POST /v1/video/generations`, Abfragen über `GET /v1/video/generations/{task_id}`;
* **Offizielles natives Vidu-Protokoll**: Einreichen über `POST /ent/v2/img2video` bzw. `POST /ent/v2/reference2video`, Abfragen über `GET /ent/v2/tasks/{id}/creations`.

> [!NOTE]
> **Grenzen der Modellfähigkeiten**:
> `viduq4-preview` ist auf hochwertige Bild-zu-Video- und Motiv-Referenz-Generierung spezialisiert und **unterstützt weder reines Text-to-Video (text2video) noch Start-/Endbild-Generierung (start-end2video)**.
> * Beim Einreichen einer Anfrage muss mindestens 1 Referenzbild-URL in `images` angegeben werden;
> * Wenn Sie reines Text-to-Video oder Übergänge zwischen Start- und Endbild benötigen, wählen Sie bitte ein Vidu-Modell mit entsprechender Unterstützung (z. B. `viduq2`) und rufen Sie den zugehörigen Endpunkt auf (`POST /ent/v2/text2video` oder `POST /ent/v2/start-end2video`).

---

## 1. Codebeispiele zum Einreichen einer Videoerzeugungsaufgabe (POST)

* **HTTP Method**: `POST`
* **Authorization-Header**: `Authorization: Bearer sk-your_token_here`
* **Content-Type**: `application/json`

### A. Klassisches Image-to-Video (Startbild-gesteuert)
Übergeben Sie 1 Bild als Startbild des Videos; das Modell erzeugt anhand des Text-Prompts natürliche, realistische Bewegungen und Kamerafahrten.

**OpenAI-kompatibler Aufruf:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Das Mädchen im Bild dreht den Kopf und lächelt, eine Brise weht durch ihr Haar, Baumschatten wiegen sich sanft, filmische Lichtstimmung, natürliche und realistische Bewegungen",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5,
    "generate_audio": true
  }'
```

**Aufruf über offiziellen nativen Vidu-Endpunkt:**
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Das Mädchen im Bild dreht den Kopf und lächelt, eine Brise weht durch ihr Haar, Baumschatten wiegen sich sanft, filmische Lichtstimmung, natürliche und realistische Bewegungen",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "duration": 5,
    "audio": true
  }'
```

### B. Multi-Motiv-Referenz- & Audio-gestützte Videogenerierung (reference2video)
Übergeben Sie ein oder mehrere Motiv-/Charakter-Referenzbilder sowie optional Referenzaudio-URLs über `audios` (OpenAI-kompatibel) oder `sounds` (Vidu nativ), um Bewegungen und Klangatmosphäre zu steuern.

**OpenAI-kompatibler Aufruf:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Mit der Hauptfigur aus Bild 1: Schwerttanz in einem historischen Bambuswald, präzise und anmutige Bewegungen im Takt der Hintergrundmusik",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "audios": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p"
  }'
```

**Aufruf über offiziellen nativen Vidu-Endpunkt:**
```bash
curl -X POST https://{{domain}}/ent/v2/reference2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Mit der Hauptfigur aus Bild 1: Schwerttanz in einem historischen Bambuswald, präzise und anmutige Bewegungen im Takt der Hintergrundmusik",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "sounds": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p",
    "off_peak": true
  }'
```

---

## 2. Aufgabenergebnisse per Polling abfragen (GET)

* **Offizieller nativer Abfrage-Endpunkt**: `/ent/v2/tasks/{id}/creations`
* **OpenAI-kompatibler Abfrage-Endpunkt**: `/v1/video/generations/{task_id}` oder `/v1/tasks/{task_id}`

### Aufrufbeispiel
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Vollständiges Parameterverzeichnis

| OpenAI-kompatibler Parameter | Offizieller nativer Vidu-Parameter | Typ | Erforderlich | Standardwert | Beschreibung & Einschränkungen |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `string` | **Ja** | - | Name des Videogenerierungs-Modells, z. B. `viduq4-preview`. |
| `images` / `image_urls` | `images` | `array` | **Ja** | - | Array von Referenzbild-URLs. 1 Bild für das Startbild (`img2video`); 1 bis mehrere Bilder für Motivreferenzen (`reference2video`). (Hinweis: `viduq4-preview` unterstützt keine Start-/Endbilder). |
| `prompt` | `prompt` | `string` | Nein | - | Textbeschreibung von Bildbewegung und Kameraführung. |
| `audios` | `sounds` | `array` | Nein | - | Array von Referenzaudio-URLs (exklusive Funktion von `reference2video`). |
| `resolution` | `resolution` | `string` | Nein | `"540p"` | Videoauflösung, wählbar: `"540p"`, `"720p"`, `"1080p"`. |
| `ratio` | `aspect_ratio` | `string` | Nein | `"16:9"` | Videoseitenverhältnis, wählbar: `"16:9"`, `"9:16"`, `"1:1"`. |
| `duration` | `duration` | `integer` | Nein | `5` | Generierungsdauer (Sekunden), unterstützt 3, 5, 8 usw. |
| `generate_audio` | `audio` | `boolean` | Nein | `false` | `true` Soundeffekte und Musik erzeugen / `false` stumm. |
| - | `off_peak` | `boolean` | Nein | `false` | `true` Nebenzeiten-Generierung (günstiger) / `false` normale Priorität. |
| `seed` | `seed` | `integer` | Nein | - | Ganzzahliger Zufalls-Seed (`0` oder ohne Angabe = zufällig, gleicher Wert reproduzierbar). |

---

## 4. Antwortbeispiele (200 OK)

* **Offizielle native Antwort bei Aufgabeneinreichung (POST)**:
```json
{
  "task_id": "1250000000-vidu999",
  "type": "img2video",
  "state": "created",
  "model": "viduq4-preview",
  "prompt": "Das Mädchen im Bild dreht den Kopf und lächelt...",
  "duration": 5,
  "created_at": "2026-10-12T11:24:00.000Z"
}
```

* **Offizielle native Abfrageantwort (abgeschlossen) (GET)**:
```json
{
  "id": "1250000000-vidu999",
  "type": "img2video",
  "state": "success",
  "err_code": "",
  "err_msg": "",
  "creations": [
    {
      "id": "1250000000-vidu999_0",
      "url": "https://example.com/output/vidu_video.mp4",
      "cover_url": "https://example.com/output/vidu_cover.jpg"
    }
  ]
}
```
