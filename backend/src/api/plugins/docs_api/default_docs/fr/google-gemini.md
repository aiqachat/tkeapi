# Guide de l’API native Google Gemini

Si vous utilisez le SDK Google ou le format de requête Gemini, appelez les chemins ci-dessous avec votre clé API de la plateforme. [Documentation officielle de l’API Gemini](https://ai.google.dev/gemini-api/docs/generate-content/image-generation?hl=zh-cn)

### 1. Génération de texte (Non-stream)
* **Chemin natif officiel** : `/v1/models/{model}:generateContent` (compatible avec `/v1beta/models/{model}:generateContent`)
* **Méthode de requête** : `POST`

### 2. Génération en streaming (Streaming)
* **Chemin natif officiel** : `/v1/models/{model}:streamGenerateContent` (compatible avec `/v1beta/models/{model}:streamGenerateContent`)
* **Méthode de requête** : `POST`

#### Exemple de charge utile de requête principale
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [
        {
          "text": "Agissez comme mon assistant de voyage personnel et planifiez un itinéraire de 3 jours pour admirer les cerisiers en fleurs à Kyoto."
        }
      ]
    }
  ],
  "systemInstruction": {
    "parts": [
      {
        "text": "Vous êtes un planificateur de voyages professionnel au ton amical et plein d’humour."
      }
    ]
  },
  "generationConfig": {
    "temperature": 0.4,
    "maxOutputTokens": 2000,
    "responseMimeType": "text/plain"
  }
}
```

### 3. Interface d’interaction unifiée Interactions (v1 / v1beta)
* **Chemin natif officiel** : `/v1/interactions` (compatible avec `/v1beta/interactions`)
* **Méthode de requête** : `POST`

Nouvelle interface d’interaction unifiée de Google Gemini, prenant en charge la spécification directe de `model` (ou `agent`) et de `input` (texte, multimodal ou tours multiples), ainsi que des paramètres natifs tels que `system_instruction`, `tools`, `response_format`, etc.

#### Exemple de charge utile de requête principale
```json
{
  "model": "gemini-2.5-flash",
  "input": "Aidez-moi à planifier un voyage de 3 jours pour admirer les cerisiers en fleurs à Kyoto.",
  "system_instruction": "Vous êtes un planificateur de voyages professionnel au ton amical et plein d’humour.",
  "stream": false
}
```

#### Méthodes d’authentification (une au choix parmi trois)
* En-tête standard : `Authorization: Bearer sk-your_token`
* En-tête Google : `X-Goog-Api-Key: sk-your_token`
* Paramètre en fin d’URL : `?key=sk-your_token`