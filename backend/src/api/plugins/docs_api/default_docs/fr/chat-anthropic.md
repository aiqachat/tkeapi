# Messages de discussion (Anthropic)

Chemin compatible Anthropic : `POST /v1/messages`, adapté aux intégrations utilisant le SDK Anthropic ou le protocole natif. [API Messages](https://docs.anthropic.com/en/api/messages)

* **Chemin** : `https://{{domain}}/v1/messages`
* **Authentification** : `x-api-key: sk-your_token_here`
* **En-tête obligatoire** : `anthropic-version: 2023-06-01`
* **`max_tokens`** : requis

En mode multimodal, `content` est un tableau ; les images utilisent `type: image` et prennent **uniquement en charge le base64** (`source.type = base64`), pas les URL.

---

## 1. Texte seul

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Bonjour, présentez-vous en une phrase."}
    ]
  }'
```

---

## 2. Multimodal : image + texte (Base64)

`data` doit être du **base64 brut** (sans le préfixe `data:image/...;base64,`).

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/jpeg",
              "data": "<raw-base64>"
            }
          },
          { "type": "text", "text": "Que contient cette image ? Décrivez-la brièvement." }
        ]
      }
    ]
  }'
```

`media_type` : `image/jpeg`, `image/png`, `image/gif`, `image/webp`.

---

## 3. Multimodal : comparaison de plusieurs images

Ajoutez plusieurs blocs `image` en base64, suivis d’un bloc `text` :

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-a>"
            }
          },
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-b>"
            }
          },
          { "type": "text", "text": "Comparez les différences entre ces deux images." }
        ]
      }
    ]
  }'
```

---

## 4. Paramètres courants

| Paramètre | Type | Requis | Description |
| :--- | :--- | :--- | :--- |
| `model` | string | Oui | ID du modèle Claude |
| `messages` | array | Oui | `content` : chaîne de caractères ou `[text / image(base64)]` |
| `max_tokens` | integer | Oui | Longueur maximale générée |
| `stream` | boolean | Non | `true` streaming (SSE) / `false` en une fois (`false` par défaut) |
| `temperature` | number | Non | 0~1 |
| `system` | string | Non | Invite système (champ de premier niveau, hors de messages) |

SDK : bibliothèque officielle `anthropic`, `base_url="https://{{domain}}"` (ajoute automatiquement `/v1`), et votre jeton de plateforme comme `api_key`.

> Pour la discussion compatible OpenAI (`/v1/chat/completions`), consultez le menu **Chat**.
