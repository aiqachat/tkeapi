# Génération d’images Qwen

Compatible OpenAI : `POST /v1/images/generations`. Chemin natif : `/api/v1/services/aigc/multimodal-generation/generation`. [API de génération d’images](https://help.aliyun.com/zh/model-studio/qwen-image-generation-and-editing-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_2_0_0.4ef45598uDMl78)

> Référez-vous à la « Liste des modèles ouverts » de la plateforme pour les ID de modèle exacts. Sur le chemin compatible OpenAI, utilisez **`prompt` + `image` / `image_urls`** ; `messages`, `style` et `quality` ne sont pas pris en charge.

---

## 1. Intégration compatible OpenAI (POST)

* **Chemin** : `https://{{domain}}/v1/images/generations`
* **Authentification** : `Authorization: Bearer sk-your_token`

### A. Texte vers image

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Paysage urbain cyberpunk nocturne, reflets de néons, photoréalisme ultra-net, composition cinématographique",
    "size": "1024*1024",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Référence par image unique / Image vers image

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Le personnage de l’image de référence debout près de la fenêtre d’une bibliothèque regardant au loin, lumière naturelle cinématographique",
    "image": "https://example.com/assets/character_face.jpg",
    "size": "1024*1024",
    "n": 1
  }'
```

### C. Génération par référence multi-images

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Reprendre l’apparence du personnage de l’image 1 et l’atmosphère de l’image 2, style d’illustration unifié, lumière naturelle chaude",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/scene.png"
    ],
    "size": "1280*720",
    "n": 2
  }'
```

### D. Prompt négatif

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Paysage urbain cyberpunk nocturne, reflets de néons, photoréalisme ultra-net",
    "negative_prompt": "flou, basse qualité, déformé, filigrane",
    "size": "1024*1024",
    "n": 1
  }'
```

---

## 2. Dictionnaire des paramètres compatibles OpenAI

| Paramètre | Type | Requis | Description |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Oui | ex. `qwen-image-3.0-pro` |
| `prompt` | `string` | Oui | Description visuelle |
| `negative_prompt` | `string` | Non | Prompt négatif |
| `image` | `string / array` | Non | URL de l’image de référence ; chaîne unique ou tableau d’URL |
| `image_urls` | `array` | Non | Tableau d’URL de référence multi-images (équivalent au tableau `image` ; utilisez l’un ou l’autre) |
| `size` | `string` | Non | ex. `1024*1024`, `1280*720` ; `1024x1024` est automatiquement converti en `*` |
| `n` | `integer` | Non | Nombre d’images à générer, `1` par défaut |
| `response_format` | `string` | Non | `url` (défaut, lien image) ou `b64_json` (encodage Base64) |

---

## 3. Routes natives Alibaba Bailian (Aperçu)

| Capacité | Chemin |
| :--- | :--- |
| Soumission d’image | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Interrogation asynchrone | `GET /api/v1/tasks/{task_id}` |

Les requêtes contenant déjà la structure officielle `input` / `parameters` sont transmises telles quelles ; les tâches asynchrones nécessitent l’en-tête `X-DashScope-Async: enable`.

---

## 4. Exemple de réponse (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/qwen_img_1.png" },
    { "url": "https://example.com/output/qwen_img_2.png" }
  ]
}
```
