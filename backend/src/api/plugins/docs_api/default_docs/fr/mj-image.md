# Génération d’images Midjourney

Compatible OpenAI : `POST /v1/images/generations`. [Paramètres officiels Midjourney](https://docs.midjourney.com/hc/en-us/articles/32859204029709-Parameter-List)

> [!IMPORTANT]
> **À lire impérativement avant l’intégration** :
> * **Remplacement du nom de modèle** : `MJ-v7`, `MJ-v8.1` et `MJ-v8.2` dans ce guide sont **uniquement des noms d’exemple** ; lors de vos appels, remplacez-les par les véritables ID de modèle figurant dans « Place des modèles / Liste des modèles disponibles » sur la plateforme.
> * **Génération fixe de 4 images** : chaque requête génère et renvoie systématiquement **4** URL d’images candidates en grille 2×2 (tableau `data`) ; la personnalisation du nombre d’images par requête n’est pas prise en charge.
> * **Paramètres définis dans le prompt** : il n’est pas possible de spécifier directement une résolution en pixels arbitraire ; le ratio (`--ar`), la qualité (`--q`), les références de style/sujet (`--sref` / `--oref`), etc. se contrôlent via les suffixes en fin de texte du `prompt`.

---

## 1. Exemples d’appels de génération d’images (POST)

* **Chemin de requête** : `https://{{domain}}/v1/images/generations`
* **En-têtes de requête** : `Authorization: Bearer sk-your_token`, `Content-Type: application/json`

### ① Texte vers image
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MJ-v7",
    "prompt": "Futuristic cyberpunk city at night, neon lights, flying drones, rainy street --ar 16:9 --q 2"
  }'
```

### ② Image vers image (référence par image unique)
Prend en charge 1 image de référence de base par requête (JPEG/PNG/WEBP, ≤10 Mo), transmise via le champ `image`, avec `--iw 0-3` (par défaut `1`) pour ajuster le poids de l’image de référence :
```json
{
  "model": "MJ-v7",
  "image": "https://example.com/reference.png",
  "prompt": "Exemple de prompt --ar 16:9 --iw 1.5"
}
```

### ③ Référence multi-images (Sujet / Composition / Couleur)
Placez plusieurs URL d’images directement au tout début de `prompt` (séparées par des espaces), associées à `--iw` pour contrôler l’intensité de leur influence sur le résultat :
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/1.png https://example.com/2.png Deux personnes en train de danser --ar 16:9 --q 2 --iw 1.5"
}
```

### ④ Images de référence de style multiples (`--sref`)
Permet d’hériter du style global de plusieurs images (palette de couleurs, coups de pinceau, rendu caméra, textures, etc.). Séparez plusieurs URL par des espaces et utilisez `--sw` (`0`–`1000`, `100` par défaut) pour contrôler l’intensité du style :
```json
{
  "model": "MJ-v8.1",
  "prompt": "A luxury electric SUV driving through a futuristic smart city, cinematic advertising photography --ar 16:9 --q 2 --sref https://example.com/style_car_ad_01.jpg https://example.com/style_neon_city_02.jpg https://example.com/style_lighting_03.jpg --sw 300"
}
```

### ⑤ Référence universelle : cohérence de personnage / objet (`--oref`, `MJ-v7` uniquement)
Permet de préserver la cohérence de personnes, personnages d’IP, objets, véhicules, etc. `--oref` n’accepte qu’**une seule** URL d’image de référence, associée à `--ow` (`1`–`1000`, défaut `100`) pour régler l’intensité. Pris en charge uniquement sur `MJ-v7` ; `MJ-v8.1` et `MJ-v8.2` ne prennent en charge ni `--cref` ni `--oref` (et sous `MJ-v7`, `--oref` est incompatible avec `--q 4`) :
```json
{
  "model": "MJ-v7",
  "prompt": "A young female sci-fi explorer standing in a desert alien planet, wearing a white futuristic spacesuit, cinematic lighting, ultra detailed --ar 9:16 --q 2 --oref https://example.com/character_front.jpg --ow 100"
}
```

### ⑥ Combinaison image de référence de contenu + image de référence de style
Les URL d’images au début de `prompt` servent de **référence de contenu/sujet** (intensité contrôlée par `--iw`), tandis que celles après `--sref` servent de **référence de style** (intensité contrôlée par `--sw`) :
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/product_reference_01.jpg https://example.com/product_reference_02.jpg A premium wireless headphone floating above a reflective black surface, commercial product photography, dramatic studio lighting --ar 1:1 --q 2 --iw 1.3 --sref https://example.com/style_luxury_ad_01.jpg https://example.com/style_black_gold_02.jpg --sw 250"
}
```

### ⑦ Combinaison référence universelle + référence de style (`--oref` + `--sref`, `MJ-v7` uniquement)
Idéal pour générer de façon cohérente des personnages de mini-séries, humains virtuels, personnages d’anime ou égéries de marque ; combinez `--oref` (une image de référence de sujet/personnage + `--ow`) avec `--sref` (plusieurs images de style + `--sw`) (`MJ-v7` uniquement) :
```json
{
  "model": "MJ-v7",
  "prompt": "A handsome young male fantasy warrior walking through a burning battlefield, heroic pose, detailed armor, cinematic composition --ar 16:9 --q 2 --oref https://example.com/hero_face_01.jpg --ow 100 --sref https://example.com/style_epic_fantasy_01.jpg https://example.com/style_movie_color_02.jpg --sw 200"
}
```

---

## 2. Paramètres et capacités

### 2.1 Champs du corps de requête
| Paramètre | Type | Requis | Description |
| :--- | :--- | :---: | :--- |
| `model` | `string` | **Oui** | ID du modèle sur la plateforme (ex. `MJ-v7`, `MJ-v8.1`, `MJ-v8.2` ; référez-vous à la liste réelle des modèles de la plateforme) |
| `prompt` | `string` | **Oui** | Prompt textuel et suffixes de paramètres officiels (ex. `--ar 16:9 --q 2`) |
| `image` | `string / array` | Non | URL ou Base64 d’une image de référence unique (pour la référence multi-images, `--sref` et `--oref` (`MJ-v7` uniquement), placez les URL directement dans `prompt`) |

### 2.2 Ratios standards (`--ar`) et règles de résolution
Contrôlez les proportions de l’image via `--ar L:H` (rapport d’entiers irréductible ; les rapports décimaux non standards ne sont pas pris en charge et seront automatiquement arrondis au plus proche ; résolution native maximale d’environ 1,04 million de pixels) :
* `1:1` (carré par défaut, avatars/icônes) : `1024×1024` (`2048×2048` après agrandissement)
* `16:9` (fonds d’écran paysage/vidéo) : `1456×816` / `1024×576` (`2048×1152` après agrandissement)
* `9:16` (portrait mobile/flux verticaux) : `816×1456` / `576×1024` (`1152×2048` après agrandissement)
* `3:2` (photographie paysage) : `1344×896` / `1024×682` (`2048×1364` après agrandissement)
* `2:3` (affiches portrait) : `682×1024` (`1364×2048` après agrandissement)
* `4:3` : `1232×928` ; `4:5` (portrait standard) : `819×1024` (`1638×2048` après agrandissement) ; `21:9` (ultra-large) : `1024×432` (`2048×864` après agrandissement)

### 2.3 Matrice de compatibilité des paramètres Prompt par version
| Paramètre | Description | `MJ-v7` | `MJ-v8.1` | `MJ-v8.2` |
| :--- | :--- | :---: | :---: | :---: |
| `--ar` | Format d’image (ex. `--ar 16:9`) | ✅ | ✅ | ✅ |
| `--q` / `--quality` | Niveau de qualité de rendu | ✅ (`1,2,4`) | ✅ (`1,4`) | ✅ (`1,2,3,4`) |
| `--raw` / `--style raw` | Mode brut, atténue l’embellissement MJ par défaut | ✅ | ✅ | ✅ |
| `--hd` | Rendu HD natif 2K | ❌ | ✅ | ✅ |
| `--chaos` / `--c` | Aléatoire et diversité des résultats (`0`–`100`) | ✅ | ✅ | ✅ |
| `--seed` | Graine aléatoire pour reproduire des images | ✅ | ✅ | ✅ |
| `--stylize` / `--s` | Intensité de stylisation (`0`–`1000`, `250` par défaut) | ✅ | ✅ | ✅ |
| `--iw` | Poids de l’image de référence (`1` par défaut) | ✅ (`0`–`3`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) |
| `--no` | Exclure des éléments | ✅ | ✅ | ✅ |
| `--sref` | Images de référence de style (avec `--sw 0-1000`, `100` par défaut) | ✅ | ✅ | ✅ |
| `--oref` | Référence universelle (cohérence d’objet / personnage ; avec `--ow 1-1000`, défaut `100`, image unique, `MJ-v7` uniquement) | ✅ | ❌ | ❌ |
| `--cref` | Référence de personnage (obsolète, V6/Niji 6 uniquement ; utilisez `--oref` en V7, remplacé par Edit Model en V8.1/V8.2) | ❌ | ❌ | ❌ |
| `--stop` | Arrêter le rendu en cours de route | ✅ | ❌ | ❌ |
| `--tile` | Motifs répétables sans raccord | ✅ | ✅ | ✅ |
| `--exp` | Amélioration dynamique des contrastes | ✅ | ✅ | ✅ |
| `--weird` | Étrangeté surréaliste (`0`–`3000`) | ✅ | ✅ | ✅ |
| `--draft` | Mode brouillon | ✅ | ✅ (règles différentes) | ✅ |
| `::` | Pondération par segments multi-prompts | ✅ | ❌ | ❌ |

---

## 3. Exemple de résultat renvoyé (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/mj_1.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_2.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_3.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_4.png", "size": "1456x816" }
  ]
}
```
