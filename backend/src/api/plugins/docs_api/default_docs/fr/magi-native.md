# Protocole natif MAGI-2 & compatible Ark

Pointez le Base URL de votre client Sand.ai ou SDK Ark vers cette plateforme avec votre clé API pour appeler MAGI-2 directement. [Documentation Sand.ai](https://platform.sand.ai/docs/get-started)

### 1. Points de terminaison officiels
* **Soumission native Sand.ai** : `POST /v2/generations`
* **Interrogation native Sand.ai** : `GET /v2/generations/{id}`
* **Soumission compatible Ark** : `POST /compatible/ark/api/v3/contents/generations/tasks`
* **Interrogation compatible Ark** : `GET /compatible/ark/api/v3/contents/generations/tasks/{id}`
* **En-tête d'authentification** : `Authorization: Bearer sk-your_token_here`

### 2. Statuts et contraintes
* **Natif (`/v2/generations/{id}`)** : `queued`, `processing`, `succeeded` (`output.videoUrl`), `failed`, `canceled`.
* **Ark (`/compatible/ark/.../{id}`)** : `queued`, `running`, `succeeded` (`content.video_url`), `failed`, `cancelled`, `expired`.
* **Contraintes** : `1080p` fixe (par surface en pixels ≈ `1920×1080`), `4`–`30` s ou `-1` adaptatif, format `adaptive` pris en charge, audio activé par défaut, `safetyIdentifier` / `safety_identifier` renvoyé tel quel à l'interrogation, URL `https://` publiques uniquement, sans `watermark`.

### 3. Exemples

#### A. Référence multimodale native Sand.ai (`POST /v2/generations`)
```bash
curl -X POST https://{{domain}}/v2/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "parts": [
      { "type": "text", "text": "Une danseuse en soie cramoisie évolue dans une ruelle pavée éclairée de lanternes au son du guqin" },
      { "type": "reference_image", "image": { "url": "https://example.com/dancer.png" } },
      { "type": "reference_audio", "audio": { "url": "https://example.com/guqin.mp3" } }
    ],
    "duration": 6,
    "aspectRatio": "16:9",
    "resolution": "1080p",
    "generateAudio": true
  }'
```

#### B. Images début et fin compatibles Ark (`POST /compatible/ark/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/compatible/ark/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "content": [
      { "type": "text", "text": "La brume matinale se dissipe tandis que la caméra glisse vers un lac alpin ensoleillé" },
      { "type": "image_url", "image_url": { "url": "https://example.com/start.png" }, "role": "first_frame" },
      { "type": "image_url", "image_url": { "url": "https://example.com/end.png" }, "role": "last_frame" }
    ],
    "duration": 5,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

> [!TIP]
> Avec un SDK Ark officiel, configurez `base_url` sur `https://{{domain}}/compatible/ark/api/v3` ; interrogez via `GET /v2/generations/{id}` ou `/compatible/ark/api/v3/contents/generations/tasks/{id}`. Voir **[Vidéo MAGI-2]({{doc:magi-video}})** pour la liste complète des paramètres.
