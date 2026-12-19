# Génération d’images Gemini

Compatible OpenAI : `POST /v1/images/generations`. Chemin natif officiel : `POST /v1/models/{model}:generateContent` (compatible avec `/v1beta/models/{model}:generateContent`). [API de génération d’images](https://ai.google.dev/gemini-api/docs/image-generation?hl=zh-cn)

---

## 1. Exemples de code pour soumettre une tâche de génération d’images (POST)

* **HTTP Method**: `POST`
* **Chemin de requête** : `https://{{domain}}/v1/images/generations`
* **En-tête d’authentification** : `Authorization: Bearer sk-your_token`

### A. Texte-vers-image classique (avec contrôle du ratio et de la résolution)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Jardin japonais baigné de soleil avec des pétales de cerisier qui tombent, étang cristallin, jeux d’ombre et de lumière ultra-détaillés, style anime de Makoto Shinkai",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Image-vers-image / Génération par image de référence

Le moteur d’images Gemini prend en charge la transmission d’une URL directe d’image web ou de données `data:image/png;base64,...` pour effectuer une génération image-vers-image ou multi-références.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Rendez ce chat plus science-fiction dans la scène, ajoutez des yeux mécaniques lumineux, style cyberpunk réaliste",
    "image": "https://example.com/assets/my_cat.png",
    "ratio": "1:1",
    "resolution": "1k",
    "response_format": "url"
  }'
```

### C. Génération par référence multi-images

Pour transmettre plusieurs images de référence, utilisez le tableau `image_urls` (ou le tableau `image`). Idéal pour fusionner personnage + scène, style + sujet, etc.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Utilisez l’apparence du personnage de l’image 1 et le décor de café de l’image 2, style d’illustration unifié, lumière naturelle chaude",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/cafe_scene.png"
    ],
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

Prend également en charge les entrées mixtes en Base64 (combinables avec des URL dans un tableau) :

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Placez la personne de l’image 1 dans l’arrière-plan de l’image 2, en gardant un éclairage et des ombres cohérents",
    "image": [
      "https://example.com/person.png",
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg..."
    ],
    "ratio": "1:1",
    "resolution": "1k"
  }'
```

### D. Génération d’images enrichie par la recherche (Search Grounding)

Activez la recherche web pour assister la génération d’images avec des informations visuelles récentes.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Créez un rendu de design conceptuel d’un smartphone phare de 2026 doté d’un écran transparent",
    "google_search": true,
    "google_image_search": true,
    "ratio": "16:9",
    "resolution": "1k"
  }'
```

### E. Génération d’images au format natif officiel Gemini (POST /v1/models/{model}:generateContent)

Si votre application cliente (telle que Google GenAI SDK, ComfyUI, plugins de workflow, etc.) utilise la structure de requête native officielle de Google, appelez directement le point de terminaison officiel avec votre clé API de la plateforme :

```bash
curl -X POST https://{{domain}}/v1/models/gemini-3-pro-image:generateContent \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [
          { "text": "Jardin japonais baigné de soleil avec des pétales de cerisier qui tombent, jeux d’ombre et de lumière ultra-détaillés, style anime de Makoto Shinkai" }
        ]
      }
    ],
    "generationConfig": {
      "imageConfig": {
        "aspectRatio": "16:9",
        "imageSize": "1K"
      },
      "responseModalities": [
        "IMAGE"
      ]
    }
  }'
```

---

## 2. Dictionnaire complet des paramètres

| Paramètre | Type | Requis | Valeur par défaut | Description et contraintes |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Oui** | - | Par ex. `gemini-3.1-flash-image-preview`. |
| `prompt` | `string` | **Oui** | - | Prompt de description visuelle. |
| `image` | `string / array` | Non | - | URL d’image de référence ou Base64 (unique ou tableau). |
| `image_urls` | `array` | Non | - | Tableau d’URL d’images de référence ; alternative à `image`, recommandé pour plusieurs images. |
| `ratio` | `string` | Non | `"1:1"` | Ratio d’aspect : `"1:1"` / `"3:4"` / `"4:3"` / `"9:16"` / `"16:9"`. Prioritaire sur `size`. |
| `resolution` | `string` | Non | `"1k"` | Niveau de résolution : `"1k"` / `"2k"` / `"4k"`. Prioritaire sur `size`. |
| `size` | `string` | Non | - | Syntaxe compatible : avec deux-points (par ex. `"16:9"`) indique le ratio ; sans deux-points (par ex. `"1k"`) indique la résolution. **Ne passez pas de valeurs en pixels telles que `"1024x1024"`**. |
| `response_format` | `string` | Non | `"url"` | `"url"` ou `"b64_json"`. |
| `n` | `integer` | Non | `1` | Nombre d’images générées. |
| `google_search` | `boolean` | Non | `false` | `true` activer / `false` désactiver Google Search. |
| `google_image_search` | `boolean` | Non | `false` | `true` activer / `false` désactiver l’assistance par recherche d’images. |

---

## 3. Exemple de résultat renvoyé (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_gemini_garden.png"
    }
  ]
}
```
