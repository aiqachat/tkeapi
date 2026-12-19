# Leitfaden für das offizielle native Vidu-Protokoll

Wenn Ihr Client bereits das offizielle Vidu-SDK oder native Request-Payloads verwendet, können Sie die Base-URL direkt auf diese Plattform umstellen und nahtlos die nativen Pfade und Felder von Vidu nutzen. [Vidu-Entwicklerdokumentation](https://platform.vidu.cn/docs)

### 1. Endpunkte für Videomodelle (Offiziell nativ)
* **Text-to-Video**: `POST /ent/v2/text2video` (erfordert ein Modell mit Text-to-Video-Unterstützung, z. B. `viduq2`)
* **Image-to-Video**: `POST /ent/v2/img2video` (unterstützt von `viduq4-preview`, `viduq2` usw.)
* **Start-/Endbild-to-Video (Start-End-to-Video)**: `POST /ent/v2/start-end2video` (erfordert ein Modell mit Start-/Endbild-Unterstützung, z. B. `viduq2`)
* **Referenz-to-Video (Reference-to-Video)**: `POST /ent/v2/reference2video` (unterstützt von Multi-Referenz-Modellen wie `viduq4-preview`)
* **Abfrage von Aufgabenstatus & Ergebnissen**: `GET /ent/v2/tasks/{id}/creations`

### 2. Authentifizierung & allgemeine Hinweise
* **Authentifizierung**: Übergeben Sie ein Bearer-Token im HTTP-Request-Header:
  ```http
  Authorization: Bearer sk-your_token_here
  ```
* **Antwort bei Aufgabenerstellung**: Enthält Aufgaben-ID `task_id`, Aufgabentyp `type`, Status `state: "created"`, Modellnamen `model` und die übermittelten Parameter;
* **Polling-Antwort**: Enthält die primäre Aufgaben-ID `id`, den Aufgabentyp `type`, den Aufgabenstatus `state` (`"success"` / `"failed"` / `"processing"` / `"queueing"`), den Fehlercode `err_code` sowie das Array `creations` (mit `id`, `url` und `cover_url` jedes generierten Videos).

### 3. Native Aufrufbeispiele (Curl)

#### A. Image-to-Video-Aufgabe einreichen (am Beispiel viduq4-preview)
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Das Mädchen im Bild dreht den Kopf und lächelt sanft, eine leichte Brise weht durch ihr Haar, realistische Kino-Beleuchtung",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### B. Text-to-Video-Aufgabe einreichen (erfordert Modell mit Text-to-Video-Unterstützung)
```bash
curl -X POST https://{{domain}}/ent/v2/text2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq2",
    "prompt": "Ein niedlicher Shiba-Inu-Welpe rennt fröhlich über eine grüne Wiese im sanften Wind, strahlender Sonnenschein, ultrarealistisch",
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### C. Aufgabenstatus abfragen (Polling)
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

### 4. Kompatibilitätshinweise
* Wenn Sie standardmäßige OpenAI-kompatible Anwendungen oder das OpenAI-SDK nutzen, können Sie weiterhin `/v1/video/generations` verwenden.
* Wenn Sie bereits das offizielle Vidu-SDK oder Skripte im offiziellen Format verwenden, rufen Sie direkt `/ent/v2/*` auf.
* Beide Protokoll-Einstiegspunkte nutzen dieselbe Token-Berechtigungsverwaltung, Load-Balancing-Kanäle und Abrechnungslogik.
