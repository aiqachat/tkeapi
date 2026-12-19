# API de génération et d’édition d’images

Point de terminaison de génération d’images compatible OpenAI. Appelez-le selon les paramètres et exemples ci-dessous.

### 1. Génération d’images (Image Generations)
* **Chemin** : `/v1/images/generations`
* **Méthode de requête** : `POST`

#### Paramètres de requête principaux
| Paramètre | Type | Requis | Description |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Oui | Nom du modèle de génération d’images, par ex. `gpt-image-2.5-flare` (OpenAI), `doubao-seedream-5-0-flash-260915` (Volcengine), `qwen-image-3.0-pro` (Alibaba Qwen) |
| `prompt` | `string` | Oui | Invite textuelle décrivant l’image souhaitée |
| `n` | `integer` | Non | Nombre d’images à générer (`1` par défaut. Remarque : Volcengine Seedream 5.0 Flash / Pro ne prennent en charge qu’une seule image `n=1` ; utilisez `seedream-5.0-lite` ou 4.5 pour les séries d’images) |
| `size` | `string` | Non | Dimensions en pixels (ex. `1024x1024`, `1536x1024`, `1024x1536`, `auto`), alternative à `resolution` |
| `resolution` | `string` | Non | Niveau de résolution : `1k` / `2k` / `4k` (selon modèle), alternative à `size` |
| `response_format` | `string` | Non | `url` (par défaut) ou `b64_json`. La passerelle s’adapte automatiquement au fournisseur amont et renvoie les URL d’images ou les données Base64 demandées |
| `output_format` | `string` | Non | Format d’image : `png` / `jpeg` / `webp` |
| `watermark` | `boolean` | Non | `true` avec filigrane / `false` sans filigrane (par défaut du modèle si omis) |
| `web_search` | `boolean` | Non | `true` activer / `false` désactiver la recherche web (`false` par défaut ; effectif sur Volcengine/Gemini) |
| `ratio` | `string` | Non | Ratio d’aspect : `1:1` / `16:9` / `9:16` / `4:3` / `3:4` / `3:2` / `2:3` / `21:9` (effectif sur Gemini/Kling) |
| `image` | `string / array` | Non | URL ou tableau d’URL d’image(s) de référence pour l’image-vers-image (extension du protocole OpenAI permettant de passer directement des liens d’images web, unitaire ou multiple) |
| `image_urls` | `array` | Non | Tableau d’URL d’images de référence pour l’image-vers-image ; à utiliser pour spécifier plusieurs images de référence, doit être un tableau |

> Pour Alibaba Qwen Image (`qwen-image-3.0-pro`), consultez **[Génération d’images Qwen]({{doc:wan-image}})**.

#### Exemple d’appel Curl (Texte-vers-image)
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Un chat astronaute flottant dans l’espace, style cyberpunk réaliste",
    "size": "1024x1024",
    "n": 1
  }'
```

#### Exemple de réponse (retour direct d’URL d’image)
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_abc123.png"
    }
  ]
}
```

### 2. Édition d’images et retouche locale (Image Edits)
* **Chemin** : `/v1/images/edits`
* **Méthode de requête** : `POST`

Prend en charge l’envoi d’une image de base (`Image`) et d’un masque (`Mask`) avec un prompt pour l’effacement et la retouche locale. Compatible avec les deux méthodes suivantes :

#### A. Format JSON minimaliste (transmission directe d’URL d’image web)
Il s’agit d’une extension supplémentaire de la passerelle pour simplifier le développement. Au lieu de gérer des téléversements multipart complexes, vous pouvez transmettre directement l’URL web de l’image dans la charge utile JSON.
*Exemple d’appel :*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/base_image.png",
    "mask": "https://example.com/assets/mask_image.png",
    "prompt": "Ajoutez un bonnet en tricot rouge sur la zone masquée tout en gardant l’éclairage et les ombres cohérents avec l’arrière-plan",
    "size": "1024x1024",
    "n": 1
  }'
```

#### B. Format Form-Data standard OpenAI (envoi de fichier binaire local)
100 % compatible avec la spécification native officielle d’OpenAI, adapté aux clients téléversant directement des images locales.
*Exemple d’appel :*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/base_image.png" \
  -F "mask=@/path/to/mask_image.png" \
  -F "prompt=Ajoutez un bonnet en tricot rouge sur la zone masquée tout en gardant l’éclairage et les ombres cohérents avec l’arrière-plan" \
  -F "size=1024x1024" \
  -F "n=1"
```

### 3. Image-vers-image (Image-to-Image) et génération par référence multi-images
Vous pouvez passer des images de référence via `image` ou `image_urls` pour l’image-vers-image / la référence multi-images (`role` et `type` sont équivalents) :

* **Image-vers-image simple** (en ne passant qu’une seule image) :
  Utilisée comme image de référence unique pour la génération image-vers-image.
  *Exemple d’appel :*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Changez la couleur du pelage de ce chat en jaune doré, style réaliste",
    "image": "https://example.com/assets/cat.png"
  }
  ```

* **Génération par référence multi-images / sujet** (en passant plusieurs images) :
  Utilisées pour la référence multi-images / de sujet.
  *Exemple d’appel :*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Intégrez le personnage de l’image 1 dans la scène de rue cyberpunk de l’image 2",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/background.png"
    ]
  }
  ```

* **Déclaration explicite du rôle de l’image (optionnel)** :
  Si vous souhaitez préciser exactement l’usage de chaque image, passez les éléments sous forme d’objets contenant le champ `role` ou son équivalent `type` :
  *Exemple d’appel :*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Redessinez la scène en utilisant le personnage de l’image 1 comme référence",
    "image_urls": [
      {
        "url": "https://example.com/character.png",
        "type": "reference_image"
      }
    ]
  }
  ```
