# Kling AI – Natives Protokoll

Offizielle native Protokollpfade von Kling. Rufen Sie diese einfach mit Ihrem Plattform-API-Schlüssel auf. [Bilderzeugungs-API](https://klingai.com/document-api/apiReference/model/OmniImage) | [Videoerzeugungs-API](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. Endpunkte für Videomodelle (Offiziell nativ)
* **Text-to-Video**: `/text-to-video/{model_id}` (`POST`)
* **Image-to-Video**: `/image-to-video/{model_id}` (`POST`)
* **Omni Video-Referenz**: `/omni-video/{model_id}` (`POST`)
* **Draft-to-Video Hochskalierung**: `/draft-to-video/{model_id}` (`POST`)
* **Aufgabenstatusabfrage**: `/tasks?task_ids={task_id}` (`GET`)

*Hinweis: Der Abfrage-Endpunkt unterstützt einzelne oder Batch-Statusabfragen über den URL-Query-Parameter `task_ids`.*

### 2. Kling 4.5 (`kling-4.5`) Native Beispiele
Unterstützt Text-to-Video, Start-/Endframe und Draft-to-Video (`1080p` final, `480p`-Entwurf ohne `draft`-Parameter, `4`–`45`s, Verhältnisse `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`; keine Referenzbilder/-videos/-audio). OpenAI-Beispiele siehe [Kling Videoerzeugung]({{doc:kling-video}}).

* **Text-to-Video** (`POST /text-to-video/kling-4.5`; `resolution: "480p"` erzeugt einen Entwurf):
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **Image-to-Video / Start- & Endframe** (`POST /image-to-video/kling-4.5`; `prompt` in `contents`, ohne `aspect_ratio`):
```bash
curl -X POST https://{{domain}}/image-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      { "type": "prompt", "text": "A person walks naturally into a garden with soft light" },
      { "type": "first_frame", "url": "https://example.com/first.png" },
      { "type": "last_frame", "url": "https://example.com/last.png" }
    ],
    "settings": { "duration": 5, "resolution": "1080p" }
  }'
```

* **Draft-to-Video Hochskalierung** (`POST /draft-to-video/kling-4.5`; `draft_id` aus `/tasks` `data[0].outputs[0].id` oder Task-`id`):
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **Statusabfrage** (`GET /tasks?task_ids={task_id}`, gibt Kling-Format `code: 0`, `data[0].outputs[]`, `usage.output_duration` zurück):
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. Endpunkte für Bildmodelle
* **Standard Text-/Image-to-Image**: `/v1/images/generations` (`POST`)
* **Multi-Image-to-Image**: `/v1/images/multi-image2image` (`POST`)
* **Omni-Bilderzeugung**: `/v1/images/omni-image` (`POST`)
* **Aufgabenstatusabfrage**: `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. Offizielle Kling-Dokumentationsreferenzen
Ausführliche Request-Payload-Strukturen (z. B. Kamerasteuerung `camera_control`, Seitenverhältnis `aspect_ratio`, Start-/Endframe-Bilder usw.) entnehmen Sie bitte den offiziellen Standards. Direktlinks zur offiziellen Dokumentation:
* [Kling 4.5 Text-to-Video Spezifikation](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [Kling 4.5 Image-to-Video Spezifikation](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [Kling 4.5 Draft-to-Video Spezifikation](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [Offizielle Kling OmniVideo-Spezifikation](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [Offizielle Kling OmniImage-Spezifikation](https://klingai.com/document-api/apiReference/model/OmniImage)