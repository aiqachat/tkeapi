# Guide d’intégration du protocole natif officiel Vidu

Si votre client utilise déjà le SDK officiel Vidu ou les charges utiles natives, vous pouvez pointer directement votre URL de base vers cette plateforme et utiliser de manière transparente les chemins et champs natifs officiels Vidu. [Centre de documentation développeur Vidu](https://platform.vidu.cn/docs)

### 1. Points de terminaison des modèles vidéo (natifs officiels)
* **Texte vers vidéo (Text-to-Video)** : `POST /ent/v2/text2video` (nécessite un modèle compatible texte vers vidéo, ex. `viduq2`)
* **Image vers vidéo (Image-to-Video)** : `POST /ent/v2/img2video` (pris en charge par `viduq4-preview`, `viduq2`, etc.)
* **Images début/fin vers vidéo (Start-End-to-Video)** : `POST /ent/v2/start-end2video` (nécessite un modèle compatible début/fin, ex. `viduq2`)
* **Référence vers vidéo (Reference-to-Video)** : `POST /ent/v2/reference2video` (pris en charge par les modèles multi-références sujets/audio tels que `viduq4-preview`)
* **Interrogation d’état et résultats de tâche** : `GET /ent/v2/tasks/{id}/creations`

### 2. Authentification et spécifications générales
* **Authentification** : transmettez un jeton Bearer dans l’en-tête HTTP de la requête :
  ```http
  Authorization: Bearer sk-your_token_here
  ```
* **Réponse de création de tâche** : inclut l’identifiant `task_id`, le type de tâche `type`, l’état `state: "created"`, le nom du modèle `model` et les paramètres soumis ;
* **Réponse d’interrogation (polling)** : inclut l’identifiant `id`, le type `type`, l’état `state` (`"success"` / `"failed"` / `"processing"` / `"queueing"`), le code d’erreur `err_code` et le tableau `creations` contenant les vidéos générées (`id`, `url`, `cover_url`).

### 3. Exemples d’appels natifs (Curl)

#### A. Créer une tâche Image vers vidéo (exemple avec viduq4-preview)
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "La jeune fille à l’image tourne la tête et sourit doucement tandis que la brise soulève ses cheveux, éclairage cinématographique réaliste",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### B. Créer une tâche Texte vers vidéo (nécessite un modèle compatible texte)
```bash
curl -X POST https://{{domain}}/ent/v2/text2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq2",
    "prompt": "Un adorable chiot Shiba Inu courant joyeusement dans une prairie verdoyante sous un soleil radieux, rendu ultra-réaliste",
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### C. Interroger l’état de la tâche
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

### 4. Notes de compatibilité
* Si vous utilisez des clients standards ou le SDK OpenAI, vous pouvez continuer avec `/v1/video/generations` ;
* Si vous avez déjà intégré le SDK officiel Vidu ou des scripts au format officiel, appelez directement `/ent/v2/*` ;
* Les deux entrées de protocole partagent les mêmes permissions de jetons, le routage à répartition de charge des canaux et le système de facturation.
