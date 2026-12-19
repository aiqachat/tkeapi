# 3D Volcengine

Compatible OpenAI : `POST /v1/3d/generations` ; chemin natif : `POST /api/v3/contents/generations/tasks`. [API Génération 3D](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## Aperçu des capacités

| Critère | Seed3D | Hyper3D | Hitem3D |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **Texte vers 3D** | ✗ (image unique uniquement) | ✓ (Prompt en anglais uniquement) | ✗ (image requise) |
| **Image unique vers 3D** | ✓ | ✓ | ✓ |
| **Multi-images / Multi-vues vers 3D** | ✗ | ✓ | ✓ |
| **Formats de sortie** | `glb` (défaut) / `obj` / `usd` / `usdz` | `glb` (défaut) / `obj` / `fbx` / `usdz`, etc. | `1=obj` (défaut) / `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **Facturation** | `usage.completion_tokens` (remboursé si échec / annulation en file) | Idem | Idem |

## Scénarios et exemples de requêtes

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D Image unique vers 3D (`doubao-seed3d-2-0-260328`)
> **Note** : Accepte une seule image uniquement ; le texte seul et le multi-images ne sont pas pris en charge.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. Hyper3D Texte / Image vers 3D (`hyper3d-gen2-260112`)
> **Note** : Prompt en anglais uniquement (ajoutez `images` pour 1 ou plusieurs vues) ; passez directement les champs racine sur le point d'entrée OpenAI.

```json
{
  "model": "hyper3d-gen2-260112",
  "prompt": "A futuristic cybernetic robotic cat figurine, studio lighting",
  "material": "PBR",
  "mesh_mode": "Quad",
  "subdivision_level": "high",
  "file_format": "glb",
  "bbox_condition": [100, 100, 100],
  "hd_texture": true,
  "seed": 42
}
```

### C. Hitem3D Multi-vues vers 3D (`hitem3d-2-0-251223`)
> **Note** : Prend en charge l'image unique et les vues multiples ; passez les champs racine côté OpenAI — les chaînes comme `"glb"` sont converties automatiquement en codes `1..5`.

```json
{
  "model": "hitem3d-2-0-251223",
  "images": [
    "https://example.com/front.png",
    "https://example.com/side.png",
    "https://example.com/back.png"
  ],
  "resolution": "1536",
  "face": 2000000,
  "request_type": 3,
  "file_format": "glb"
}
```

### D. Relais natif Volcengine (`/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed3d-2-0-260328",
    "content": [
      { "type": "image_url", "image_url": { "url": "https://example.com/object.png" } }
    ],
    "file_format": "glb",
    "subdivision_level": "medium"
  }'
```
* **Requête** : `GET /api/v3/contents/generations/tasks/{task_id}` · **Annulation** : `DELETE /api/v3/contents/generations/tasks/{task_id}` · **Liste** : `GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## Exemples de réponse

### Réponse compatible OpenAI (`GET /v1/3d/generations/{id}`)
```json
{
  "id": "cgt-20260401000000-abcde",
  "object": "3d.generation",
  "status": "completed",
  "created": 1775000000,
  "data": [{ "url": "https://example.com/output/model.zip" }],
  "usage": { "prompt_tokens": 0, "completion_tokens": 12000, "total_tokens": 12000 }
}
```

### Réponse native Volcengine (`GET /api/v3/contents/generations/tasks/{id}`)
```json
{
  "id": "cgt-20260401000000-abcde",
  "model": "doubao-seed3d-2-0-260328",
  "status": "succeeded",
  "content": { "file_url": "https://example.com/output/model.zip" },
  "usage": { "completion_tokens": 12000, "total_tokens": 12000 },
  "created_at": 1775000000,
  "updated_at": 1775000180
}
```
> Les liens de sortie ont une durée de validité limitée — téléchargez-les rapidement après achèvement (ou activez le stockage objet pour des URLs permanentes).

## Dictionnaire complet des paramètres

| Paramètre | Type | Portée | Description |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Commun | Requis, ID du modèle (compatible alias personnalisés et endpoints Ark `ep-xxx`) |
| `prompt` | `string` | Hyper3D | Prompt en anglais |
| `images` / `image_urls` | `array` | Commun | URLs d'images ou Base64 (1 max pour Seed3D, multiple pour Hyper3D/Hitem3D) |
| `file_format` | `string \| integer` | Commun | Seed3D : `glb` (défaut)/`obj`/`usd`/`usdz` ; Hyper3D : `glb` (défaut) etc. (`fileformat`/`ff` acceptés) ; Hitem3D : `1=obj` (défaut)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz` (chaînes mappées) |
| `subdivision_level` | `string` | Seed3D / Hyper3D | Niveau de subdivision : `low` / `medium` (défaut) / `high` (Hyper3D accepte `subdivisionlevel`/`sl`) |
| `seed` | `integer` | Hyper3D | Graine aléatoire |
| `material` | `string` | Hyper3D | Type de matériau, défaut `"PBR"` (`Shaded` / `All`, etc.) |
| `mesh_mode` | `string` | Hyper3D | Topologie du maillage, défaut `"Quad"` (`Raw`, etc.) |
| `quality_override` | `number` | Hyper3D | Nombre maximal personnalisé de faces |
| `addons` | `string` | Hyper3D | Options d'amélioration de texture, ex. `"HighPack"` |
| `use_original_alpha` | `boolean` | Hyper3D | Conserver la transparence Alpha, défaut `false` |
| `bbox_condition` | `integer[]` | Hyper3D | Contraintes englobantes, ex. `[100, 100, 100]` |
| `TAPose` | `boolean` | Hyper3D | Pose standard A/T-Pose, défaut `false` |
| `hd_texture` | `boolean` | Hyper3D | Textures haute définition (HD), défaut `false` |
| `resolution` | `string` | Hitem3D | Résolution, défaut `"1536"` (`"512"`/`"1024"`/`"1536"`/`"1536pro"`) |
| `face` | `integer` | Hitem3D | Nombre de faces cible, ex. `2000000` |
| `request_type` | `integer` | Hitem3D | Type de requête de génération, défaut `3` |
| `multi_images_bit` | `string` | Hitem3D | Masque binaire d'orientation multi-vues |
| `callback_url` | `string` | Commun | URL webhook de fin de tâche (HTTPS public requis) |
| `content` | `array` | Natif | Tableau multimodal natif `/api/v3/contents/generations/tasks` |

> Passez les champs au niveau racine côté OpenAI ; sur le chemin natif, placez les options Hyper3D / Hitem3D au format `--<flag> <valeur>` dans `content.text`.
