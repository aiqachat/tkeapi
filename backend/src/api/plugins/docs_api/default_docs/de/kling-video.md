# Kling Videoerzeugung

OpenAI-kompatibel: `POST /v1/video/generations`. Native Pfade (3.0 / 4.0 / 4.5 / Omni): `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}` (siehe [Kling AI – Natives Protokoll]({{doc:kling-ai}})).

* **Einreichen**: `POST /v1/video/generations` oder native Routen `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}`
* **Abfragen**: Kompatible Routen `GET /v1/video/generations/{task_id}` oder `/v1/tasks/{task_id}`; native Route `GET /tasks?task_ids=${task_id}`

---

## 1. Codebeispiele zum Einreichen einer Videoerzeugungsaufgabe (POST)

* **HTTP Method**: `POST`
* **Anfragepfad**: `https://{{domain}}/v1/video/generations`
* **Authentifizierungs-Header**: `Authorization: Bearer sk-your_token`

### A. Klassisches Text-to-Video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Regnerische Nacht unter den Neonlichtern einer belebten Großstadt, ein Fußgänger mit Regenschirm geht langsam über nasse Straßen, realistischer Filmstil, geflecktes Licht- und Schattenspiel",
    "negative_prompt": "unscharfes Bild, niedrige Qualität, verzerrte Gliedmaßen, Wasserzeichen",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Klassisches Image-to-Video (Start- & Endframe-Steuerung)
Übergeben Sie 2 Bild-URLs: die erste als Startframe und die zweite als Endframe, um einen nahtlosen Übergang zwischen beiden zu erzeugen.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Sanfter Übergang von der lächelnden Person im ersten Bild zum überraschten Gesichtsausdruck im zweiten Bild, realistische und natürliche Bewegung",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### C. Mehrfachbild-Kompositionsreferenz (Exklusiv für Kling-v3-omni)
`kling-v3-omni` unterstützt Mehrfachbild-Referenzen. Verwenden Sie Objekte, um für jedes Bild eine `role` (wie `first_frame`, `reference_image`) anzugeben.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Erzeugen Sie eine sanfte Kamerakranfahrt unter Verwendung der weiblichen Hauptfigur aus Bild 1 und der Vintage-Café-Szene aus Bild 2",
    "images": [
      {
        "url": "https://example.com/character.png",
        "role": "first_frame"
      },
      {
        "url": "https://example.com/coffee_shop.png",
        "role": "reference_image"
      }
    ],
    "duration": 5
  }'
```

### D. Multimodale Generierung mit Bild- + Videoreferenz (Exklusiv für Kling-v3-omni)
Bilder und Videos können gleichzeitig als Referenz übergeben werden. Mit `role` (oder dem gleichwertigen `type`) lässt sich der Verwendungszweck jedes Bilds präzise festlegen.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Verwenden Sie die Person aus Bild 1 als Hauptfigur, ahmen Sie die Tai-Chi-Bewegungen aus Video 2 präzise nach, flüssige Bewegung, realistischer HD-Stil",
    "images": [
      {
        "url": "https://example.com/my_character.png",
        "role": "reference_image"
      }
    ],
    "videos": [
      "https://example.com/taichi_motion.mp4"
    ],
    "duration": 5
  }'
```

### E. Kling 4.5 (`kling-4.5`)
Unterstützt Text-to-Video, Start-/Endframe, `480p`-Entwurf und `1080p`-Hochskalierung (`4`–`45`s; keine Referenzbilder/-videos/-audio):

* **Text / Start- & Endframe (`1080p`; bei Text `images` weglassen; 1 Bild = Start, 2 = Start & Ende)**:
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "images": ["https://example.com/first.png", "https://example.com/last.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

* **`480p`-Entwurf & `1080p`-Hochskalierung** (`resolution: "480p"` setzt `draft: true` automatisch, explizites `draft: true` bleibt kompatibel; beim Hochskalieren `draft_id` oder `draft_task_id` mit Task-`id` oder `/tasks` `outputs[0].id` senden):
```bash
# 1) 480p-Entwurf erzeugen (resolution: "480p" genügt)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in",
    "resolution": "480p",
    "ratio": "16:9",
    "duration": 5
  }'

# 2) Entwurf (draft_id) auf 1080p hochskalieren (draft_task_id ebenfalls kompatibel)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "draft_id": "video_task_xyz789",
    "resolution": "1080p"
  }'
```

---

## 2. Aufgabenergebnisse per Polling abfragen (GET)

* **Anfragepfad**: `/v1/video/generations/{task_id}` oder `/v1/tasks/{task_id}`
* **Aufrufbeispiel**:
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Vollständiges Parameterverzeichnis

| OpenAI-kompatibler Parameter | Typ | Erforderlich | Standard | Beschreibung & Einschränkungen |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Ja** | - | Modellname für Videoerzeugung, z. B. `kling-v3-omni`, `kling-4.5`. |
| `prompt` | `string` | **Ja** | - | Bewegungsbeschreibung der Szene, maximal 2.000 Zeichen. |
| `negative_prompt` | `string` | Nein | - | Negativer Prompt zum Ausschließen unerwünschter Bildelemente oder Qualitätsfehler. |
| `images` / `image_urls` | `array` | Nein | - | Array von Bild-URLs oder `{url, role/type}`-Objekten (1 = Start, 2 = Start & Ende). v3 unterstützt `first_frame` / `middle_frame` / `last_frame` / `refer_image`; `kling-4.5` nur Start/Ende (keine Referenzbilder). |
| `videos` | `array` | Nein | - | **(Exklusiv für v3-omni)** Array von Videoreferenz-URLs oder -Objekten. |
| `resolution` | `string` | Nein | `"720p"` | Auflösung: v3 `"720p"`, `"1080p"`, `"4k"`; `kling-4.5` final `"1080p"`, `"480p"` aktiviert automatisch Entwurfsmodus. |
| `ratio` | `string` | Nein | `"16:9"` | Seitenverhältnis: `"16:9"`, `"9:16"`, `"1:1"` (`kling-4.5` zusätzlich `"21:9"`, `"4:3"`, `"3:4"`). |
| `duration` | `integer` | Nein | `5` | Dauer (ganze Sekunden: `3`–`15` bei v3, `4`–`45` bei `kling-4.5`). |
| `draft` | `boolean` | Nein | `false` | **(kling-4.5 optional)** Bei `480p` automatisch aktiv, explizites `true` bleibt kompatibel; beim Hochskalieren weglassen. |
| `draft_id` / `draft_task_id` | `string` | Nein | - | **(kling-4.5)** Entwurfs-ID für `1080p`-Hochskalierung (`draft_id` offiziell, `draft_task_id` kompatibel; Task-`id` oder `/tasks` `outputs[0].id`; `duration`, `ratio`, `draft`, `generate_audio` weglassen). |
| `generate_audio` | `boolean` | Nein | `false` | `true` passende Soundeffekte erzeugen / `false` stumm. |
| `camera_control` | `object` | Nein | - | Kamerasteuerung. Kann `pan`, `tilt`, `zoom`, `roll` usw. enthalten. |

---

## 4. Antwortbeispiele (200 OK)

* **Antwort beim Einreichen der Aufgabe**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Antwort der Ergebnisabfrage (Abgeschlossen)**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```
