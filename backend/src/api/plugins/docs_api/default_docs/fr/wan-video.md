# Génération vidéo WAN

Compatible OpenAI : `POST /v1/video/generations`. Chemin natif : `/api/v1/services/aigc/video-generation/video-synthesis`. [API de génération vidéo](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_3_1_0.204b56c3vDOeBa&scm=20140722.H_3049634._.OR_help-T_cn~zh-V_1)

- Soumettre : `POST /v1/video/generations`
- Interroger : `GET /v1/video/generations/{task_id}` ou `GET /v1/tasks/{task_id}`

> **Modes mutuellement exclusifs** : les images de début/fin (`first_frame` / `last_frame`) et les ressources de référence (`reference_*`, `file`, `link`) ne peuvent pas être combinées.

---

## 1. Intégration compatible OpenAI (POST)

* **Chemin** : `https://{{domain}}/v1/video/generations`
* **Authentification** : `Authorization: Bearer sk-your_token`

### A. Texte vers vidéo

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Un golden retriever courant à travers des feuilles d’automne dorées, ralenti cinématographique, rayons de soleil filtrant à travers les bois",
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Image vers vidéo (Première image / Images de début et de fin)

1 image -> première image ; 2 images -> images de début et de fin. Vous pouvez également spécifier explicitement `{ "url", "role" }` (`role` peut s’écrire `type`).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "La caméra avance lentement tandis que le sujet se tourne naturellement, ombres et lumières cohérentes",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "720P",
    "duration": 5
  }'
```

### C. Génération vidéo par référence multi-images

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Reprendre l’apparence du personnage de l’image 1 et la scène de rue de l’image 2, travelling fluide, démarche naturelle du personnage",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/street.png", "role": "reference_image" }
    ],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Référence multimodale Image + Vidéo + Audio

Nécessite au moins une image de référence ou une vidéo de référence ; **l’audio seul n’est pas pris en charge**.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Les mouvements du personnage suivent la vidéo de référence avec une synchronisation labiale calée sur l’audio de référence",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/voice_ref.mp3"],
    "resolution": "1080P",
    "duration": 5
  }'
```

### E. Référence par fichier / lien de page web

`files` et `links` sont des champs d’extension plats OpenAI ; ils sont mappés par défaut sur les rôles `file` et `link`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Générer une vidéo explicative à partir du document de référence et du contenu de la page produit",
    "files": ["https://example.com/brief.pdf"],
    "links": ["https://example.com/product-page"],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

---

## 2. Résultat d’interrogation (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Dictionnaire des paramètres compatibles OpenAI

| Paramètre | Type | Requis | Description |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Oui | ex. `wan3.0-video` |
| `prompt` | `string` | Oui | Description textuelle |
| `images` / `image_urls` | `array` | Non | Voir « Formats média » et le tableau des rôles ci-dessous |
| `videos` | `array` | Non | Vidéos de référence ; rôle par défaut `reference_video` |
| `audios` | `array` | Non | Audio de référence ; rôle par défaut `reference_audio` ; ne peut pas servir de référence unique |
| `files` | `array` | Non | URL de fichiers de référence ; rôle par défaut `file` |
| `links` | `array` | Non | URL de pages web de référence ; rôle par défaut `link` |
| `resolution` / `size` | `string` | Non | Niveau de résolution : `480P` / `720P` / `1080P` (`size` converti en majuscules) |
| `ratio` | `string` | Non | Ratio d’aspect : `16:9` / `9:16` / `1:1` / `4:3` / `3:4` |
| `duration` | `integer` | Non | Durée (secondes entières, ex. `5`, `10`, `5` par défaut) |

**Formats média** (valable pour `images` / `videos` / `audios` / `files` / `links`) :

- Chaîne d’URL simple : `"https://..."`
- Objet avec rôle : `{ "url": "https://...", "role": "reference_image" }` (`role` peut s’écrire `type`)

**Rôle par défaut selon le nombre d’`images`** (lorsqu’il n’est pas explicitement spécifié) :

| Nombre | Rôle par défaut |
| :--- | :--- |
| 1 | `first_frame` |
| 2 | `first_frame` + `last_frame` |
| 3+ | Tous `reference_image` |

**Toutes les valeurs de `role`** :

| role | Champ source | Description |
| :--- | :--- | :--- |
| `first_frame` | `images` / `image_urls` | Première image |
| `last_frame` | `images` / `image_urls` | Dernière image |
| `reference_image` | `images` / `image_urls` | Image de référence |
| `reference_video` | `videos` | Vidéo de référence (par défaut pour Wan) |
| `reference_audio` | `audios` | Audio de référence |
| `file` | `files` | Fichier de référence |
| `link` | `links` | Page web de référence |

---

## 4. Routes natives Alibaba Bailian (Aperçu)

| Capacité | Chemin |
| :--- | :--- |
| Soumission de vidéo | `POST /api/v1/services/aigc/video-generation/video-synthesis` |
| Consultation de tâche | `GET /api/v1/tasks/{task_id}` |

Les requêtes contenant déjà la structure officielle `input` / `parameters` sont transmises telles quelles ; les tâches asynchrones nécessitent `X-DashScope-Async: enable`.

---

## 5. Exemples de réponses

**Soumission** :

```json
{
  "id": "video_task_001",
  "task_id": "video_task_001",
  "status": "pending"
}
```

**Terminée** :

```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/wan_video.mp4" }]
}
```

L’interrogation asynchrone peut renvoyer `"status": "failed"` même avec un code HTTP 200 ; consultez [Codes d’erreur de la passerelle et dépannage]({{error_codes_href}}).
