# Vidéo MAGI-2

Le modèle audiovisuel `magi-2` de Sand.ai prend en charge **la sortie 1080p, des durées entières de 4 à 30 s et l'audio synchronisé par défaut**, couvrant le texte-vers-vidéo, les images de début/fin et la référence multimodale (images, vidéos, audio).

* **Compatible OpenAI** : créer `POST /v1/video/generations`, suivre `GET /v1/video/generations/{task_id}` (ou `/v1/tasks/{task_id}`)
* **Natif Sand.ai** : créer `POST /v2/generations`, suivre `GET /v2/generations/{id}`
* **Compatible Ark** : créer `POST /compatible/ark/api/v3/contents/generations/tasks`, suivre `GET /compatible/ark/api/v3/contents/generations/tasks/{id}` (voir **[API native MAGI-2]({{doc:magi-native}})**)

> [!NOTE]
> * **Valeurs par défaut** : résolution fixe `1080p` (mise à l'échelle selon la surface en pixels ≈ `1920×1080`) ; `duration` entière `4`–`30` s ou `-1` adaptatif (défaut `5`) ; `generate_audio` / `generateAudio` à `true` par défaut.
> * **Médias** : URL `https://` publiques uniquement (≤ 10 images, ≤ 5 vidéos ≤ 30 s au total, ≤ 5 audios ≤ 30 s au total).
> * **Cadrage vs Multi-images** : passez 1 image ou `role: "first_frame"` / `"last_frame"` dans `images` pour les images clés ; ≥ 2 URL simples (ou `role: "reference_image"`) pour la référence multi-images.
> * **Sans `watermark`** : ne transmettez pas `watermark` ; les vidéos terminées renvoient des liens directs sans authentification.

---

## 1. Soumettre une tâche (POST)

* **POST**: `https://{{domain}}/v1/video/generations`
* **En-tête d'authentification** : `Authorization: Bearer sk-your_token_here`

### A. Texte-vers-vidéo
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Rue cyberpunk de Tokyo sous la pluie nocturne, néons reflétés sur l'\''asphalte mouillé, travelling lent avec bruit de pluie et circulation lointaine",
    "duration": 5,
    "ratio": "16:9",
    "resolution": "1080p",
    "generate_audio": true
  }'
```

### B. Première / dernière image
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Transition fluide d'\''un sommet enneigé à l'\''aube vers une mer de nuages dorés au coucher du soleil, montée douce de la caméra et vent léger",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "duration": 8,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

### C. Référence multimodale
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Conserver l'\''apparence du personnage et le mouvement de caméra de référence en longeant une promenade côtière en bois avec la mélodie ambiante",
    "images": ["https://example.com/character_1.png", "https://example.com/scene_ref.png"],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/bgm_ref.mp3"],
    "duration": 10,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

---

## 2. Interroger le résultat (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/task_01jxyz... \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Dictionnaire des paramètres

| Compatible OpenAI | Natif Sand.ai (`/v2/generations`) | Compatible Ark (`/compatible/ark/...`) | Type | Requis | Défaut | Description et limites |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `model` | `string` | **Oui** | - | ID du modèle, ex. `magi-2`. |
| `prompt` | `parts[type="text"].text` | `content[type="text"].text` | `string` | Cond. | - | Description de la scène et du mouvement (max 15 000 caractères ; requis en texte-vers-vidéo, optionnel sur Ark officiel avec médias/images clés, encore requis sur certains relais). |
| `images` / `image_urls` | `parts[type="reference_image"].image.url` | `content[type="image_url"]` (`role: "first_frame" \| "last_frame" \| "reference_image"`) | `array` | Non | - | URL ou objets `{url, role}` d'image (max 10 ; 1 = image initiale, prend en charge `first_frame` / `last_frame` / `reference_image`, ≥ 2 URL simples = référence multi-images). |
| `videos` | `parts[type="reference_video"].video.url` | `content[type="video_url"].video_url.url` | `array` | Non | - | URL de vidéos de référence (max 5 ; 2–30 s chacune, total ≤ 30 s). |
| `audios` | `parts[type="reference_audio"].audio.url` | `content[type="audio_url"].audio_url.url` | `array` | Non | - | URL audio de référence (max 5 ; total ≤ 30 s). |
| `duration` | `duration` | `duration` | `integer` | Non | `5` | Durée en secondes (entier `4`–`30` ou `-1` adaptatif). |
| `ratio` | `aspectRatio` | `ratio` | `string` | Non | `"16:9"` | Format : `"21:9"`, `"16:9"`, `"4:3"`, `"1:1"`, `"3:4"`, `"9:16"` ou `"adaptive"` (`w:h` accepté en natif). |
| `resolution` | `resolution` | `resolution` | `string` | Non | `"1080p"` | Résolution de sortie (`"1080p"` uniquement ; calculée par surface équivalente, ex. `21:9` ≈ `2206×946`). |
| `generate_audio` | `generateAudio` | `generate_audio` | `boolean` | Non | `true` | `true` générer l'audio / `false` muet. |
| `enhance_prompt` | `enhancePrompt` | `enhance_prompt` | `boolean` | Non | `false` | `true` activer / `false` désactiver l'enrichissement du prompt. |
| `seed` | `seed` | `seed` | `integer` | Non | `-1` | Graine aléatoire (`-1` aléatoire ou `0`–`4294967295`). |
| - | - | `omni_reference_task_type` | `string` | Non | - | Mode de référence multimodale (optionnel sur Ark, ex. `"auto"`). |
| `safety_identifier` | `safetyIdentifier` | `safety_identifier` | `string` | Non | - | Identifiant de sécurité utilisateur (1–64 ASCII imprimables sans espace, renvoyé tel quel à l'interrogation). |

---

## 4. Exemple de réponse

```json
{
  "id": "task_01jxyz1234567890",
  "object": "video.generation",
  "status": "completed",
  "created": 1796378400,
  "data": [{ "url": "https://cdn.example.com/videos/magi2_output.mp4" }]
}
```
