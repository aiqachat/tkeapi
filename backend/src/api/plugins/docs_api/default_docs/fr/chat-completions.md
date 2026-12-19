# Points de terminaison Chat et Responses

Interface de discussion compatible OpenAI. Intégrez-la simplement en suivant les exemples ci-dessous.

### 1. Interface de discussion (Chat Completions)
* **Chemin** : `/v1/chat/completions`
* **Méthode de requête** : `POST`

#### Description des paramètres de requête principaux
| Paramètre | Type | Requis | Description |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Oui | Nom du modèle cible, par ex. `gpt-4o`, `claude-3-5-sonnet-20241022`, `gemini-1.5-pro` |
| `messages` | `array` | Oui | Tableau des messages de l’historique de conversation, par ex. `[{"role": "user", "content": "Bonjour"}]` |
| `stream` | `boolean` | Non | `true` streaming caractère par caractère (SSE) / `false` réponse complète en une fois (`false` par défaut) |
| `temperature` | `number` | Non | Température d’échantillonnage (0~2) ; plus la valeur est élevée, plus les réponses sont aléatoires. Recommandé : `0.7` à `1.0` |
| `max_tokens` | `integer` | Non | Limite maximale de jetons générés par le modèle |
| `tools` | `array` | Non | Liste des outils (Function Calling) utilisables par le modèle |

#### Exemple d’appel en ligne de commande (Curl)
```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "system", "content": "You are a helpful assistant."},
      {"role": "user", "content": "Veuillez expliquer ce qu’est l’intrication quantique."}
    ],
    "stream": false
  }'
```

### 2. Interface Responses
* **Chemin** : `/v1/responses`
* **Méthode de requête** : `POST`

> [!NOTE]
> Utilisez `/v1/responses` si votre client emploie déjà le format de charge utile Responses. La facturation, les quotas et les journaux d’utilisation restent appliqués.

#### Exemple de requête
```json
{
  "model": "gpt-4o",
  "input": [
    {"role": "user", "content": "Contenu de la requête en mode pass-through"}
  ],
  "stream": false
} 
```