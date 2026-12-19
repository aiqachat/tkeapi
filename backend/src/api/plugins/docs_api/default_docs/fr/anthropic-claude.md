# Guide de l’API native Anthropic Claude

Chemin compatible Anthropic Messages. Vous pouvez envoyer directement des charges utiles Claude (par ex. `claude-3-5-sonnet-20241022`). [Documentation officielle de l’API Messages](https://docs.anthropic.com/en/api/messages)

### 1. Génération de messages conversationnels (API Messages)
* **Chemin de requête** : `/v1/messages`
* **Méthode de requête** : `POST`

#### Description des paramètres de requête principaux
* **model** (string, Requis)
  Spécifie le nom du modèle Claude, par ex. `claude-3-5-sonnet-20241022`.
* **messages** (array, Requis)
  Tableau de l’historique de conversation, structuré comme `[{"role": "user", "content": "Bonjour"}]`.
* **max_tokens** (integer, Requis)
  Limite maximale de jetons générés. Remarque : le protocole officiel d’Anthropic exige que ce paramètre soit renseigné.
* **system** (string, Optionnel)
  Invite système (System Prompt), utilisée pour définir le rôle et le comportement du modèle.
* **stream** (boolean, Optionnel)
  `true` streaming token par token (SSE) / `false` réponse complète en une fois (`false` par défaut).
* **temperature** (number, Optionnel)
  Température d’échantillonnage, comprise entre `0.0` et `1.0`.

#### Exemple d’appel (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Bonjour, veuillez décrire vos caractéristiques principales en une phrase."}
    ]
  }'
```

### 2. Méthodes d’authentification de l’API
Lors de l’appel à l’API native Claude, la passerelle prend en charge les deux en-têtes d’authentification suivants :
1. **Authentification unifiée Bearer Token (Recommandée)** :
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **En-tête officiel de clé API Anthropic** :
   ```http
   x-api-key: sk-your_token
   ```