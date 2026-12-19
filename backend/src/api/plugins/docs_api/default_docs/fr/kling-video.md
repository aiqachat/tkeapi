# Génération de vidéos Kling

Compatible OpenAI : `POST /v1/video/generations`. Chemins natifs (3.0 / 4.0 / 4.5 / Omni) : `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}` (voir [Guide du protocole natif Kling AI]({{doc:kling-ai}})).

* **Soumission** : `POST /v1/video/generations` ou routes natives `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}`
* **Consultation** : routes compatibles `GET /v1/video/generations/{task_id}` ou `/v1/tasks/{task_id}` ; route native `GET /tasks?task_ids=${task_id}`

---

## 1. Exemples de code pour soumettre une tâche de génération vidéo (POST)

* **HTTP Method**: `POST`
* **Chemin de requête** : `https://{{domain}}/v1/video/generations`
* **En-tête d’authentification** : `Authorization: Bearer sk-your_token`

### A. Texte-vers-vidéo classique
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Nuit pluvieuse sous les néons d’une métropole animée, un piéton tenant un parapluie marchant lentement sur la chaussée mouillée, style cinématographique réaliste, jeux d’ombre et de lumière",
    "negative_prompt": "image floue, basse qualité, membres déformés, filigrane",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Image-vers-vidéo classique (contrôle des images de début et de fin)
Passez 2 URL d’images : la première comme image de début et la seconde comme image de fin, afin de générer une transition fluide entre les deux.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Transition fluide du sourire de la personne dans la première image vers l’expression de surprise dans la deuxième image, mouvement réaliste et naturel",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### C. Référence fusionnée multi-images (Exclusif à Kling-v3-omni)
`kling-v3-omni` prend en charge la référence multi-images. Vous pouvez utiliser des objets pour attribuer un `role` à chaque image (tel que `first_frame`, `reference_image`).
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "En utilisant l’héroïne de l’image 1 et le décor de café rétro de l’image 2, générez un plan fluide en mouvement de grue",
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

### D. Génération multimodale mixte référence image + référence vidéo (Exclusif à Kling-v3-omni)
Vous pouvez passer simultanément des images et des vidéos comme références. Utilisez `role` (ou son équivalent `type`) pour préciser avec exactitude l’usage de chaque image.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Utilisez la personne de l’image 1 comme sujet principal, en reproduisant fidèlement les mouvements de tai-chi de la vidéo 2, mouvement fluide, style HD réaliste",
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
Prend en charge texte-vers-vidéo, image initiale/début-fin, brouillon `480p` et passage `1080p` (`4`–`45`s ; images/vidéos/audio de référence non gérés) :

* **Texte / Début-fin (`1080p` ; omettre `images` pour texte ; 1 image = début, 2 = début & fin)** :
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

* **Brouillon `480p` & conversion `1080p`** (`resolution: "480p"` active automatiquement `draft: true`, `draft: true` explicite reste compatible ; envoyer `draft_id` ou `draft_task_id` avec `id` de tâche ou `/tasks` `outputs[0].id` lors de la conversion) :
```bash
# 1) Générer un brouillon 480p (resolution: "480p" suffit)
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

# 2) Passer le brouillon draft_id en 1080p (draft_task_id également pris en charge)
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

## 2. Interrogation pour récupérer les résultats de la tâche (GET)

* **Chemin de requête** : `/v1/video/generations/{task_id}` ou `/v1/tasks/{task_id}`
* **Exemple d’appel** :
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Dictionnaire complet des paramètres

| Paramètre compatible OpenAI | Type | Requis | Valeur par défaut | Description et contraintes |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Oui** | - | Nom du modèle vidéo, ex. `kling-v3-omni`, `kling-4.5`. |
| `prompt` | `string` | **Oui** | - | Description de l’action de la scène, jusqu’à 2 000 caractères. |
| `negative_prompt` | `string` | Non | - | Prompt négatif pour exclure les éléments visuels indésirables ou défauts de qualité. |
| `images` / `image_urls` | `array` | Non | - | Tableau d’URLs ou d’objets `{url, role/type}` (1 = début, 2 = début & fin). v3 gère `first_frame` / `middle_frame` / `last_frame` / `refer_image` ; `kling-4.5` uniquement début/fin (sans images de référence). |
| `videos` | `array` | Non | - | **(Exclusif à v3-omni)** Tableau de liens ou d’objets de vidéos de référence. |
| `resolution` | `string` | Non | `"720p"` | Résolution : `"720p"`, `"1080p"`, `"4k"` pour v3 ; `"1080p"` pour `kling-4.5` final, `"480p"` active automatiquement le brouillon. |
| `ratio` | `string` | Non | `"16:9"` | Format vidéo : `"16:9"`, `"9:16"`, `"1:1"` (`kling-4.5` accepte aussi `"21:9"`, `"4:3"`, `"3:4"`). |
| `duration` | `integer` | Non | `5` | Durée (secondes entières : `3`–`15` pour v3, `4`–`45` pour `kling-4.5`). |
| `draft` | `boolean` | Non | `false` | **(kling-4.5 optionnel)** Activé automatiquement avec `"480p"`, `true` explicite reste compatible ; omettre lors de la conversion. |
| `draft_id` / `draft_task_id` | `string` | Non | - | **(kling-4.5)** ID du brouillon à convertir en `1080p` (`draft_id` officiel, `draft_task_id` compatible ; accepte `id` ou `/tasks` `outputs[0].id` ; omettre `duration`, `ratio`, `draft`, `generate_audio`). |
| `generate_audio` | `boolean` | Non | `false` | `true` générer effets sonores assortis / `false` muet. |
| `camera_control` | `object` | Non | - | Contrôle des mouvements de caméra. Peut inclure `pan`, `tilt`, `zoom`, `roll`, etc. |

---

## 4. Exemples de résultats renvoyés (200 OK)

* **Réponse de soumission de tâche** :
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Réponse de consultation du résultat (Terminée)** :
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
