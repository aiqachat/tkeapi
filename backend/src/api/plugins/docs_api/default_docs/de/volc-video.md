# Seedance-Videogenerierung

OpenAI-kompatibel: `POST /v1/video/generations`. Nativer Pfad: `/api/v3/contents/generations/tasks`. [Video-Generierungs-API](https://www.volcengine.com/docs/82379/1520757)

## Funktionsübersicht

| Funktionsdimension | Unterpunkt | Seedance 2.5 | Seedance 2.0 | Seedance 2.0 fast | Seedance 2.0 mini |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Model ID** | — | `doubao-seedance-2-5-260628` | `doubao-seedance-2-0-260128` | `doubao-seedance-2-0-fast-260128` | `doubao-seedance-2-0-mini-260615` |
| **Text-to-Video** | — | ✓ | ✓ | ✓ | ✓ |
| **Startbild-to-Video** | — | ✓ | ✓ | ✓ | ✓ |
| **Start-/Endbild-to-Video** | — | ✓ | ✓ | ✓ | ✓ |
| **Omnimodale Referenz** | Bildreferenz | ✓ | ✓ | ✓ | ✓ |
| **Omnimodale Referenz** | Videoreferenz | ✓ | ✓ | ✓ | ✓ |
| **Omnimodale Referenz** | Audioreferenz | ✓ | ✗ (Kombination mit Bild/Video erforderlich) | ✗ (Kombination mit Bild/Video erforderlich) | ✗ (Kombination mit Bild/Video erforderlich) |
| **Omnimodale Referenz** | Kombinierte Referenz (Bild+Audio / Bild+Video / Video+Audio / Bild+Video+Audio) | ✓ | ✓ | ✓ | ✓ |
| **Videobearbeitung** | — | ✓ | ✓ | ✓ | ✓ |
| **Videoverlängerung** | — | ✓ | ✓ | ✓ | ✓ |
| **Videogenerierung mit Ton** | — | ✓ | ✓ | ✓ | ✓ |
| **Max. Anzahl Referenzmaterialien** | — | 50 (30 Bilder + 10 Videos + 10 Audios) | 15 (9 Bilder + 3 Videos + 3 Audios) | 15 (9 Bilder + 3 Videos + 3 Audios) | 15 (9 Bilder + 3 Videos + 3 Audios) |
| **Websuche-Tool** | — | ✓ | ✓ | ✓ | ✓ |
| **Entwurfsmodus (Draft Mode)** | — | ✓ | ✗ | ✗ | ✗ |
| **Endbild zurückgeben** | — | ✓ | ✓ | ✓ | ✓ |
| **Ausgabevideo-Spezifikationen** | Ausgabeauflösung | 480p (8-Bit), 720p (8-Bit), 1080p (10-Bit) | 480p (8-Bit), 720p (8-Bit), 1080p (8-Bit), 4k (10-Bit) | 480p (8-Bit), 720p (8-Bit) | 480p (8-Bit), 720p (8-Bit) |
| **Ausgabevideo-Spezifikationen** | Ausgabe-Seitenverhältnis | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive |
| **Ausgabevideo-Spezifikationen** | Ausgabedauer | 4~30 s; -1 (Modell wählt automatisch optimale Dauer im gültigen Bereich) | 4~15 s; -1 (Modell wählt automatisch optimale Dauer im gültigen Bereich) | 4~15 s; -1 (Modell wählt automatisch optimale Dauer im gültigen Bereich) | 4~15 s; -1 (Modell wählt automatisch optimale Dauer im gültigen Bereich) |
| **Ausgabevideo-Spezifikationen** | Ausgabe-Videoformat | mp4, mov | mp4 | mp4 | mp4 |
| **Offline-Inferenz** | — | ✗ | ✗ | ✗ | ✗ |

## Szenarien & Anfragebeispiele

Dauer `4`–`30` oder `-1`, Auflösung `480p`/`720p`/`1080p`, max. 50 Referenzen (30 Bilder + 10 Videos + 10 Audios).

| Szenario | Body | 2.5-Einschränkungen |
| :--- | :--- | :--- |
| Text-to-Video | Nur `prompt` | Keine |
| Startbild / Start- & Endbild | `images`: `first_frame` / `last_frame` | `ratio=adaptive` |
| Referenz-Generierung | `reference_*` + `omni_reference_task_type=auto` | Referenzvideos empfohlen: 4–30 Sekunden |
| Bearbeitung | `reference_video` + `omni_reference_task_type=edit` | `ratio=adaptive`, `duration=-1` |
| Verlängerung | `reference_video` + `omni_reference_task_type=extend` | `ratio=adaptive`; Dauer 4–30 oder `-1` |
| Entwurfsvorschau (Draft) | `draft=true` | Unterstützt nur `480p` (automatischer Fallback bei Auslassung), Abrechnung wie reguläres 480p, 7 Tage gültig |
| Entwurf in finales Video umwandeln | `draft_task_id` + `resolution` | Übernimmt automatisch Prompt und Assets des Entwurfs; Zielauflösung für finales Video angeben |

```http
POST https://{{domain}}/v1/video/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### Text-to-Video
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Ein Kätzchen im roten Mantel fängt Schneeflocken im Schnee, filmische Makroaufnahme",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```
`duration` kann auf `30` oder `-1` (automatische Modellwahl) gesetzt werden.

### Image-to-Video (Startbild / Start- & Endbild)
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Die Szene geht von Sonnenaufgang in ein Gewitter über, ein Mädchen sagt zur Kamera Bitte lächeln, kreisende Kamerafahrt",
  "images": [
    {"url": "https://example.com/first.png", "role": "first_frame"},
    {"url": "https://example.com/last.png", "role": "last_frame"}
  ],
  "ratio": "adaptive",
  "duration": 5,
  "generate_audio": true
}
```
Wenn Sie nur das Startbild benötigen, lassen Sie den Eintrag `last_frame` weg. Zwei reine URLs werden ebenfalls als Start-/Endbild interpretiert.

### Referenz-Generierung
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Figur entspricht dem Referenzbild, Bewegungen folgen dem Referenzvideo, Rhythmus passt zum Referenzaudio",
  "images": [{"url": "https://example.com/char.png", "role": "reference_image"}],
  "videos": [{"url": "https://example.com/motion.mp4", "role": "reference_video"}],
  "audios": [{"url": "https://example.com/bgm.mp3", "role": "reference_audio"}],
  "ratio": "16:9",
  "duration": 12,
  "generate_audio": true,
  "omni_reference_task_type": "auto"
}
```
Sie können nur Bilder, nur Videos oder nur Audio übergeben (2.5). `role` und `type` sind gleichwertig.

### Videobearbeitung
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Den Mantel rot färben, Bildaufbau und Kameraführung unverändert lassen",
  "videos": [{"url": "https://example.com/edit.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": -1,
  "generate_audio": true,
  "omni_reference_task_type": "edit",
  "output_format": "mov"
}
```

### Videoverlängerung
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Die Geschichte fortsetzen, die Person geht weiter die Straße entlang",
  "videos": [{"url": "https://example.com/clip.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": 11,
  "generate_audio": true,
  "omni_reference_task_type": "extend",
  "output_format": "mov"
}
```

### Entwurfsvorschau & finales Rendering (Draft Mode)

Seedance 2.5 unterstützt einen zweistufigen Entwurfsmodus: zunächst kostengünstig einen 480p-Vorschauentwurf generieren und bei Zufriedenheit ein hochauflösendes finales Video rendern.

#### Phase 1: 480p-Vorschauentwurf generieren
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Ein Kätzchen im roten Mantel fängt Schneeflocken im Schnee, filmische Makroaufnahme",
  "draft": true
}
```
> **Hinweis**: Bei gesetztem `"draft": true` ist keine Angabe einer Auflösung erforderlich; das System übermittelt standardmäßig mit `480p` und rechnet zum regulären 480p-Videotarif ab. Nach erfolgreicher Einreichung erhalten Sie eine Entwurfs-Aufgaben-ID, die **7 Tage** gültig ist.

#### Phase 2: HD-Finalvideo auf Basis des Entwurfs generieren
```json
{
  "model": "doubao-seedance-2-5",
  "draft_task_id": "cgt-xxxxxxxx",
  "resolution": "1080p"
}
```
> **Hinweis**: Übergeben Sie `draft_task_id` (eine maximal 7 Tage alte Entwurfs-Aufgaben-ID) und die gewünschte Zielauflösung (z. B. `720p` / `1080p`). Das Modell übernimmt automatisch Prompt, Referenzmaterialien, Seitenverhältnis und Seed des ursprünglichen Entwurfs ohne erneute Parameterübergabe.

`omni_reference_task_type`: `auto` (anhand des Prompts erkannt; meldet asynchron einen Fehler, wenn Einschränkungen verletzt werden) / `edit` / `extend` (Vorabprüfung bei Einreichung). Der Prompt muss zum Typ passen (edit: ändern/ersetzen/hinzufügen/entfernen; extend: verlängern/fortsetzen/weiterführen).

`output_format`: `mp4` (Standard, gute Kompatibilität) / `mov` (empfohlen für Bearbeitung, Verlängerung und spätere Farbkorrektur).

Häufige optionale Parameter: `web_search`, `watermark`, `return_last_frame`, `seed`. Ist bereits ein offizielles `content`-Array vorhanden, wird die gesamte Payload direkt durchgereicht – stapeln Sie keine `prompt`/`images`-Felder darüber.

### Antwort (OpenAI-kompatibel)

`POST /v1/video/generations` gibt sofort eine Aufgaben-ID zurück:

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "pending",
  "created": 1719441600
}
```

`GET /v1/video/generations/{id}` nach Abschluss:

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "completed",
  "created": 1719441600,
  "data": [{ "url": "https://example.com/output/seedance.mp4" }],
  "usage": {
    "prompt_tokens": 128,
    "completion_tokens": 256,
    "total_tokens": 384
  }
}
```

Das fertige Video befindet sich unter `data[0].url`. `usage` gibt den OpenAI-Token-Verbrauch an bzw. `0`, falls vom Upstream nicht geliefert. Bei Fehlschlag ist `status` gleich `failed` inklusive `error`.

## Vollständige Parameterreferenz

| Parameter | Typ | Erforderlich | Beschreibung |
| :--- | :--- | :--- | :--- |
| `model` | string | Ja | Empfohlen: `doubao-seedance-2-5` |
| `prompt` | string | Ja | Szenen- / Bearbeitungs- / Verlängerungsabsicht |
| `images` / `image_urls` | array | Nein | URL oder `{url, role}`: `first_frame` / `last_frame` / `reference_image` |
| `videos` | array | Nein | `{url, role: "reference_video"}` |
| `audios` | array | Nein | `{url, role: "reference_audio"}`; 2.5 unterstützt reines Audio |
| `resolution` | string | Nein | 2.5: `480p` / `720p` / `1080p` |
| `ratio` | string | Nein | `21:9` `16:9` `4:3` `1:1` `3:4` `9:16` `adaptive` |
| `duration` | integer | Nein | 2.5: `4`–`30` oder `-1` (automatische Modellwahl) |
| `omni_reference_task_type` | string | Nein | Multimodaler Aufgabentyp: `auto` / `edit` / `extend`. `edit`/`extend` werden bei Einreichung geprüft; `auto` schlägt bei Regelverstoß asynchron fehl |
| `output_format` | string | Nein | `mp4` (Standard) / `mov` (empfohlen für Bearbeitung & Verlängerung) |
| `generate_audio` | boolean | Nein | `true` Tonspur erzeugen (Standard) / `false` stumm |
| `watermark` | boolean | Nein | `true` mit Wasserzeichen / `false` ohne Wasserzeichen (Standard) |
| `return_last_frame` | boolean | Nein | `true` Endbild-Link zurückgeben / `false` nicht zurückgeben (Standard) |
| `web_search` | boolean | Nein | `true` Websuche ein / `false` aus (Standard) |
| `seed` | integer | Nein | Ganzzahliger Zufalls-Seed (`-1` oder ohne Angabe = zufällig) |
| `camera_fixed` | boolean | Nein | `true` Kamera fixiert / `false` freie Kameraführung (Standard) |
| `content` | array | Nein | Offizielles multimodales Array; wird bei Angabe direkt durchgereicht |
| `draft` | boolean | Nein | `true` 480p-Entwurfsvorschau / `false` reguläres finales Video (Standard) |
| `draft_task_id` | string | Nein | ID der referenzierten Entwurfsaufgabe bei Umwandlung in ein finales Video (7 Tage gültig) |

`role` und `type` sind gleichwertig.

---

## 2.0 und älter

`doubao-seedance-2-0` (sowie fast/mini): Ersetzen Sie `model` in den obigen Beispielen durch die entsprechende ID. Die Dauer beträgt `4`–`15` oder `-1`; die Auflösung erreicht bis zu `4k` (außer fast/mini); der Startbildmodus erzwingt kein `adaptive`; maximal 15 Referenzen (9 Bilder + 3 Videos + 3 Audios), reines Audio wird nicht unterstützt.

```json
{
  "model": "doubao-seedance-2-0",
  "prompt": "Ein Kätzchen im roten Mantel fängt Schneeflocken im Schnee, filmische Makroaufnahme",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 5,
  "generate_audio": true
}
```
