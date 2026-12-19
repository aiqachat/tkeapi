# Génération d'images Seedream

Compatible OpenAI : `POST /v1/images/generations`. Chemin natif : `/api/v3/images/generations`. [Documentation officielle Seedream 5.5](https://docs.volcengine.com/docs/ark/seedream-5-5?lang=zh) · [Image Generation API](https://www.volcengine.com/docs/82379/1541523)

> [!IMPORTANT]
> **Différences clés des modèles** :
> * **Seedream 5.5 (`doubao-seedream-5-5-261028`)** [Dernier fleuron] : **Cohérence d'édition multi-tours** renforcée, **RGBA transparent natif** en texte-vers-image et multi-références (jusqu'à 10 images standard, sans canal alpha requis), **décomposition fine en calques** (1 fond + jusqu'à **99** calques via `layer_decomposition_options.max_images`) et **OCR enrichi** (`text_recognition: true`). Par défaut : `output_format: "png"`, `background: "auto"`. **Pas de génération en groupe (`n > 1`), recherche web ni streaming**.
> * **Seedream 5.0 Flash (`doubao-seedream-5-0-flash-260915`)** [Rapide] / **5.0 Pro (`doubao-seedream-5-0-pro-260628`)** : Image unique, édition interactive, décomposition (1 fond + jusqu'à 16 calques), fond transparent (1 seul PNG RGBA en entrée). Par défaut : `output_format: "jpeg"`, `background: "opaque"`. **Pas de groupe, OCR, recherche web ni streaming**.
> * **Seedream 5.0 Lite (`doubao-seedream-5-0-260128`) / 4.5 (`doubao-seedream-4-5-251128`)** [Groupe] : **Génération en groupe (`n: 2~15`)**, recherche web (5.0 Lite) et streaming ; sans calques, RGBA ni OCR.

---

## 1. Exemples de requêtes (POST)

* **Chemin** : `https://{{domain}}/v1/images/generations`
* **Auth** : `Authorization: Bearer sk-your_token`

### A. Image unique (Seedream 5.5 / 5.0 Flash recommandé)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Un Shiba Inu en tenue festive rouge sous des lanternes rouges célébrant le Nouvel An, illustration chaleureuse",
    "size": "2K",
    "watermark": false
  }'
```

### B. Génération en groupe (5.0 Lite / 4.5 uniquement)

Passez `n` (2–15) ; la passerelle traduit automatiquement en `sequential_image_generation: "auto"` et `sequential_image_generation_options: {"max_images": n}`. **Non pris en charge sur 5.5 / 5.0 Flash / 5.0 Pro**.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-0-260128",
    "prompt": "Bande dessinée en 4 cases d’un chaton explorant une forêt magique, illustration douce",
    "size": "2K",
    "n": 4,
    "watermark": false
  }'
```

### C. Image-vers-image / Édition cohérente multi-tours

5.5 / 5.0 Flash / 5.0 Pro acceptent 1–10 images de référence (dont `<bbox>x1 y1 x2 y2</bbox>`) ; 5.0 Lite / 4.5 en acceptent 1–14. Avec **Seedream 5.5**, privilégiez des images RGB et `background: "opaque"` pour maximiser la stabilité sur plusieurs tours.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Ajoute des lunettes de soleil rondes vintage au sujet tout en conservant le visage, la coiffure, les vêtements, l’arrière-plan et la composition",
    "image": [
      "https://example.com/assets/portrait_round1.png"
    ],
    "size": "2K",
    "output_format": "png",
    "background": "opaque",
    "watermark": false
  }'
```

### D. Image RGBA transparente native (`background: "transparent"`)

* **Seedream 5.5** : Prend en charge **texte-vers-RGBA** et **image-vers-RGBA** (jusqu'à 10 références standard sans transparence préalable).
* **Seedream 5.0 Flash / Pro** : 1 seul PNG transparent en entrée.
* Avec `background: "transparent"`, `output_format` doit obligatoirement être **`png`** (`jpeg` renvoie une erreur).

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Présentoir acrylique transparent style collage de Noël avec fine bordure blanche, fond transparent",
    "size": "2K",
    "output_format": "png",
    "background": "transparent",
    "watermark": false
  }'
```

### E. Décomposition fine en calques et OCR enrichi (`layer_decomposition`)

* **Seedream 5.5** : 1 image → **1 fond (`z_index=0`) + jusqu'à 99 calques PNG transparents**. Réglez `layer_decomposition_options.max_images` (`2–100`, défaut `30`) et `text_recognition: true` pour obtenir l'OCR enrichi des calques de texte régulier.
* **Seedream 5.0 Flash / Pro** : 1 fond + jusqu'à 16 calques ; sans `layer_decomposition_options` ni OCR.
* Remarque : Ne passez **pas** `background` lors d'une décomposition (erreur). `output_format` s'applique uniquement au fond ; les calques sont toujours en PNG transparent et `size` vaut `auto` par défaut.

```json
{
  "model": "doubao-seedream-5-5-261028",
  "prompt": "Sépare le titre, l'illustration principale et les éléments décoratifs en calques distincts et complète le fond naturellement",
  "image": "https://example.com/poster.png",
  "layer_decomposition": true,
  "layer_decomposition_options": {
    "max_images": 30,
    "text_recognition": true
  },
  "size": "auto",
  "output_format": "png",
  "watermark": false
}
```

---

## 2. Dictionnaire des paramètres

| Paramètre | Type | Requis | Défaut | Description |
| :--- | :--- | :--- | :--- | :--- |
| `model` | string | **Oui** | - | `doubao-seedream-5-5-261028`, `doubao-seedream-5-0-flash-260915`, `doubao-seedream-5-0-pro-260628`, `doubao-seedream-5-0-260128` |
| `prompt` | string | Conditionnel | - | Description ou instruction (facultatif pour décomposition auto) |
| `image` / `image_urls` | string / array | Non | - | URL ou Base64 en minuscules (`data:image/png;base64,...`). 5.5/5.0 : 1–10 images (≤30 Mo, `[196, 6000×6000]`) ; calques : 1 `png/jpeg` (`[512×512, 6000×6000]`) ; Lite/4.5 : 1–14 |
| `size` / `resolution` | string | Non | `"2K"` (`"auto"` calques) | Mode 1 : `1K`/`1.5K`/`2K` (calques + `auto` ; Lite `2K`/`3K`/`4K`). Mode 2 (génération uniquement) : `LxH` en pixels (`[921600, 4624220]`, ratio `[1/16, 16]`) |
| `n` | integer | Non | `1` | Nombre d'images (1–15). `n > 1` réservé à 5.0 Lite / 4.5 |
| `sequential_image_generation` | string | Non | `"disabled"` | `"auto"` / `"disabled"` (Lite / 4.5 uniquement) |
| `sequential_image_generation_options` | object | Non | - | Ex. `{"max_images": 4}` (Lite / 4.5 uniquement) |
| `layer_decomposition` | boolean | Non | `false` | `true` activer décomposition en calques / `false` génération standard (5.5 : 1 fond + ≤99 calques ; 5.0 Flash/Pro : ≤16 calques) |
| `layer_decomposition_options` | object | Non | - | **Seedream 5.5 uniquement** : `max_images` (integer, `[2, 100]`, défaut `30`, fond et calques inclus) ; `text_recognition` (boolean : `true` activer / `false` désactiver OCR texte enrichi, défaut `false`) |
| `background` | string | Non | 5.5:`"auto"`<br>5.0:`"opaque"` | `auto` / `transparent` / `opaque`. **Génération uniquement** (erreur en décomposition) ; `transparent` impose `output_format: "png"` |
| `output_format` | string | Non | 5.5:`"png"`<br>5.0:`"jpeg"` | `png` / `jpeg` (fond uniquement en décomposition) |
| `response_format` | string | Non | `"url"` | `url` (valide 24h) ou `b64_json` |
| `watermark` | boolean | Non | `true` | `true` filigrane IA en bas à droite / `false` sans filigrane |
| `web_search` | boolean | Non | `false` | `true` activer / `false` désactiver recherche web (**5.0 Lite uniquement** ; non supporté sur 5.5 / 5.0 Flash / Pro) |
| `stream` | boolean | Non | `false` | `true` streaming / `false` en une fois (5.0 Lite / 4.5 uniquement ; non supporté sur 5.5 / 5.0 Flash / Pro) |
| `seed` | integer | Non | - | Entier de graine aléatoire (omis = aléatoire, même valeur reproductible) |

---

## 3. Réponse et OCR enrichi

* **Standard** : `data[].url` (valide 24h) ou `data[].b64_json`.
* **Calques** : Tableau trié par `z_index` (`0` = fond ; autres = PNG transparents avec `bounding_box.absolute` et `normalized` `[0, 1000]`).
* **OCR enrichi (Seedream 5.5 uniquement)** : Les calques de texte régulier retournent `data[].text_recognition` (`text`, `lines[].bounding_box`, `lines[].runs[]` avec `text` et `style` : `similar_font_family`, `foreground_color`, `bold`, `italic`, `underline`, `strikethrough`, `shadow`, `translucent`).

---

## 4. Matrice comparative

| Capacité | Seedream 5.5 (Nouveau) | Seedream 5.0 Flash | Seedream 5.0 Pro | Seedream 5.0 Lite | Seedream 4.5 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Model ID** | `doubao-seedream-5-5-261028` | `doubao-seedream-5-0-flash-260915` | `doubao-seedream-5-0-pro-260628` | `doubao-seedream-5-0-260128` | `doubao-seedream-4-5-251128` |
| **Image unique** | ✅ | ✅ | ✅ | ✅ | ✅ |
| **Groupe (`n > 1`)** | ❌ (n=1) | ❌ (n=1) | ❌ (n=1) | ✅ (≤15) | ✅ (≤15) |
| **Références** | 1–10 | 1–10 | 1–10 | 1–14 | 1–14 |
| **RGBA (Texte)** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **RGBA (Image)** | ✅ (≤10 standard) | ⚠️ 1 PNG RGBA | ⚠️ 1 PNG RGBA | ❌ | ❌ |
| **Calques** | ✅ (1 + ≤99) | ✅ (1 + ≤16) | ✅ (1 + ≤16) | ❌ | ❌ |
| **Max calques (`max_images`)** | ✅ (2–100, déf. 30) | ❌ | ❌ | ❌ | ❌ |
| **OCR enrichi** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **Recherche / Streaming** | ❌ / ❌ | ❌ / ❌ | ❌ / ❌ | ✅ / ✅ | ❌ / ✅ |
| **Format / Fond par défaut** | `png` / `auto` | `jpeg` / `opaque` | `jpeg` / `opaque` | `jpeg` / — | `jpeg` / — |
