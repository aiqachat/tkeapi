# Génération vidéo MiniMax

Compatible OpenAI : `POST /v1/video/generations`. Chemin natif : `/v2/video_generation`. [API de génération vidéo](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

MiniMax H3 prend en charge la génération texte vers vidéo, image vers vidéo avec images de début et de fin, ainsi que la génération vidéo avec référence multimodale (image/vidéo/audio). Deux modes d’appel sont désormais pris en charge :

- Compatible OpenAI : soumettre via `POST /v1/video/generations`, interroger via `GET /v1/video/generations/{task_id}`
- Natif officiel MiniMax : soumettre via `POST /v2/video_generation`, interroger via `GET /v2/query/video_generation/{task_id}`

> **Modes mutuellement exclusifs** : la génération par images de début/fin (`first_frame`/`last_frame`) et la génération par référence (`reference_image`/`reference_video`/`reference_audio`) ne peuvent pas être combinées.

---

## 1. Intégration compatible OpenAI (POST)

* **HTTP Method**: `POST`
* **Chemin de requête** : `https://{{domain}}/v1/video/generations`
* **En-tête d’authentification** : `Authorization: Bearer sk-your_token`

### A. Texte vers vidéo

Pour la génération texte vers vidéo, `ratio` est obligatoire et ne peut pas valoir `adaptive`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Bande-annonce de space opera épique : une capitaine se tient seule devant la baie d’observation alors que la flotte passe en hyperespace, la passerelle tremble et elle reste seule à bord",
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Image vers vidéo (Première image / Images de début et de fin)

1 image correspond par défaut à la première image ; 2 images correspondent par défaut aux images de début et de fin. Vous pouvez également spécifier explicitement `role`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "La caméra s’approche du personnage en arrière-plan, la vapeur du bol de ramen s’intensifie, mouvement fluide et naturel",
    "images": [
      "https://example.com/first_frame.png",
      "https://example.com/last_frame.png"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

Exemple avec rôle explicite :

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Le personnage se retourne lentement en souriant tandis que la caméra avance légèrement",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "resolution": "768P",
    "duration": 6
  }'
```

### C. Génération vidéo par référence multi-images

Utilisez `role: "reference_image"` (ou le champ équivalent `type`). Les images de début/fin ne peuvent pas être transmises en mode référence.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "En reprenant l’apparence du personnage de l’image 1 et le décor du café de l’image 2, mouvement de grue fluide tandis que le personnage apporte son café et s’assoit",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/cafe.png", "role": "reference_image" }
    ],
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Génération par référence multimodale (Image + Vidéo + Audio)

Nécessite au moins une image de référence ou une vidéo de référence ; l’audio seul n’est pas pris en charge.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Le personnage dit : Suis le vent, vis l’instant présent. Le timbre suit l’audio de référence, les mouvements suivent la vidéo de référence",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": [
      "https://example.com/motion_ref.mp4"
    ],
    "audios": [
      "https://example.com/voice_ref.mp3"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

---

## 2. Résultat d’interrogation compatible OpenAI (GET)

* **Chemin de requête** : `/v1/video/generations/{task_id}` ou `/v1/tasks/{task_id}`

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Exemples de routes natives officielles MiniMax

Les routes natives conviennent aux clients déjà intégrés avec le SDK officiel ou les requêtes MiniMax : il suffit de remplacer l’URL de base et l’authentification sans réécrire les requêtes au format compatible OpenAI.

### A. Soumission de tâche native

* **Chemin de requête** : `/v2/video_generation`

```bash
curl -X POST https://{{domain}}/v2/video_generation \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "content": [
      { "type": "text", "text": "Nuit pluvieuse sous les néons urbains, la caméra avance lentement tandis que la personne se tourne vers l’objectif" },
      { "type": "image_url", "image_url": { "url": "https://example.com/first_frame.png" }, "role": "first_frame" }
    ],
    "resolution": "2K",
    "duration": 5,
    "aigc_watermark": true
  }'
```

### B. Interrogation de tâche native

* **Chemin de requête** : `/v2/query/video_generation/{task_id}`

```bash
curl -X GET https://{{domain}}/v2/query/video_generation/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 4. Dictionnaire complet des paramètres

| Paramètre | Type | Requis | Par défaut | Description et limites |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Oui** | - | Modèle vidéo, actuellement `MiniMax-H3` sur le canal V2 (se référer au nom de modèle réellement listé sur la plateforme). |
| `prompt` | `string` | Requis en mode compatible OpenAI | - | Description textuelle. Utilisé lors des appels via la route compatible OpenAI. |
| `images` / `image_urls` | `array` | Non | - | URL d’images ou `{url, role}`. Par défaut : 1 → `first_frame`, 2 → images début/fin, 3+ → `reference_image`. Rôles : `first_frame`/`last_frame`/`reference_image` (`type` est équivalent). Jusqu’à 9 images de référence. |
| `videos` | `array` | Non | - | URL ou objets de vidéos de référence ; par défaut `role=reference_video`, jusqu’à 3 séquences, ~2–15 s chacune, durée totale ≤15 s. |
| `audios` | `array` | Non | - | Audio de référence ; par défaut `role=reference_audio`, jusqu’à 3 pistes ; ne peut pas être utilisé comme unique référence. |
| `content` | `array` | Recommandé pour la route native | - | Tableau multimodal ; prévaut sur les champs plats si les deux sont présents. Idéal pour la route native officielle MiniMax. |
| `resolution` | `string` | **Oui*** | - | `768P` ou `2K`. |
| `duration` | `integer` | **Oui*** | - | Durée générée en secondes, valeurs de `4` à `15`. |
| `ratio` | `string` | Conditionnel | - | Requis et différent de `adaptive` en texte vers vidéo : `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`. Déterminé par l’image d’entrée en image vers vidéo (`adaptive`). Optionnel en référence vers vidéo, `adaptive` par défaut. |
| `watermark` / `aigc_watermark` | `boolean` | Non | `false` | `true` avec filigrane / `false` sans filigrane (champs équivalents). |
| `callback_url` | `string` | Non | - | URL de rappel (callback) pour l’état de la tâche. |

\* Veuillez transmettre explicitement `resolution` / `duration`.

---

## 5. Exemple de réponse

* **Réponse de soumission de tâche** :
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Réponse de consultation du résultat (Terminée)** :
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/minimax_h3.mp4"
    }
  ]
}
```
