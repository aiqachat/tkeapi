# Génération d’images Kling

Compatible OpenAI : `POST /v1/images/generations`. Chemins natifs : `/v1/images/generations`, `/v1/images/omni-image`.

---

## 1. Exemples de code pour soumettre une tâche de génération d’images (POST)

* **HTTP Method**: `POST`
* **Chemin de requête** : `https://{{domain}}/v1/images/generations`
* **En-tête d’authentification** : `Authorization: Bearer sk-your_token`

### A. Texte-vers-image classique (avec contrôle du ratio et prompt négatif)

Vous pouvez contrôler le rendu généré en spécifiant le ratio, la résolution et un prompt négatif.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Rue animée d’une métropole par une nuit pluvieuse, reflets de néons sur la chaussée mouillée, style science-fiction réaliste, rendu cinématographique en basse lumière, résolution 4K",
    "negative_prompt": "basse qualité, flou, anatomie brisée, déformé, laid",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Image-vers-image et référence multi-sujets (Image-to-Image / Subject Image)

Passez `image` / `image_urls` pour l’image-vers-image ou la référence de sujet (1 image pour l’image-vers-image, plusieurs pour la référence de sujet).
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Redessinez le personnage de dessin animé de l’image 1 et intégrez-le dans l’arrière-plan tout en conservant la même posture",
    "image_urls": [
      "https://example.com/assets/cartoon_char.png",
      "https://example.com/assets/background_scene.png"
    ],
    "ratio": "3:4",
    "n": 1
  }'
```

---

## 2. Dictionnaire complet des paramètres

| Paramètre | Type | Requis | Valeur par défaut | Description et contraintes |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Oui** | - | Modèle de génération d’images, par ex. `kling-v3-omni`. |
| `prompt` | `string` | **Oui** | - | Prompt de description visuelle, jusqu’à 2 000 caractères. |
| `negative_prompt` | `string` | Non | - | Prompt négatif. |
| `ratio` / `aspect_ratio` | `string` | Non | `"1:1"` | Format d’image. Options : `"1:1"`, `"16:9"`, `"9:16"`, `"4:3"`, `"3:4"`. |
| `resolution` / `size` | `string` | Non | `"1k"` | Niveau de résolution : `"1k"` / `"2k"`. |
| `image` | `string / array` | Non | - | URL d’image de référence (chaîne ou tableau). |
| `image_urls` | `array` | Non | - | Tableau d’URL d’images de référence. |
| `n` | `integer` | Non | `1` | Nombre d’images à générer, généralement `1`–`4`. |
| `watermark` | `boolean` | Non | `false` | `true` avec filigrane / `false` sans filigrane. |
| `response_format` | `string` | Non | `"url"` | `"url"` ou `"b64_json"`. |

---

## 3. Exemple de résultat renvoyé (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_kling_city.png"
    }
  ]
}
```
