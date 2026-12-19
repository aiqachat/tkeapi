# Codes d’erreur courants de la passerelle et dépannage

Lors de l’appel aux LLM via la passerelle API, une réponse en échec se compose d’un **code d’état HTTP** + d’un **corps d’erreur JSON**. Le code HTTP externe est **cohérent** avec le champ `status_code` des « Journaux d’appels » de la console, ce qui facilite le suivi via `log_id`.

---

## 1. Format unifié des réponses d’erreur

### Interception locale par la plateforme (authentification, solde, limitation de débit, etc.)

```json
{
  "error": {
    "message": "Solde du compte insuffisant (inférieur à 0.5 CNY)",
    "type": "api_error",
    "code": "402"
  }
}
```

| Champ | Description |
| :--- | :--- |
| `error.message` | Motif de l’échec (les erreurs amont masquent les domaines d’URL et les clés `sk-`) |
| `error.type` | Vaut `api_error` lors d’une interception par la plateforme |
| `error.code` | **Chaîne du code d’état HTTP** (par ex. `"402"`), et non un code d’erreur sémantique OpenAI |

### Transmission directe en amont (Pass-Through)

Lorsque le fournisseur en amont renvoie un JSON valide, le corps d’erreur peut être **transmis tel quel** (incluant les champs `type` / `code` propres au fournisseur), tandis que le code HTTP reste aligné sur `status_code` dans les journaux.

---

## 2. Référence rapide des codes d’état

| HTTP | Signification | `message` typique |
| :---: | :--- | :--- |
| **400** | Paramètres invalides, incompatibilité de type de modèle, **modération de contenu / blocage pour droits d’auteur** | Erreur de paramètre ; `PolicyViolation` / `OutputVideoSensitiveContentDetected` / restriction de droits d’auteur |
| **401** | Échec d’authentification | `Missing Authorization Header` / `Invalid Bearer Token Format` / `Invalid API Key` |
| **402** | **Solde disponible du compte insuffisant** | `Solde du compte insuffisant…` / `Solde insuffisant` |
| **403** | Droits insuffisants (jeton / IP / liste blanche de modèles, etc.) | `API key disabled` / `Model xxx not allowed for this token` / `Quota quotidien épuisé` / `IP x.x.x.x not whitelisted` |
| **404** | Modèle introuvable, temporairement indisponible ou ressource externe inaccessible | `Model not found: xxx` ; ou message contenant `status 404` (ex. échec de téléchargement d'image) |
| **429** | **Limitation de débit ou plafond de tâches en cours** | `RPS limit exceeded` / `RPM limit exceeded` / `Solde trop bas, trop de tâches actives, veuillez recharger` |
| **500** | Erreur interne de la passerelle | `Internal server error` |
| **502** | Fournisseur amont indisponible / échec de connexion | `Upstream request failed` ou message brut de l’amont |
| **504** | Délai dépassé (Timeout) / interruption de la passerelle | Contient `timeout`, `gateway`, etc. |

> **Confusions fréquentes** : solde insuffisant → **402** ; modération de contenu / droits d’auteur → **400** ; jeton sans permission → **403** ; **429** indique uniquement une limite RPS/RPM ou le seuil de tâches en cours à faible solde.

---

## 3. Dépannage par scénario

### 400 Bad Request (Requête malformée / Erreur de type / Blocage de contenu)

* **Causes** : JSON invalide, champ obligatoire manquant, appel d’un modèle image/vidéo sur le point de terminaison chat ; ou blocage par les règles amont de sécurité de contenu/droits d’auteur/sensibilité (par ex. `PolicyViolation`).
* **Résolution** : vérifiez `model` et le chemin ; validez le JSON. En cas de blocage par modération, ajustez votre prompt ou vos médias de référence — il ne s’agit **pas** d’un problème de droits du jeton (voir 403 pour les droits).

### 401 Unauthorized (Échec d’authentification)

* **Causes** : en-tête `Authorization` absent, format Bearer invalide ou clé inexistante.
* **Résolution** : utilisez `Authorization: Bearer sk-xxx` (avec un seul espace). Les jetons désactivés ou expirés renvoient **403**.

### 402 Payment Required (Solde insuffisant)

* **Causes** : le solde disponible ne suffit pas à couvrir la pré-déduction ou le montant minimum.
* **Résolution** : rechargez votre compte dans la console. L’**interrogation GET / l’annulation DELETE** des tâches asynchrones restent autorisées en cas de dépassement, tandis que les **soumissions POST** sont bloquées.

### 403 Forbidden (Permissions / Quota du jeton)

* **Causes** :
  - Jeton désactivé (`API key disabled`) ou expiré (`API key expired`)
  - Modèle absent de la liste blanche du jeton (`Model xxx not allowed for this token`)
  - Adresse IP absente de la liste blanche (`IP x.x.x.x not whitelisted`)
  - Quota journalier/hebdomadaire/mensuel/total du jeton épuisé (par ex. `Quota quotidien épuisé`)
  - Jeton réservé au Centre de création utilisé hors de l’environnement Playground
* **Résolution** : vérifiez l’état du jeton, les listes blanches de modèles/IP et les quotas. La modération de contenu et les blocages de droits d’auteur renvoient **400**, et non 403.

### 404 Not Found (Modèle ou ressource introuvable)

* **Causes** : l'identifiant du modèle n'existe pas ou est actuellement indisponible ; ou une URL de ressource d'entrée (image/vidéo) ne peut pas être téléchargée (`status 404`).
* **Résolution** : vérifiez l'identifiant du modèle dans la liste des modèles et assurez-vous que les URLs d'images/vidéos sont accessibles publiquement.

### 429 Too Many Requests (Limitation de débit / Limite en cours)

* **Causes** : dépassement de `rps_limit` / `rpm_limit` du jeton ; plafond de tâches asynchrones similaires en cours atteint lorsque le solde est faible.
* **Résolution** : réessayez avec une temporisation exponentielle (exponential backoff) ; rechargez le compte ou réduisez les tâches asynchrones simultanées.

### 500 / 502 / 504 (Erreurs de passerelle ou en amont)

* **502** : code HTTP non-2xx de l’amont ou échec de connexion ; les codes métier non standard sont normalisés en 502.
* **504** : expiration du délai de connexion ou de génération.
* **500** : erreur temporaire du serveur.
* **Résolution** : réessayez plus tard et consultez `error_message` dans les journaux d'appels.

---

## 4. Remarques spécifiques aux tâches asynchrones

Pour la vidéo et les autres tâches longues : le code HTTP peut être **200** lorsque la **soumission et l’interrogation** réussissent au niveau transport ; vérifiez `status` dans le corps de réponse pour connaître la réussite ou l’échec métier :

```json
{
  "id": "video_task_xxx",
  "status": "failed",
  "error": { "message": "Raison de l’échec en amont" }
}
```

Le champ `status_code` des journaux enregistre le code 4xx/5xx déduit, même si le point de terminaison d’interrogation renvoie encore 200. Fiez-vous toujours à `status` et aux journaux.

---

## 5. Traçabilité des journaux et fonctionnement HA

1. **Journaux** : chaque requête enregistre `log_id`, `status_code`, `error_message`, la latence et la facturation ; filtrez par horodatage et `log_id` lors du dépannage. Le code HTTP correspond à `status_code`.
2. **Statut en cours de traitement** : après une soumission asynchrone réussie, le journal peut afficher brièvement `status_code=0` (en cours de traitement), puis passer à son état terminal une fois l’interrogation achevée.

---

## 6. Notes par capacité (partagées entre les pages d’exemples)

Les scénarios suivants se rencontrent également dans les articles de « Exemples d’appels courants » et sont **centralisés ici** :

| Capacité | Symptôme courant | Code / Explication |
| :--- | :--- | :--- |
| **Chat** | Contexte trop long, paramètres invalides | L’amont peut transmettre un objet `error` de style OpenAI ; les interceptions de la plateforme renvoient toujours `api_error` + code HTTP |
| **Image** | Incompatibilité du type de modèle avec `/v1/images/generations` | **400** ; idem pour des paramètres invalides de multi-images / d’image de référence |
| **Qwen Image** | Format de `size` invalide, URL d’image de référence invalide | **400** ; `1024x1024` est accepté et automatiquement converti par la passerelle en `1024*1024` |
| **Vidéo (asynchrone)** | La soumission réussit mais l’interrogation renvoie `status: failed` | HTTP d’interrogation **200** ; `status_code` dans les journaux vaut 4xx/5xx, voir Section 4 |
| **Wan Video** | Mélange d’images de début/fin et de médias de référence, ou audio seul sans image/vidéo | **400** |
| **Wan Video** | Mélange de `files` / `links` avec les rôles d’images de début/fin | **400** |
| **Vidéo (blocage synchrone)** | Solde, limitation de débit, aucun canal | **402 / 429 / 404** conformément au tableau ci-dessus |
| **Routes natives** | Chemin DashScope / Volcengine mal orthographié | **404** ou **400** en amont ; vérifiez le chemin et le nom publié du modèle |

