# Natives MAGI-2- & Ark-kompatibles Protokoll

Richten Sie die Base URL Ihres Sand.ai-Clients oder Ark-SDKs auf diese Plattform und ersetzen Sie den API-Schlüssel. [Sand.ai-Doku](https://platform.sand.ai/docs/get-started)

### 1. Offizielle Endpunkte
* **Sand.ai Native Senden**: `POST /v2/generations`
* **Sand.ai Native Abfragen**: `GET /v2/generations/{id}`
* **Ark-kompatibel Senden**: `POST /compatible/ark/api/v3/contents/generations/tasks`
* **Ark-kompatibel Abfragen**: `GET /compatible/ark/api/v3/contents/generations/tasks/{id}`
* **Auth-Header**: `Authorization: Bearer sk-your_token_here`

### 2. Statuswerte & Regeln
* **Nativ (`/v2/generations/{id}`)**: `queued`, `processing`, `succeeded` (`output.videoUrl`), `failed`, `canceled`.
* **Ark (`/compatible/ark/.../{id}`)**: `queued`, `running`, `succeeded` (`content.video_url`), `failed`, `cancelled`, `expired`.
* **Regeln**: Feste `1080p` (nach äquivalenter Pixelfläche ≈ `1920×1080`), `4`–`30` s oder `-1` adaptiv, `adaptive`-Verhältnis unterstützt, Audio standardmäßig aktiv, `safetyIdentifier` / `safety_identifier` unverändert zurückgegeben, nur öffentliche `https://`-URLs, kein `watermark`.

### 3. Beispiele

#### A. Sand.ai Native Multimodale Referenz (`POST /v2/generations`)
```bash
curl -X POST https://{{domain}}/v2/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "parts": [
      { "type": "text", "text": "Eine Tänzerin in roter Seide tanzt in einer laternenbeleuchteten Steingasse zu Guqin-Klängen" },
      { "type": "reference_image", "image": { "url": "https://example.com/dancer.png" } },
      { "type": "reference_audio", "audio": { "url": "https://example.com/guqin.mp3" } }
    ],
    "duration": 6,
    "aspectRatio": "16:9",
    "resolution": "1080p",
    "generateAudio": true
  }'
```

#### B. Ark-kompatibel Start- & Endframe (`POST /compatible/ark/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/compatible/ark/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "content": [
      { "type": "text", "text": "Morgennebel lichtet sich, während die Kamera sanft zu einem sonnigen Bergsee gleitet" },
      { "type": "image_url", "image_url": { "url": "https://example.com/start.png" }, "role": "first_frame" },
      { "type": "image_url", "image_url": { "url": "https://example.com/end.png" }, "role": "last_frame" }
    ],
    "duration": 5,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

> [!TIP]
> Setzen Sie im offiziellen Ark-SDK `base_url` auf `https://{{domain}}/compatible/ark/api/v3`; Abfrage per `GET /v2/generations/{id}` oder `/compatible/ark/api/v3/contents/generations/tasks/{id}`. Alle Parameter finden Sie unter **[MAGI-2-Video]({{doc:magi-video}})**.
