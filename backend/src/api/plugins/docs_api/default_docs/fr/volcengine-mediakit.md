# API d’amélioration et de traitement média Volcengine MediaKit

Cette plateforme intègre en profondeur le service de traitement Volcengine AI MediaKit, offrant des algorithmes avancés d’édition média tels que l’amélioration de la qualité vidéo, l’interpolation intelligente d’images vidéo, la restauration des détails et l’effacement intelligent des sous-titres. Le traitement d’amélioration vidéo étant particulièrement long, toutes les tâches reposent sur un mécanisme de calcul asynchrone.

### Documentation officielle
Veuillez vous référer à la documentation officielle de Volcengine pour les détails des paramètres et des capacités :
* [Documentation officielle AI MediaKit](https://docs.volcengine.com/docs/6448/2279230?lang=en)

### 1. Liste des points de terminaison média exposés
* **Amélioration de la qualité vidéo (Édition Standard/Pro)** : `/api/v1/tools/enhance-video` (`POST`)
* **Amélioration de la qualité vidéo (Édition Rapide)** : `/api/v1/tools/enhance-video-fast` (`POST`)
* **Amélioration de la qualité vidéo (Édition Grand Modèle génératif)** : `/api/v1/tools/enhance-video-generative` (`POST`)
* **Suppression des sous-titres vidéo** : `/api/v1/tools/erase-video-subtitle` (`POST`)
* **Interrogation d’état de tâche (Général)** : `/api/v1/tasks/{task_id}` (`GET`)

### 2. Exemple de soumission de tâche d’amélioration de la qualité vidéo
* **Chemin** : `/api/v1/tools/enhance-video`
* **Méthode de requête** : `POST`

#### Format du Payload de requête
```json
{
  "model": "vve-sd",
  "video_url": "https://example.com/assets/input_video.mp4",
  "mode": "standard",
  "scene": "aigc",
  "resolution": "1080p",
  "fps": 60
}
```
* `model` : nom du modèle prédéfini pour le traitement média avancé. Par exemple : `vve-sd` (amélioration standard), `vve-pf` (édition Pro), `vve-ft` (édition rapide), `vve-gt` (amélioration par grand modèle), `vvs-er` (suppression de sous-titres), `vvs-ep` (suppression fine de sous-titres)
* `video_url` : adresse réseau de la vidéo originale à traiter (doit être un lien direct accessible publiquement)
* `resolution` : super-résolution cible ; options : `720p`, `1080p`, `2k`, `4k`
* `fps` : fréquence d’images cible (prend en charge l’interpolation jusqu’à 60 ips)

#### Réponse de soumission
```json
{
  "task_id": "vve_task_1729495831000",
  "status": "pending"
}
```

### 3. Interrogation (polling) des résultats de tâche vidéo
* **Chemin** : `/api/v1/tasks/vve_task_1729495831000`
* **Méthode de requête** : `GET`

#### Exemple de réponse
```json
{
  "task_id": "vve_task_1729495831000",
  "status": "success",
  "result": {
    "video_url": "https://example.com/output/enhanced_video.mp4",
    "duration": 15.5,
    "resolution": "1920x1080",
    "fps": 60
  }
}
```

### 4. Mécanisme de facturation et de déduction média
Les tâches média Volcengine MediaKit appartiennent à la catégorie « Vidéo » et adoptent le modèle « facturation à la durée (CNY/seconde) ». Les règles de déduction sont définies par la règle système « Facturation officielle de super-résolution vidéo Volcengine MediaKit », avec une tarification par paliers basée sur la **résolution cible** et la **fréquence d’images cible**. Ce n’est que lorsque la tâche asynchrone s’est exécutée avec succès (`status = "success"`) que la passerelle règle et déduit avec précision le quota en fonction de la durée réelle de la vidéo traitée (`duration`).