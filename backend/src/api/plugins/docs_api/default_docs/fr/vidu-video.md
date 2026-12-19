# Génération vidéo Vidu

Le modèle vidéo phare de Vidu `viduq4-preview` est spécialisé dans la **génération image vers vidéo haute qualité (pilotée par la première image) et la génération vidéo par référence multi-sujets/audio (reference2video)**.

Les deux voies d’intégration sont entièrement prises en charge sur la plateforme :
* **Protocole compatible OpenAI** : soumettre via `POST /v1/video/generations`, interroger via `GET /v1/video/generations/{task_id}` ;
* **Protocole natif officiel Vidu** : soumettre via `POST /ent/v2/img2video` ou `POST /ent/v2/reference2video`, interroger via `GET /ent/v2/tasks/{id}/creations`.

> [!NOTE]
> **Limites de capacité du modèle** :
> `viduq4-preview` est dédié à la génération image vers vidéo haute qualité et à la génération par référence de sujet, et **ne prend pas en charge la génération texte vers vidéo pure (text2video) ni la génération par images de début et de fin (start-end2video)**.
> * Au moins 1 image de référence doit être fournie dans `images` lors de la soumission ;
> * Pour utiliser le texte vers vidéo pur ou les transitions par images de début et de fin, sélectionnez un modèle Vidu compatible (tel que `viduq2`) et appelez le point de terminaison correspondant (`POST /ent/v2/text2video` ou `POST /ent/v2/start-end2video`).

---

## 1. Exemples de code pour soumettre une tâche de génération vidéo (POST)

* **HTTP Method**: `POST`
* **En-tête d’authentification** : `Authorization: Bearer sk-your_token_here`
* **Content-Type**: `application/json`

### A. Image vers vidéo classique (pilotée par la première image)
Fournissez 1 image comme première image de la vidéo ; le modèle génère une dynamique réaliste et des mouvements de caméra naturels selon votre prompt.

**Appel via l’interface compatible OpenAI :**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "La jeune fille à l’image tourne la tête et sourit doucement tandis que la brise soulève ses cheveux, feuillages ondoyants, éclairage cinématographique réaliste",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5,
    "generate_audio": true
  }'
```

**Appel via le point de terminaison natif officiel Vidu :**
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "La jeune fille à l’image tourne la tête et sourit doucement tandis que la brise soulève ses cheveux, feuillages ondoyants, éclairage cinématographique réaliste",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "duration": 5,
    "audio": true
  }'
```

### B. Génération vidéo par référence multi-sujets et entrée audio (reference2video)
Transmettez une ou plusieurs images de référence de sujet/personnage, ainsi que des liens audio de référence via `audios` (compatible OpenAI) ou `sounds` (natif Vidu) pour guider les actions et l’ambiance sonore.

**Appel via l’interface compatible OpenAI :**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "En reprenant l’apparence du personnage de l’image 1, danse à l’épée dans une forêt de bambous traditionnelle, mouvements fluides synchronisés au rythme musical",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "audios": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p"
  }'
```

**Appel via le point de terminaison natif officiel Vidu :**
```bash
curl -X POST https://{{domain}}/ent/v2/reference2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "En reprenant l’apparence du personnage de l’image 1, danse à l’épée dans une forêt de bambous traditionnelle, mouvements fluides synchronisés au rythme musical",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "sounds": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p",
    "off_peak": true
  }'
```

---

## 2. Interrogation pour récupérer les résultats de la tâche (GET)

* **Point de terminaison d’interrogation natif officiel** : `/ent/v2/tasks/{id}/creations`
* **Point de terminaison d’interrogation compatible OpenAI** : `/v1/video/generations/{task_id}` ou `/v1/tasks/{task_id}`

### Exemple d’appel
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Dictionnaire complet des paramètres

| Paramètre compatible OpenAI | Paramètre natif officiel Vidu | Type | Requis | Par défaut | Description et limites |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `string` | **Oui** | - | Nom du modèle de génération vidéo, ex. `viduq4-preview`. |
| `images` / `image_urls` | `images` | `array` | **Oui** | - | Tableau d’URL d’images de référence. 1 image pour la première image (`img2video`) ou 1 à plusieurs pour les références de sujet (`reference2video`). (Remarque : `viduq4-preview` ne prend pas en charge les images début-fin) |
| `prompt` | `prompt` | `string` | Non | - | Texte décrivant l’action visuelle et les mouvements de caméra. |
| `audios` | `sounds` | `array` | Non | - | Tableau d’URL audio de référence (exclusif à `reference2video`). |
| `resolution` | `resolution` | `string` | Non | `"540p"` | Résolution vidéo : `"540p"`, `"720p"` ou `"1080p"`. |
| `ratio` | `aspect_ratio` | `string` | Non | `"16:9"` | Ratio d’aspect vidéo : `"16:9"`, `"9:16"` ou `"1:1"`. |
| `duration` | `duration` | `integer` | Non | `5` | Durée générée (secondes) : 3, 5, 8, etc. |
| `generate_audio` | `audio` | `boolean` | Non | `false` | `true` générer effets sonores et musique / `false` muet. |
| - | `off_peak` | `boolean` | Non | `false` | `true` génération en heures creuses (coût réduit) / `false` priorité normale. |
| `seed` | `seed` | `integer` | Non | - | Entier de graine aléatoire (`0` ou omis = aléatoire, même valeur reproductible). |

---

## 4. Exemples de résultats renvoyés (200 OK)

* **Réponse officielle native à la soumission (POST)** :
```json
{
  "task_id": "1250000000-vidu999",
  "type": "img2video",
  "state": "created",
  "model": "viduq4-preview",
  "prompt": "La jeune fille à l’image tourne la tête et sourit...",
  "duration": 5,
  "created_at": "2026-10-12T11:24:00.000Z"
}
```

* **Réponse officielle native à l’interrogation (terminée) (GET)** :
```json
{
  "id": "1250000000-vidu999",
  "type": "img2video",
  "state": "success",
  "err_code": "",
  "err_msg": "",
  "creations": [
    {
      "id": "1250000000-vidu999_0",
      "url": "https://example.com/output/vidu_video.mp4",
      "cover_url": "https://example.com/output/vidu_cover.jpg"
    }
  ]
}
```
