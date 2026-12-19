# Guide de l’API native Volcengine Ark

Si votre client utilise déjà les chemins de requête de Volcengine Ark, pointez l’URL de base vers cette plateforme et utilisez votre clé API de la plateforme — inutile de réécrire les requêtes au format OpenAI.

### 1. Chat et réponses natifs (Chat & Responses)
* **Point de terminaison Chat** : `/api/v3/chat/completions`
* **Point de terminaison Responses natif** : `/api/v3/responses`
* **Méthode de requête** : `POST`

Prend en charge les requêtes natives Volcengine Ark. Pour les spécifications des paramètres, consultez la [documentation officielle Volcengine Ark](https://www.volcengine.com/docs/82379/1298454). [API Chat et Responses](https://www.volcengine.com/docs/82379/1298454)

### 2. Génération d’images native (Image Generations)
* **Point de terminaison** : `/api/v3/images/generations`
* **Méthode de requête** : `POST`

Privilégiez l’édition rapide `doubao-seedream-5-0-flash-260915` ou l’édition haute précision `doubao-seedream-5-0-pro-260628` (toutes deux prennent en charge l’image unique haute précision, la décomposition en calques `layer_decomposition` et le canal alpha `background`). **Remarque : Flash et Pro ne prennent en charge que l’image unique (la génération de séries d’images / `sequential_image_generation` est strictement non prise en charge, toute configuration provoquera une erreur)** ; pour générer des séries d’images, utilisez `doubao-seedream-5-0-260128`. Les corps de requête par scénario figurent dans l’article « Génération d’images doubao-seedream ». [API de génération d’images](https://www.volcengine.com/docs/82379/1541523)

### 3. Tâches de génération vidéo natives (Video Studio)
* **Soumettre une tâche** : `/api/v3/contents/generations/tasks` (`POST`)
* **Consulter l’état de la tâche** : `/api/v3/contents/generations/tasks/{task_id}` (`GET`)
* **Annuler/supprimer une tâche** : `/api/v3/contents/generations/tasks/{task_id}` (`DELETE`)
* **Lister l’historique des tâches** : `/api/v3/contents/generations/tasks` (`GET`)

Privilégiez `doubao-seedance-2-5`. Valeurs de `role` dans `content` : `first_frame` / `last_frame` / `reference_image` / `reference_video` / `reference_audio`. [API de génération vidéo](https://www.volcengine.com/docs/82379/1520757)

2.5 : durée `4`–`30` ou `-1` ; pour le multimodal, utilisez `omni_reference_task_type` (`auto`/`edit`/`extend`) ; `output_format` vaut `mp4`/`mov`. L’édition exige `ratio=adaptive` et `duration=-1` ; la première image et la prolongation exigent `ratio=adaptive`. Les corps de requête par scénario figurent dans l’article « Génération vidéo Seedance ». Les modèles 2.0 et antérieurs sont détaillés à la fin de cette page.

```json
{
  "model": "doubao-seedance-2-5",
  "content": [
    {"type": "text", "text": "Le personnage de l’image de référence marche dans une rue après la pluie"},
    {"type": "image_url", "image_url": {"url": "https://example.com/ref.png"}, "role": "reference_image"}
  ],
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```

### 4. Synthèse vocale & Génération audio (TTS & Audio)
* **Audio Gen 1.5 (Sync)** : `/api/v3/contents/generations` (`POST`) — `doubao-seed-audio-1-5-261128` (Bearer) ; texte, réf. audio/image/vidéo, séparation de pistes (`separate_audio`), doublage 30 langues (`dubbing_video`) ; facturé/min sur `usage.duration_ms` (4 paliers, 0 si échec).
* **TTS 3.0 (Flux JSONL)** : `/api/v3/text-to-speech/{voice_id}/streaming` (`POST`) — `doubao-seed-tts-3.0` (`X-Api-Key` / Bearer) ; voix 3.0 dans le chemin, `instructions` et horodatages ; facturé aux caractères (Han=2, autres=1).
* **TTS 2.0 (SSE / Chunked)** : `/api/v3/tts/unidirectional/sse` · `/api/v3/tts/unidirectional` (`POST`) — auth `X-Api-Key`, modèle via `X-Api-Resource-Id` ou `model` ; trames JSON Base64.
* **Audio Gen 1.0 (Sync)** : `/api/v3/tts/create` (`POST`) — `seed-audio-1.0` (`X-Api-Key` / Bearer) ; citer `references` dans l'ordre via `@音频1`–`@音频3`, image incompatible avec voix/audio ; facturé en secondes (`original_duration`).

> [!TIP]
> Utilisez `/v1/audio/speech` pour obtenir directement le binaire audio ; exemples `curl`, paramètres et règles `@音频N` dans **[Doubao Audio & TTS]({{doc:volc-audio}})**.

### 5. API d’embeddings multimodaux (Multimodal Embeddings)
* **Point de terminaison** : `/api/v3/embeddings/multimodal` (`POST`)

Prend entièrement en charge le format de requête natif Volcengine Ark pour l’extraction de vecteurs de caractéristiques multimodaux (texte et image), avec facturation indépendante et précise des tokens texte et des tokens image par la passerelle.

### 6. Tâches de génération 3D natives (3D Generation)
* **Soumettre / Consulter / Annuler** : les points de terminaison natifs `/api/v3/contents/generations/tasks` (`POST`) et `/api/v3/contents/generations/tasks/{task_id}` (`GET`/`DELETE`) routent automatiquement selon le type de modèle ; les routes compatibles OpenAI sont `/v1/3d/generations` et `/v1/3d/generations/{task_id}`.
* **Modèles pris en charge** : `doubao-seed3d-2-0-260328` (image unique vers 3D), `hyper3d-gen2-260112` (texte / image vers 3D), `hitem3d-2-0-251223` (image / multi-vues vers 3D).
* **Paramètres clés** : `file_format` (`glb` / `obj` / `usd` / `usdz`), `subdivision_level` (`low` / `medium` / `high`), `seed`, `callback_url` ; le fichier généré est renvoyé dans `content.file_url` et facturé via `usage.completion_tokens`.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "content": [
    {"type": "image_url", "image_url": {"url": "https://example.com/object.png"}}
  ],
  "subdivision_level": "medium",
  "file_format": "glb"
}
```

> [!TIP]
> Voir la spécification OpenAI dans **[Génération 3D]({{doc:3d}})**, et les exemples Seed3D / Hyper3D / Hitem3D ainsi que le dictionnaire des paramètres dans **[3D Volcengine]({{doc:volc-3d}})**.
