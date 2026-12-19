# Guide du protocole natif Kling AI

Chemins du protocole natif officiel Kling. Appelez-les avec votre clé API de la plateforme. [API de génération d’images](https://klingai.com/document-api/apiReference/model/OmniImage) | [API de génération de vidéos](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. Points de terminaison des modèles vidéo (natifs officiels)
* **Texte-vers-vidéo** : `/text-to-video/{model_id}` (`POST`)
* **Image-vers-vidéo** : `/image-to-video/{model_id}` (`POST`)
* **Vidéo par référence Omni** : `/omni-video/{model_id}` (`POST`)
* **Brouillon-vers-vidéo** : `/draft-to-video/{model_id}` (`POST`)
* **Consultation d’état de tâche** : `/tasks?task_ids={task_id}` (`GET`)

*Remarque : le point de terminaison de consultation prend en charge l’interrogation unique ou par lot des statuts de tâches via le paramètre de requête URL `task_ids`.*

### 2. Exemples natifs Kling 4.5 (`kling-4.5`)
Prend en charge texte-vers-vidéo, image initiale/début-fin et conversion de brouillon (`1080p` final, brouillon `480p` sans paramètre `draft`, `4`–`45`s, formats `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16` ; sans images/vidéos/audio de référence). Voir OpenAI dans [Génération de vidéos Kling]({{doc:kling-video}}).

* **Texte-vers-vidéo** (`POST /text-to-video/kling-4.5` ; `resolution: "480p"` génère un brouillon) :
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **Image-vers-vidéo / Images début-fin** (`POST /image-to-video/kling-4.5` ; `prompt` dans `contents`, sans `aspect_ratio`) :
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

* **Brouillon-vers-vidéo (`1080p`)** (`POST /draft-to-video/kling-4.5` ; `draft_id` issu de `/tasks` `data[0].outputs[0].id` ou `id` de tâche) :
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **Consultation d’état** (`GET /tasks?task_ids={task_id}`, renvoie le format Kling `code: 0`, `data[0].outputs[]`, `usage.output_duration`) :
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. Points de terminaison des modèles d’image
* **Texte/Image-vers-image standard** : `/v1/images/generations` (`POST`)
* **Multi-images-vers-image** : `/v1/images/multi-image2image` (`POST`)
* **Génération d’images Omni** : `/v1/images/omni-image` (`POST`)
* **Consultation d’état de tâche** : `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. Références de la documentation officielle Kling
Pour la structure détaillée des charges utiles (telles que `camera_control`, `aspect_ratio`, images de début/fin, etc.), veuillez vous référer aux spécifications officielles. Accédez directement aux documents officiels ici :
* [Spécification Kling 4.5 Texte-vers-vidéo](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [Spécification Kling 4.5 Image-vers-vidéo](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [Spécification Kling 4.5 Brouillon-vers-vidéo](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [Spécification officielle Kling OmniVideo](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [Spécification officielle Kling OmniImage](https://klingai.com/document-api/apiReference/model/OmniImage)