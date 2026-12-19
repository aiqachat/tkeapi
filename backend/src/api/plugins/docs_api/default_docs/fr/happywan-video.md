# Vidéo HappyWan

Les modèles vidéo tout-en-un d'Alibaba Bailian `happywan` (standard) et `happywan-prime` (rapide) gèrent `480P`–`1080P`, jusqu'à `45s` avec audio, texte vers vidéo, images clés, référence multimodale, édition et extension. Réf. officielle : [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference).

- **Compatible OpenAI (recommandé)** : Soumettre `POST /v1/video/generations` ; interroger `GET /v1/video/generations/{task_id}` (ou `/v1/tasks/{task_id}`)
- **Passthrough natif Bailian** : Soumettre `POST /api/v1/services/aigc/video-generation/video-synthesis` (en-tête `X-DashScope-Async: enable`) ; interroger `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **Défauts & limites** : `1080P`, `duration: -1` (adaptatif, ou `2`–`45`), `ratio: "adaptive"`, `audio: true` (même tarif avec/sans audio), `output_format: "mp4"` ; max par appel : images ≤ 50, vidéos ≤ 10, audios ≤ 10.
> - **Exclusion & image unique** : Images début/fin (`first_frame` / `last_frame`) et références (`reference_*`) sont exclusives. Avec vidéos/audios ou `reference_task_type` (`reference` / `edit` / `extend`), une image unique devient `reference_image`.

---

## 1. Intégration compatible OpenAI (POST)

### A. Texte vers vidéo
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Un chaton court sur un toit au clair de lune, néons scintillant au loin, plan cinématographique",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. Images début/fin (avec dernière image)
> 1 URL = `first_frame`, 2+ URLs = `reference_image` ; précisez `role` pour début/fin.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Travelling fluide d un champ de fleurs vers un coucher de soleil doré sur les nuages",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. Référence multimodale (Image + Vidéo + Audio)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Mouvement de la vidéo 1 avec personnage de l image 1 et décor de l image 2, calé sur l audio 1",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. Édition & extension vidéo
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Transformer la vidéo 1 en stop-motion pâte à modeler en gardant mouvements et audio d origine",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **Extension** : réglez `reference_task_type` sur `"extend"`, gardez `ratio: "adaptive"` et envoyez uniquement `videos`.

---

## 2. Interrogation du résultat (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Paramètres

| Paramètre | Type | Requis | Défaut | Description |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Oui** | - | `happywan` (standard) ou `happywan-prime` (rapide) |
| `prompt` | `string` | Non | - | Prompt texte (requis sans `media`) |
| `images` / `image_urls` | `array` | Non | - | URL ou `{url, role}` (≤ 50 ; 1 URL = `first_frame`, 2+ = `reference_image`) |
| `videos` / `audios` | `array` | Non | - | URLs vidéo / audio de référence (≤ 10 chacun ; `reference_video` / `reference_audio`) |
| `reference_task_type` | `string` | Non | `"auto"` | `auto`, `reference`, `edit` (`duration=-1`, `ratio="adaptive"`), `extend` (`ratio="adaptive"`, `videos` seul) |
| `resolution` / `size` | `string` | Non | `"1080P"` | `480P`, `720P`, `1080P` |
| `ratio` | `string` | Non | `"adaptive"` | `adaptive`, `16:9`, `9:16`, `4:3`, `3:4`, `1:1`, `21:9` |
| `duration` | `integer` | Non | `-1` | `-1` (adaptatif) ou entier `2`–`45` s |
| `audio` / `generate_audio` | `boolean` | Non | `true` | `true` générer l'audio / `false` muet (même tarif) |
| `output_format` | `string` | Non | `"mp4"` | `mp4` ou `mov` |
| `return_last_frame` | `boolean` | Non | `false` | `true` renvoyer le lien JPEG de la dernière image / `false` ne pas renvoyer |
| `watermark` / `seed` | `bool/int` | Non | `false/-` | `watermark` : `true` avec filigrane / `false` sans ; `seed` : entier de graine aléatoire |

---

## 4. Passthrough natif Bailian (Migration SDK)

Clients DashScope SDK : **remplacez simplement la Base URL par `https://{{domain}}`** avec votre jeton (suivi via `GET /api/v1/tasks/{task_id}`) :

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "Scène street-dance avec personnage de l image 1 et mouvement de la vidéo 1",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. Exemples de réponse

**Soumission** : `{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**Terminé** :
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

L’interrogation asynchrone peut renvoyer `"status": "failed"` même avec un code HTTP 200 ; consultez [Codes d’erreur de la passerelle et dépannage]({{error_codes_href}}).
