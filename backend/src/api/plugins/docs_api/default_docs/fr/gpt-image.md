# Génération d’images GPT

Les exemples d’appel de ce guide suivent la **spécification officielle OpenAI Images**. Les points de terminaison et paramètres sont **100 % compatibles** avec la spécification officielle d’OpenAI : vous pouvez appeler directement via les SDK officiels OpenAI (par ex. les bibliothèques Python / Node.js `openai`) ou les paramètres natifs, ou profiter des extensions de la plateforme (telles que la transmission directe d’URL d’images web ou de tableaux multi-références) pour une intégration rapide sans modifier votre logique métier existante.

Références officielles : [API de génération d’images (Generate)](https://developers.openai.com/api/reference/resources/images/methods/generate?site_locale=en), [API d’édition d’images (Edit)](https://developers.openai.com/api/reference/resources/images/methods/edit?site_locale=en).

---

## 1. Points de terminaison de base (Endpoint)

* **Texte-vers-image (Generations)** : `POST https://{{domain}}/v1/images/generations`
* **Édition d’images et retouche locale (Edits)** : `POST https://{{domain}}/v1/images/edits`
* **Authentification** : `Authorization: Bearer sk-your_token`
* **Format de requête** : `application/json` (recommandé, prend en charge la transmission directe d’URL d’images web) ou `multipart/form-data` (envoi binaire officiel de fichiers)

---

## 2. Modèles recommandés (Models)

| ID du modèle | Caractéristiques et positionnement | Scénarios recommandés |
| :--- | :--- | :--- |
| `gpt-image-2.5-flare` | **Modèle principal recommandé**. Vitesse maximale, coût optimal, détails fins et respect exceptionnel des instructions | Choix par défaut en production, adapté à la génération haute fréquence, aux illustrations courantes et aux applications interactives |
| `gpt-image-2.5-sunburst` | **Modèle phare haute fidélité**. Puissance de calcul maximale, micro-textures d’une finesse extrême et composition de scènes complexes au sommet | Visuels commerciaux haut de gamme, impression grand format, scènes complexes et exigences strictes sur les textures |
| `gpt-image-2` | Modèle de base classique de génération précédente, bonne rétrocompatibilité | Flux de travail hérités et compatibilité avec les systèmes métier existants |

---

## 3. Tableau récapitulatif des résolutions standard (Size & Aspect Ratio)

Les points de terminaison prennent en charge les ratios prédéfinis officiels ainsi que les dimensions personnalisées ; vous pouvez utiliser directement les résolutions ci-dessous sans calcul manuel de multiples :

| Type de format | Ratio d’aspect | 1K Standard (Recommandé par défaut) | 2K Haute Définition | 4K Ultra-HD (Qualité maximale) | Cas d’usage typiques |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Carré** | `1:1` | `1024x1024` | `2048x2048` | `2880x2880` | Avatars, visuels produits principaux, créations carrées |
| **Paysage large / Vidéo** | `16:9` | `1280x720` | `2048x1152` | `3840x2160` | Fonds d’écran de bureau, miniatures vidéo, présentations |
| **Portrait mobile / Affiche** | `9:16` | `720x1280` | `1152x2048` | `2160x3840` | Fonds d’écran mobiles, couvertures vidéo courtes, affiches verticales |
| **Paysage classique** | `4:3` | `1024x768` | `2048x1536` | `3264x2448` | Tablettes, écrans paysages traditionnels |
| **Portrait classique** | `3:4` | `768x1024` | `1536x2048` | `2448x3264` | Fiches produits e-commerce, visuels illustrés pour réseaux sociaux |
| **Paysage photo reflex** | `3:2` | `1536x1024` | `2048x1360` | `3504x2336` | Photographie reflex, mises en page éditoriales et doubles pages |
| **Portrait photo reflex** | `2:3` | `1024x1536` | `1360x2048` | `2336x3504` | Photographie de portrait, couvertures de livres |
| **Cinéma ultra-large** | `21:9` | `1344x576` | `2016x864` | `3840x1648` | Bannières cinémascope, fonds d’écran ultra-larges |
| **Composition adaptative** | `auto` | Déduit intelligemment par le modèle selon la sémantique du prompt | - | Création polyvalente libre |

> [!TIP]
> **Règles de résolution personnalisée** : vous pouvez passer n’importe quel format `WIDTHxHEIGHT` (par ex. `1536x864`), à condition de respecter :
> 1. **Multiples de 16** : la largeur et la hauteur doivent toutes deux être des multiples entiers de 16 ;
> 2. **Limites de ratio d’aspect** : le ratio entre le côté long et le côté court doit être compris entre `1:3` et `3:1` (soit `0.33 <= W/H <= 3.0`) ;
> 3. **Plage totale de pixels** : le nombre total de pixels doit être compris dans `[655,360, 8,294,400]`, avec un côté maximal de `3840` (les dimensions de niveau 4K dépassant `2560x1440` demandent un temps de calcul légèrement plus long).

---

## 4. Description des paramètres de requête principaux

| Paramètre | Type | Requis | Valeur par défaut | Description détaillée et recommandations |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Oui** | - | Nom du modèle ; recommandés : `gpt-image-2.5-flare`, `gpt-image-2.5-sunburst` (ancienne version : `gpt-image-2`) |
| `prompt` | `string` | **Oui** | - | Description textuelle de la scène, du style artistique, de l’éclairage et de la composition (jusqu’à environ 32 000 caractères) |
| `size` | `string` | Non | `auto` | Résolution de sortie ; vous pouvez passer une valeur prédéfinie du tableau ci-dessus (par ex. `1024x1024`, `3840x2160`) ou une dimension personnalisée conforme |
| `quality` | `string` | Non | `auto` | **Paliers de qualité d’image** :<br>• `auto` : sélection adaptative intelligente (par défaut) ;<br>• `low` : économique et ultra-rapide, pour ébauches et prototypage rapide ;<br>• `medium` : équilibré pour les interactions quotidiennes ;<br>• `high` : recommandé en production, détails riches et naturels ;<br>• `xhigh` / `max` : **qualité suprême exclusive à GPT-Image-2.5**, photoréalisme extrême, micro-textures et matériaux complexes pour l’impression commerciale. |
| `background` | `string` | Non | `auto` | **Contrôle de la transparence de l’arrière-plan** :<br>• `auto` : détection automatique (par défaut) ;<br>• `transparent` : **génère un fond transparent** (sujet détouré), **doit être associé à `output_format="png"` ou `"webp"`** ;<br>• `opaque` : impose un arrière-plan de scène opaque. |
| `output_format` | `string` | Non | `png` | **Format d’encodage d’image** : `png` (sans perte / gère la transparence), `webp` (haute compression moderne / gère la transparence), `jpeg` (avec perte standard / sans transparence) |
| `output_compression` | `integer` | Non | `100` | **Taux de compression** : `0` à `100`, effectif uniquement pour `webp` ou `jpeg` ; plus la valeur est basse, plus le fichier est léger |
| `moderation` | `string` | Non | `auto` | **Stratégie de modération de contenu** : `auto` (filtrage de sécurité standard) ou `low` (filtrage assoupli pour réduire les faux positifs dans la création artistique ou l’anatomie médicale) |
| `n` | `integer` | Non | `1` | Nombre d’images générées par requête (`1` à `10`) |
| `response_format` | `string` | Non | `url` | **Format de retour** : `url` (lien d’image hébergé par la passerelle) ou `b64_json` (données encodées en Base64). La passerelle s’adapte automatiquement au fournisseur en amont et renvoie l’URL ou le Base64 selon ce paramètre |
| `image` | `file / string / array` | Non | - | **Uniquement pour `/v1/images/edits`** : image de base et images de référence. **Prend en charge une ou plusieurs images** (jusqu’à 16) :<br>• **Image unique** : passez une chaîne URL unique ou un fichier Form-Data unique ;<br>• **Images multiples** : passez un tableau d’URL d’images (par ex. `["https://...", "https://..."]`) ou plusieurs champs `-F "image=@file1" -F "image=@file2"` ;<br>• Alias compatibles : accepte également les tableaux `images` ou `image_urls`. |
| `mask` | `file / string` | Non | - | **Uniquement pour `/v1/images/edits`** : masque d’édition. Doit être un fichier PNG doté d’un canal Alpha où les zones transparentes (Alpha=0) indiquent la zone cible à repeindre |

---

## 5. Cas pratiques de génération texte-vers-image (Text-to-Image)

### A. Prise en main rapide (Appel minimal)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Un astronaute minimaliste debout sur la surface rouge de Mars, arrière-plan cosmique grandiose avec ciel étoilé et galaxie",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. Fond d’écran Ultra-HD 4K (16:9 + qualité maximale max)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-sunburst",
    "prompt": "Mégapole cyberpunk futuriste par une nuit pluvieuse, reflets de néons éclatants sur le bitume mouillé, dirigeables entre les gratte-ciel, détails ultra-fins",
    "size": "3840x2160",
    "quality": "max",
    "output_format": "png",
    "n": 1
  }'
```

### C. Sujet détouré sur fond purement transparent (Transparent Background)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Une icône de dossier en verre dépoli translucide 3D, design UI minimaliste et moderne, contours nets, fond entièrement transparent, sans ombres ni artefacts",
    "size": "1024x1024",
    "background": "transparent",
    "output_format": "png"
  }'
```

---

## 6. Édition d’images et retouche locale complète (Image Edits)

Prend en charge la transmission directe d’URL d’images web au format JSON (sans téléchargement de fichier) ainsi que l’envoi binaire officiel via Form-Data.

### A. Édition JSON mono-image / multi-images (transmission directe d’URL, jusqu’à 16 images)

Pour une seule image, passez une chaîne URL unique ; pour plusieurs images, passez un tableau d’URL afin de réaliser une fusion multi-images ou un transfert de style :

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": [
      "https://example.com/assets/character.png",
      "https://example.com/assets/cyberpunk_style.png"
    ],
    "prompt": "Conservez à l’identique les traits du visage et les caractéristiques du personnage, intégrez-le dans le style cyberpunk et la tenue de la deuxième image",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. Retouche locale par masque (Mask Inpainting)

Spécifiez un masque transparent via `mask` ; les pixels du canal transparent (Alpha=0) constituent la zone qui sera repeinte et remplacée :

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/my_avatar.png",
    "mask": "https://example.com/assets/mask_face.png",
    "prompt": "Ajoutez des lunettes de soleil aviateur réfléchissantes futuristes sur la zone du visage masquée, avec un éclairage naturel et réaliste",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### C. Form-Data officiel (envoi direct de fichiers binaires locaux)

Prend en charge l’envoi direct d’un seul `-F "image=@file.png"` ou de plusieurs fichiers `-F "image=@file1.png" -F "image=@file2.png"` :

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/my_avatar.png" \
  -F "mask=@/path/to/mask_face.png" \
  -F "prompt=Ajoutez des lunettes de soleil futuristes sur la zone masquée, avec un éclairage réaliste" \
  -F "size=1024x1024" \
  -F "quality=high" \
  -F "n=1"
```

---

## 7. Exemples de réponse (200 OK)

### Format de retour URL par défaut :
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_astronaut_gptimage25.png"
    }
  ]
}
```

### Format de retour Base64 (lorsque `"response_format": "b64_json"` est transmis dans la requête) :
```json
{
  "created": 1719441600,
  "data": [
    {
      "b64_json": "iVBORw0KGgoAAAANSUhEUgAABAAAAAQACAIAAAD..."
    }
  ]
}
```
