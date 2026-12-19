# Vidéo PixVerse V7

Le modèle de génération vidéo PixVerse V7 (`pixverse-v7-jm`) prend en charge le texte-en-vidéo, l’image-en-vidéo par première image et la génération par référence multimodale (image / vidéo / audio) via le protocole asynchrone compatible OpenAI.

- **Compatible OpenAI** : Soumettre via `POST /v1/video/generations`, interroger via `GET /v1/video/generations/{task_id}` (ou `GET /v1/tasks/{task_id}`)

> [!NOTE]
> - **Paramètres par défaut et plages** : Par défaut `resolution: "720p"` (`480p`, `720p`, `1080p`, `2k` ; **`4k` non pris en charge**), `ratio: "16:9"` (`16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3` ; **`adaptive` non pris en charge**) et `duration: 5` (`4`–`60` secondes entières).
> - **Contraintes de mode et médias** : **La dernière image (`last_frame`) n’est pas prise en charge**. Le mode première image n’accepte qu’1 image et ne peut pas être mélangé avec des médias de référence. Dans `images`, 1 URL simple équivaut à `first_frame`, tandis que 2+ URL simples ou la présence de `videos`/`audios` équivalent à `reference_image` (pour une seule image de référence sans vidéo/audio, passez `{ "url": "...", "role": "reference_image" }` explicitement). Total des médias de référence ≤ 40 (images ≤ 30 ; vidéos ≤ 5 de 3–30 s chacune et ≤ 30 s au total ; audio ≤ 5 pistes de 3–30 s chacune et < 30 s au total ; l’audio seul est interdit). Les URL publiques doivent être directement téléchargeables sans authentification.
> - **Facturation et rétention** : Facturé selon `(durée générée + durée totale des vidéos de référence) × tarif de résolution` (première image, images et audio de référence gratuits). Avec `videos`, l’objet `usage` final inclut `input_video_duration`, `output_video_duration` et `duration` total. Les URL de résultat restent valides jusqu’à 72 heures ; téléchargez-les rapidement.

---

## 1. Soumettre une tâche vidéo (POST)

### A. Texte-en-vidéo
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Coucher de soleil en bord de mer, vagues contre les rochers, travelling latéral lent, éclairage cinématographique",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Image-en-vidéo (première image)
> Prend en charge uniquement 1 première image sans mélange avec des images, vidéos ou audios de référence (`last_frame` non pris en charge).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Le personnage se retourne et marche vers la caméra à la lumière naturelle du jour",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. Référence multimodale (Image + Vidéo + Audio)
> L’audio ne peut pas être envoyé seul et doit être associé à `images` ou `videos`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Reprendre le personnage de l’image de référence, suivre le mouvement de caméra de la vidéo et le rythme audio dans une rue nocturne pluvieuse",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. Interroger le résultat (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Référentiel des paramètres

| Paramètre | Type | Requis | Défaut | Description |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Oui** | - | ID du modèle, ex. `pixverse-v7-jm` |
| `prompt` | `string` | **Oui** | - | Texte d’invite (jusqu’à 20 000 caractères) |
| `images` / `image_urls` | `array` | Non | - | Première image (1) ou images de référence (≤ 30, URL publique ou Base64) ; 1 URL par défaut `first_frame`, 2+ ou avec `videos`/`audios` par défaut `reference_image` ; indiquez `role: "reference_image"` pour une image de référence seule ; `last_frame` non pris en charge |
| `videos` | `array` | Non | - | URL HTTP/HTTPS publiques des vidéos de référence (≤ 5, 3–30 s chacune, ≤ 30 s au total) |
| `audios` | `array` | Non | - | URL HTTP/HTTPS publiques des pistes audio (≤ 5, 3–30 s chacune, < 30 s au total ; doit accompagner `images` ou `videos`, non facturé) |
| `resolution` | `string` | Non | `"720p"` | Résolution : `480p`, `720p`, `1080p`, `2k` (`4k` non pris en charge) |
| `ratio` | `string` | Non | `"16:9"` | Format : `16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3` (`adaptive` non pris en charge) |
| `duration` | `integer` | Non | `5` | Durée générée en secondes entières (`4`–`60`) |
| `callback_url` | `string` | Non | - | URL webhook de fin asynchrone (HTTPS accessible publiquement) |

---

## 4. Exemples de réponse

**Soumission** : `{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**Terminé** (ex. sortie 8 s + vidéo de référence 6 s) :
```json
{
  "id": "vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b",
  "object": "video.generation",
  "status": "completed",
  "created": 1783819200,
  "data": [{ "url": "https://example.com/output/pixverse_v7.mp4" }],
  "usage": {
    "SR": 720,
    "ratio": "9:16",
    "input_video_duration": 6,
    "output_video_duration": 8,
    "duration": 14
  }
}
```

L’interrogation asynchrone peut renvoyer `"status": "failed"` même avec un code HTTP 200 ; consultez [Codes d’erreur de la passerelle et dépannage]({{error_codes_href}}).