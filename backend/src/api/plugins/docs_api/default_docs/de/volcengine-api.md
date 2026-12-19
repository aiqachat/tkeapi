# Leitfaden für die native Volcengine-(Ark-)API

Wenn Ihr Client bereits Anfragepfade von Volcengine (Ark) verwendet, richten Sie die Base-URL einfach auf diese Plattform und nutzen Sie Ihren Plattform-API-Key – eine Umschreibung in das OpenAI-Format ist nicht nötig.

### 1. Nativer Chat & Dialog (Chat & Responses)
* **Chat-Endpunkt**: `/api/v3/chat/completions`
* **Nativer Responses-Endpunkt**: `/api/v3/responses`
* **Anfragemethode**: `POST`

Unterstützt Request-Payloads von Volcengine (Ark). Parameterspezifikationen finden Sie in der [offiziellen Volcengine-(Ark-)Dokumentation](https://www.volcengine.com/docs/82379/1298454). [Chat- & Responses-API](https://www.volcengine.com/docs/82379/1298454)

### 2. Native Bildgenerierungs-API (Image Generations)
* **Endpunkt**: `/api/v3/images/generations`
* **Anfragemethode**: `POST`

Empfohlen wird die schnelle Edition `doubao-seedream-5-0-flash-260915` oder die präzise Edition `doubao-seedream-5-0-pro-260628` (beide unterstützen hochpräzise Einzelbilder, Ebenenaufteilung `layer_decomposition` und Alpha-Kanal `background`). **Hinweis: Sowohl Flash als auch Pro unterstützen nur Einzelbilder; Serienbilder und `sequential_image_generation` werden streng nicht unterstützt (Angabe führt zu Fehlern)**; für Serienbilder verwenden Sie bitte `doubao-seedream-5-0-260128`. Szenario-Bodys finden Sie im Artikel „doubao-seedream-Bildgenerierung“. [Bildgenerierungs-API](https://www.volcengine.com/docs/82379/1541523)

### 3. Native Videogenerierungs-Aufgaben (Video Studio)
* **Aufgabe einreichen**: `/api/v3/contents/generations/tasks` (`POST`)
* **Aufgabenstatus abfragen**: `/api/v3/contents/generations/tasks/{task_id}` (`GET`)
* **Aufgabe abbrechen/löschen**: `/api/v3/contents/generations/tasks/{task_id}` (`DELETE`)
* **Aufgabenhistorie auflisten**: `/api/v3/contents/generations/tasks` (`GET`)

Empfohlen: `doubao-seedance-2-5`. `role` in `content`: `first_frame` / `last_frame` / `reference_image` / `reference_video` / `reference_audio`. [Video-Generierungs-API](https://www.volcengine.com/docs/82379/1520757)

2.5: Dauer `4`–`30` oder `-1`; für omnimodal `omni_reference_task_type` (`auto`/`edit`/`extend`) setzen; `output_format` ist `mp4`/`mov`. Bearbeitung erfordert `ratio=adaptive` und `duration=-1`; Startbild/Verlängerung erfordern `ratio=adaptive`. Szenario-Bodys stehen im Artikel „Seedance-Videogenerierung“, 2.0 und ältere Modelle am Ende jenes Artikels.

```json
{
  "model": "doubao-seedance-2-5",
  "content": [
    {"type": "text", "text": "Die Figur aus dem Referenzbild geht eine Straße nach dem Regen entlang"},
    {"type": "image_url", "image_url": {"url": "https://example.com/ref.png"}, "role": "reference_image"}
  ],
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```

### 4. Sprachsynthese & Audio-Generierung (TTS & Audio)
* **Audio Gen 1.5 (Sync)**: `/api/v3/contents/generations` (`POST`) — `doubao-seed-audio-1-5-261128` (Bearer); Text-zu-Audio, Audio/Bild/Video-Referenz, Stem-Trennung (`separate_audio`), 30-Sprachen-Dubbing (`dubbing_video`); Abrechnung/Min über `usage.duration_ms` in 4 Stufen (0 bei Fehler).
* **TTS 3.0 (JSONL-Stream)**: `/api/v3/text-to-speech/{voice_id}/streaming` (`POST`) — `doubao-seed-tts-3.0` (`X-Api-Key` / Bearer); 3.0-Stimme im Pfad, `instructions` & Zeitstempel; Zeichenabrechnung (Han=2, sonst=1).
* **TTS 2.0 (SSE / Chunked)**: `/api/v3/tts/unidirectional/sse` · `/api/v3/tts/unidirectional` (`POST`) — `X-Api-Key`-Auth, Modell via `X-Api-Resource-Id` oder `model`; Base64-JSON-Frames.
* **Audio Gen 1.0 (Sync)**: `/api/v3/tts/create` (`POST`) — `seed-audio-1.0` (`X-Api-Key` / Bearer); `references` der Reihe nach als `@音频1`–`@音频3` zitieren, Bild und Audio schließen sich aus; Abrechnung nach `original_duration` Sek.

> [!TIP]
> Für binäres Audio `/v1/audio/speech` nutzen; vollständige `curl`-Beispiele, Parameter & `@音频N`-Regeln siehe **[Doubao Audio & TTS]({{doc:volc-audio}})**.

### 5. Multimodale Embeddings-API (Multimodal Embeddings)
* **Endpunkt**: `/api/v3/embeddings/multimodal` (`POST`)

Vollständig kompatibel mit der nativen Request-Payload von Volcengine (Ark) für die Extraktion multimodaler Bild-Text-Merkmalsvektoren; das Gateway rechnet die multimodale Token-Verteilung (Text-Tokens und Bild-Tokens) präzise getrennt ab.

### 6. Native 3D-Generierungsaufgaben (3D Generation)
* **Senden / Abfragen / Abbrechen**: Die nativen Endpunkte `/api/v3/contents/generations/tasks` (`POST`) und `/api/v3/contents/generations/tasks/{task_id}` (`GET`/`DELETE`) routen automatisch nach Modelltyp; OpenAI-kompatible Endpunkte sind `/v1/3d/generations` und `/v1/3d/generations/{task_id}`.
* **Unterstützte Modelle**: `doubao-seed3d-2-0-260328` (Einzelbild zu 3D), `hyper3d-gen2-260112` (Text / Bild zu 3D), `hitem3d-2-0-251223` (Bild / Multi-View zu 3D).
* **Wichtige Parameter**: `file_format` (`glb` / `obj` / `usd` / `usdz`), `subdivision_level` (`low` / `medium` / `high`), `seed`, `callback_url`; die Ausgabe wird in `content.file_url` zurückgegeben und über `usage.completion_tokens` abgerechnet.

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
> OpenAI-kompatible Spezifikation siehe **[3D-Generierung]({{doc:3d}})**; Beispiele und vollständiges Parameter-Wörterbuch für Seed3D / Hyper3D / Hitem3D siehe **[Volcengine-3D]({{doc:volc-3d}})**.
