# Génération vidéo Seedance

Compatible OpenAI : `POST /v1/video/generations`. Chemin natif : `/api/v3/contents/generations/tasks`. [API de génération vidéo](https://www.volcengine.com/docs/82379/1520757)

## Aperçu des capacités

| Dimension de capacité | Sous-élément | Seedance 2.5 | Seedance 2.0 | Seedance 2.0 fast | Seedance 2.0 mini |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Model ID** | — | `doubao-seedance-2-5-260628` | `doubao-seedance-2-0-260128` | `doubao-seedance-2-0-fast-260128` | `doubao-seedance-2-0-mini-260615` |
| **Texte vers vidéo** | — | ✓ | ✓ | ✓ | ✓ |
| **Première image vers vidéo** | — | ✓ | ✓ | ✓ | ✓ |
| **Images début/fin vers vidéo** | — | ✓ | ✓ | ✓ | ✓ |
| **Référence multimodale** | Référence image | ✓ | ✓ | ✓ | ✓ |
| **Référence multimodale** | Référence vidéo | ✓ | ✓ | ✓ | ✓ |
| **Référence multimodale** | Référence audio | ✓ | ✗ (doit être associée à image/vidéo) | ✗ (doit être associée à image/vidéo) | ✗ (doit être associée à image/vidéo) |
| **Référence multimodale** | Référence combinée (image+audio / image+vidéo / vidéo+audio / image+vidéo+audio) | ✓ | ✓ | ✓ | ✓ |
| **Édition vidéo** | — | ✓ | ✓ | ✓ | ✓ |
| **Prolongation vidéo** | — | ✓ | ✓ | ✓ | ✓ |
| **Génération vidéo avec son** | — | ✓ | ✓ | ✓ | ✓ |
| **Nombre maximal de ressources de référence** | — | 50 (30 images + 10 vidéos + 10 pistes audio) | 15 (9 images + 3 vidéos + 3 pistes audio) | 15 (9 images + 3 vidéos + 3 pistes audio) | 15 (9 images + 3 vidéos + 3 pistes audio) |
| **Outil de recherche Web** | — | ✓ | ✓ | ✓ | ✓ |
| **Mode brouillon (Draft)** | — | ✓ | ✗ | ✗ | ✗ |
| **Renvoyer la dernière image** | — | ✓ | ✓ | ✓ | ✓ |
| **Spécifications vidéo de sortie** | Résolution de sortie | 480p (8 bits), 720p (8 bits), 1080p (10 bits) | 480p (8 bits), 720p (8 bits), 1080p (8 bits), 4k (10 bits) | 480p (8 bits), 720p (8 bits) | 480p (8 bits), 720p (8 bits) |
| **Spécifications vidéo de sortie** | Ratio d’aspect de sortie | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive |
| **Spécifications vidéo de sortie** | Durée de sortie | 4~30 s ; -1 (le modèle choisit automatiquement la durée optimale dans la plage valide) | 4~15 s ; -1 (le modèle choisit automatiquement la durée optimale dans la plage valide) | 4~15 s ; -1 (le modèle choisit automatiquement la durée optimale dans la plage valide) | 4~15 s ; -1 (le modèle choisit automatiquement la durée optimale dans la plage valide) |
| **Spécifications vidéo de sortie** | Format vidéo de sortie | mp4, mov | mp4 | mp4 | mp4 |
| **Inférence hors ligne** | — | ✗ | ✗ | ✗ | ✗ |

## Scénarios d’appel et exemples de requêtes

Durée `4`–`30` ou `-1`, résolution `480p`/`720p`/`1080p`, jusqu’à 50 références (30 images + 10 vidéos + 10 audios).

| Scénario | Corps (Body) | Contraintes 2.5 |
| :--- | :--- | :--- |
| Texte vers vidéo | `prompt` uniquement | Aucune |
| Première image / Images début-fin | `images` : `first_frame` / `last_frame` | `ratio=adaptive` |
| Référence vers vidéo | `reference_*` + `omni_reference_task_type=auto` | Vidéos de référence recommandées de 4–30 s |
| Édition | `reference_video` + `omni_reference_task_type=edit` | `ratio=adaptive`, `duration=-1` |
| Prolongation | `reference_video` + `omni_reference_task_type=extend` | `ratio=adaptive` ; durée 4–30 ou `-1` |
| Aperçu brouillon (Draft) | `draft=true` | Prend uniquement en charge `480p` (repli automatique si omis), facturé au tarif standard 480p, valable 7 jours |
| Conversion brouillon vers vidéo finale | `draft_task_id` + `resolution` | Hérite automatiquement du prompt et des ressources du brouillon ; spécifiez la résolution cible pour la vidéo finale |

```http
POST https://{{domain}}/v1/video/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### Texte vers vidéo
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Un chaton en manteau rouge attrapant des flocons de neige, plan macro cinématographique",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```
`duration` peut être défini sur `30` ou `-1` (sélection automatique par le modèle).

### Image vers vidéo (Première image / Images de début et de fin)
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "La scène passe du lever du soleil à un orage tandis qu’une jeune fille sourit à la caméra, plan orbital",
  "images": [
    {"url": "https://example.com/first.png", "role": "first_frame"},
    {"url": "https://example.com/last.png", "role": "last_frame"}
  ],
  "ratio": "adaptive",
  "duration": 5,
  "generate_audio": true
}
```
Pour n’utiliser que la première image, supprimez l’élément `last_frame`. Deux URL simples sont également déduites comme première et dernière images.

### Référence vers vidéo
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Personnage fidèle à l’image de référence, mouvements conformes à la vidéo de référence et rythme calé sur l’audio de référence",
  "images": [{"url": "https://example.com/char.png", "role": "reference_image"}],
  "videos": [{"url": "https://example.com/motion.mp4", "role": "reference_video"}],
  "audios": [{"url": "https://example.com/bgm.mp3", "role": "reference_audio"}],
  "ratio": "16:9",
  "duration": 12,
  "generate_audio": true,
  "omni_reference_task_type": "auto"
}
```
Vous pouvez transmettre uniquement des images, uniquement des vidéos ou uniquement de l’audio (2.5). `role` et `type` sont équivalents.

### Édition vidéo
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Changer le manteau en rouge tout en conservant la composition et le mouvement de caméra inchangés",
  "videos": [{"url": "https://example.com/edit.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": -1,
  "generate_audio": true,
  "omni_reference_task_type": "edit",
  "output_format": "mov"
}
```

### Prolongation vidéo
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Poursuivre l’histoire tandis que le personnage continue de marcher dans la rue",
  "videos": [{"url": "https://example.com/clip.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": 11,
  "generate_audio": true,
  "omni_reference_task_type": "extend",
  "output_format": "mov"
}
```

### Aperçu brouillon et rendu final (Mode Draft)

Seedance 2.5 prend en charge un mode brouillon en deux étapes : générez d’abord un aperçu brouillon 480p à faible coût, puis effectuez le rendu de la vidéo finale en HD une fois satisfait.

#### Étape 1 : Générer un aperçu brouillon 480p
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Un chaton en manteau rouge attrapant des flocons de neige, plan macro cinématographique",
  "draft": true
}
```
> **Astuce** : avec `"draft": true`, aucune résolution n’est requise — le système soumet en `480p` par défaut et facture au même tarif qu’une vidéo 480p classique. Une fois la tâche soumise, vous obtenez un ID de tâche brouillon valable **7 jours**.

#### Étape 2 : Générer la vidéo finale HD à partir du brouillon
```json
{
  "model": "doubao-seedance-2-5",
  "draft_task_id": "cgt-xxxxxxxx",
  "resolution": "1080p"
}
```
> **Astuce** : transmettez `draft_task_id` (un ID de tâche brouillon datant de moins de 7 jours) ainsi que la `resolution` cible (ex. `720p` / `1080p`). Le modèle hérite automatiquement du prompt, des ressources de référence, du ratio d’aspect et de la graine du brouillon sans avoir à les renvoyer.

`omni_reference_task_type` : `auto` (déduit du prompt ; échoue de façon asynchrone si les contraintes ne sont pas respectées) / `edit` / `extend` (validés dès la soumission). Le prompt doit correspondre au type (édition : modifier/remplacer/ajouter/supprimer ; prolongation : prolonger/continuer/poursuivre).

`output_format` : `mp4` (par défaut, excellente compatibilité) / `mov` (recommandé pour l’édition, la prolongation et l’étalonnage colorimétrique).

Paramètres optionnels courants : `web_search`, `watermark`, `return_last_frame`, `seed`. Si un tableau officiel `content` est fourni, l’ensemble de la charge utile est transmis tel quel ; n’ajoutez pas `prompt`/`images` par-dessus.

### Réponse (compatible OpenAI)

`POST /v1/video/generations` renvoie immédiatement l’ID de tâche :

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "pending",
  "created": 1719441600
}
```

`GET /v1/video/generations/{id}` une fois terminé :

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "completed",
  "created": 1719441600,
  "data": [{ "url": "https://example.com/output/seedance.mp4" }],
  "usage": {
    "prompt_tokens": 128,
    "completion_tokens": 256,
    "total_tokens": 384
  }
}
```

Récupérez la vidéo générée dans `data[0].url`. `usage` indique la consommation de tokens OpenAI, ou 0 s’il n’est pas renvoyé par le fournisseur en amont. En cas d’échec, `status` vaut `failed` avec le champ `error`.

## Dictionnaire complet des paramètres

| Paramètre | Type | Requis | Description |
| :--- | :--- | :--- | :--- |
| `model` | string | Oui | Recommandé : `doubao-seedance-2-5` |
| `prompt` | string | Oui | Description de scène / intention d’édition ou de prolongation |
| `images` / `image_urls` | array | Non | URL ou `{url, role}` : `first_frame` / `last_frame` / `reference_image` |
| `videos` | array | Non | `{url, role: "reference_video"}` |
| `audios` | array | Non | `{url, role: "reference_audio"}` ; 2.5 prend en charge l’audio seul |
| `resolution` | string | Non | 2.5 : `480p` / `720p` / `1080p` |
| `ratio` | string | Non | `21:9` `16:9` `4:3` `1:1` `3:4` `9:16` `adaptive` |
| `duration` | integer | Non | 2.5 : `4`–`30` ou `-1` (sélection automatique par le modèle) |
| `omni_reference_task_type` | string | Non | Type de tâche multimodale : `auto` / `edit` / `extend`. `edit`/`extend` validés à la soumission ; `auto` échoue de manière asynchrone si les limites ne sont pas respectées |
| `output_format` | string | Non | `mp4` (par défaut) / `mov` (recommandé pour l’édition et la prolongation) |
| `generate_audio` | boolean | Non | `true` générer piste audio (défaut) / `false` muet |
| `watermark` | boolean | Non | `true` avec filigrane / `false` sans filigrane (défaut) |
| `return_last_frame` | boolean | Non | `true` renvoyer lien dernière image / `false` ne pas renvoyer (défaut) |
| `web_search` | boolean | Non | `true` activer / `false` désactiver recherche web (défaut) |
| `seed` | integer | Non | Entier de graine aléatoire (`-1` ou omis = aléatoire) |
| `camera_fixed` | boolean | Non | `true` caméra fixe / `false` mouvement libre (défaut) |
| `content` | array | Non | Tableau multimodal officiel ; transmis directement tel quel s’il est fourni |
| `draft` | boolean | Non | `true` aperçu brouillon 480p / `false` vidéo finale normale (défaut) |
| `draft_task_id` | string | Non | ID de tâche brouillon référencé lors de la conversion en vidéo finale (valable 7 jours) |

`role` et `type` sont équivalents.

---

## 2.0 et versions antérieures

`doubao-seedance-2-0` (et fast/mini) : remplacez `model` dans les exemples ci-dessus par l’ID correspondant. La durée est de `4`–`15` ou `-1` ; la résolution atteint `4k` (sauf fast/mini) ; le mode première image n’impose pas `adaptive` ; limite de 15 références (9 images + 3 vidéos + 3 pistes audio), l’audio seul n’est pas pris en charge.

```json
{
  "model": "doubao-seedance-2-0",
  "prompt": "Un chaton en manteau rouge attrapant des flocons de neige, plan macro cinématographique",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 5,
  "generate_audio": true
}
```
