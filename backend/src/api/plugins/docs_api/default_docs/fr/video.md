# Interface de génération vidéo

Interface vidéo asynchrone compatible OpenAI `/v1/video/generations`. La plupart des modèles vidéo sont asynchrones : **soumettez d’abord une tâche**, puis **interrogez le résultat**.

### 1. Soumettre une tâche vidéo
* **Chemin** : `/v1/video/generations`
* **Méthode de requête** : `POST`

#### Paramètres principaux
| Paramètre | Type | Requis | Description |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Oui | Nom du modèle de génération vidéo, ex. `doubao-seedance-2-5`, `kling-v3-omni`, `happywan-prime`, `pixverse-v7-jm`, `wan3.0-video` (Alibaba Bailian) |
| `prompt` | `string` | Oui | Texte du prompt décrivant le mouvement et les visuels de la vidéo |
| `negative_prompt` | `string` | Non | Prompt négatif permettant d’exclure les éléments visuels indésirables |
| `images` / `image_urls` | `array` | Non | Tableau d’objets/URL d’images de référence (`image_urls` se comporte exactement comme `images`). Prend en charge les URL HTTP ou le Base64. 1 image sert généralement de première image, 2 images définissent les images de début et de fin, 3 images ou plus servent à la référence multi-images (Kling/Volcengine, etc.) |
| `videos` | `array` | Non | Tableau d’URL de vidéos de référence pour la génération vidéo vers vidéo ou le contrôle de mouvement (ex. référence vidéo Kling Omni / Bytefor) |
| `audios` | `array` | Non | Tableau d’URL audio de référence pour fournir une bande sonore ou un audio de référence (ex. Volcengine Ark / Bytefor, etc.) |
| `files` | `array` | Non | URL de fichiers de référence (Wan, etc. ; rôle par défaut `file`) |
| `links` | `array` | Non | URL de pages web de référence (Wan, etc. ; rôle par défaut `link`) |
| `resolution` | `string` | Non | Niveau de résolution : `480p` / `720p` / `1080p` / `2k` / `4k` (adaptation auto au fournisseur) |
| `ratio` | `string` | Non | Ratio d’aspect : `16:9` / `9:16` / `1:1` / `4:3` / `3:4` / `21:9` / `adaptive` (adaptatif ; `adaptive` requis en 1re image/édition/prolongation Seedance 2.5) |
| `duration` | `integer` | Non | Durée (secondes entières, ex. `5`, `10` ; Seedance 2.5 prend en charge `4`–`30` ou `-1` auto, 2.0 : `4`–`15` ou `-1`) |
| `generate_audio` | `boolean` | Non | `true` générer effets sonores/voix / `false` muet (par défaut du modèle si omis) |
| `watermark` | `boolean` | Non | `true` avec filigrane / `false` sans filigrane (`false` par défaut ; effectif sur Volcengine/Bailian/Kling/MiniMax) |
| `web_search` | `boolean` | Non | `true` activer / `false` désactiver la recherche web (`false` par défaut ; effectif sur Volcengine, etc.) |
| `seed` | `integer` | Non | Entier de graine aléatoire (ex. `12345`, même valeur reproductible ; `-1` ou omis = aléatoire) |

> Pour Alibaba Wan Video (`wan3.0-video`) et `files`/`links`, consultez **« Vidéo DashScope »** ; pour **[HappyWan]({{doc:happywan-video}})** (`happywan` / `happywan-prime`), consultez **« Vidéo HappyWan »** ; pour **[PixVerse V7]({{doc:pixverse-video}})** (`pixverse-v7-jm`), consultez **« Vidéo PixVerse »**.

#### Exemple de soumission de tâche
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedance-2-5-260628",
    "prompt": "Ouverture de grandes portes européennes classiques révélant un château fantastique au-dessus d’une mer de nuages, vue aérienne, détails 4K",
    "resolution": "1080p",
    "duration": 5
  }'
```

#### Réponse de soumission (obtenir le Task ID)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

### 2. Interroger le résultat de la tâche (Polling)
* **Chemin** : `/v1/video/generations/{task_id}` ou `/v1/tasks/{task_id}`
* **Méthode de requête** : `GET`

#### Exemple de réponse d’interrogation (génération réussie)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```

### 3. Annuler une tâche vidéo
* **Chemin** : `/v1/video/generations/{task_id}` ou `/v1/tasks/{task_id}`
* **Méthode de requête** : `DELETE`
* **Description** : annule une tâche non terminée. Pour ComfyUI sur ce site : la pré-déduction gelée n’est remboursée qu’après confirmation par le nœud que l’exécution est arrêtée et qu’aucune vidéo n’a encore été produite ; si la génération a déjà réussi, l’annulation échoue et la facturation s’applique normalement. Pour Volcengine Ark, utilisez la route native `DELETE /api/v3/contents/generations/tasks/{task_id}`

```bash
curl -X DELETE https://{{domain}}/v1/video/generations/video_task_abc123xyz789 \
  -H "Authorization: Bearer sk-your_token"
```

### 4. Spécification du rôle des images multimodales (images)
Pour la génération « Image vers vidéo » ou « Vidéo par référence multi-images », la passerelle propose une interface multimodale flexible compatible OpenAI. Vous pouvez transmettre une ou plusieurs images via `images` (ou `image_urls`) et définir le rôle de chaque image dans la génération vidéo (première image, dernière image, image de référence) de deux manières :

#### ① Mode d’inférence intelligente par nombre (mode minimaliste)
Si vous ne transmettez qu’une **liste de chaînes d’URL d’images simples**, la passerelle déduit automatiquement leur rôle selon le nombre d’images fournies :
* **1 seule image transmise** : automatiquement reconnue comme **première image de la vidéo (First Frame / Start Frame)**.
* **Exactement 2 images transmises** : la première est reconnue comme **première image (First Frame)** et la seconde comme **dernière image (Last Frame / End Frame)**.
* **3 images ou plus transmises** : toutes sont automatiquement reconnues comme **images de référence multi-images (Reference Image)**.

*Exemple d’appel :*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "Transition fluide de la première image vers la scène de style chinois ancien de la seconde image",
  "images": [
    "https://example.com/first_frame.png",
    "https://example.com/last_frame.png"
  ]
}
```

#### ② Mode de déclaration explicite des rôles (mode avancé)
Si vous souhaitez contrôler précisément le rôle de chaque image, ou désigner une image unique comme dernière image ou image de référence, écrivez les éléments du tableau sous forme d’**objets comportant un champ `role` (ou `type`)** :
* **Première image** : `"role": "first_frame"` ou `"role": "first"`
* **Image intermédiaire** : `"role": "middle_frame"` (mode de génération multi-images-clés, ex. Kling 4.0)
* **Dernière image** : `"role": "last_frame"`, `"role": "last"` ou `"role": "tail"` (privilégier `"last_frame"`)
* **Image de référence** : `"role": "refer_image"` ou `"role": "reference_image"`

*Exemple d’appel :*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "Un husky en train de courir",
  "images": [
    {
      "url": "https://example.com/dog_reference.png",
      "role": "reference_image"
    }
  ]
}
```
Transmettez les paramètres selon les conventions de rôle ci-dessus.