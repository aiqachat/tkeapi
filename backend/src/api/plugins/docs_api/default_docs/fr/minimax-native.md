# Guide de l’API vidéo native MiniMax

Si votre client utilise déjà les requêtes vidéo officielles de MiniMax, vous pouvez simplement pointer l’URL de base (Base URL) vers cette plateforme et continuer d’utiliser les chemins et champs natifs de MiniMax. [API de génération vidéo](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

### 1. Soumettre une tâche vidéo
* **Chemin** : `/v2/video_generation`
* **Méthode de requête** : `POST`

Prend en charge le tableau multimodal officiel `content`, ainsi que les champs natifs tels que `resolution`, `ratio`, `duration`, `callback_url`, `aigc_watermark`, etc.

### 2. Interroger l’état de la tâche
* **Chemin** : `/v2/query/video_generation/{task_id}`
* **Méthode de requête** : `GET`

### 3. Notes de compatibilité
* Si vous utilisez le SDK OpenAI, continuez d’utiliser `/v1/video/generations`
* Si vous avez déjà intégré le SDK officiel ou les corps de requête MiniMax, appelez directement `/v2/video_generation`
* Les deux points d’entrée partagent les mêmes permissions de modèle, le routage des canaux, la facturation et les journaux