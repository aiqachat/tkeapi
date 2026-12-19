# Complétions de discussion (Chat)

Compatible OpenAI : `POST /v1/chat/completions`. Accès unifié aux principaux grands modèles de langage.

* **Chemin** : `https://{{domain}}/v1/chat/completions`
* **Authentification** : `Authorization: Bearer sk-your_token_here`

En mode multimodal, remplacez `content` d’une chaîne de caractères en un tableau ; consultez les exemples ci-dessous pour le `type` de chaque élément. La prise en charge des images, de l’audio ou de la vidéo dépend du modèle choisi.

---

## 1. Texte seul

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "user", "content": "Bonjour, présentez-vous en une phrase."}
    ],
    "stream": false
  }'
```

---

## 2. Multimodal : image + texte

`type: image_url`, où `url` accepte une URL HTTP(S) ou `data:image/...;base64,...`.

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "Que contient cette image ? Expliquez brièvement." },
          {
            "type": "image_url",
            "image_url": { "url": "https://example.com/cat.jpg" }
          }
        ]
      }
    ]
  }'
```

Pour plusieurs images, ajoutez d’autres éléments `image_url`.

---

## 3. Multimodal : audio + texte

Deux syntaxes courantes (à choisir selon les capacités du modèle) :

**A. Style OpenAI `input_audio` (base64)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o-audio-preview",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "Que dit cet enregistrement audio ? Résumez-le en français." },
          {
            "type": "input_audio",
            "input_audio": {
              "data": "<base64-audio>",
              "format": "wav"
            }
          }
        ]
      }
    ]
  }'
```

**B. Style URL `audio_url` (pris en charge par certains canaux)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-audio-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "Veuillez transcrire et résumer cet enregistrement audio." },
          {
            "type": "audio_url",
            "audio_url": { "url": "https://example.com/sample.wav" }
          }
        ]
      }
    ]
  }'
```

> Pour la synthèse vocale (TTS), utilisez le point de terminaison dédié `POST /v1/audio/speech` ; elle ne relève pas de la multimodalité de `messages` en chat.

---

## 4. Multimodal : vidéo + texte (certains modèles)

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-video-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "Résumez le contenu principal de cette vidéo." },
          {
            "type": "video_url",
            "video_url": { "url": "https://example.com/demo.mp4" }
          }
        ]
      }
    ]
  }'
```

---

## 5. Paramètres courants

| Paramètre | Type | Requis | Description |
| :--- | :--- | :--- | :--- |
| `model` | string | Oui | ID du modèle |
| `messages` | array | Oui | `content` : chaîne ou `[text / image_url / input_audio / audio_url / video_url]` |
| `stream` | boolean | Non | `true` streaming (SSE) / `false` en une fois (`false` par défaut) |
| `temperature` | number | Non | 0~2 |
| `max_tokens` | integer | Non | Longueur maximale générée |

SDK : bibliothèque officielle `openai`, `base_url="https://{{domain}}/v1"`, et votre jeton de plateforme comme `api_key`.
