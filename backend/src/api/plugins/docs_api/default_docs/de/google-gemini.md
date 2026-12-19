# Google Gemini Native API-Anleitung

Wenn Sie das Google SDK oder das Gemini-Anfrageformat verwenden, rufen Sie die folgenden Pfade mit Ihrem Plattform-API-Schlüssel auf. [Offizielle Gemini-API-Dokumentation](https://ai.google.dev/gemini-api/docs/generate-content/image-generation?hl=zh-cn)

### 1. Textgenerierung (Non-stream)
* **Offizieller nativer Pfad**: `/v1/models/{model}:generateContent` (kompatibel mit `/v1beta/models/{model}:generateContent`)
* **Anfragemethode**: `POST`

### 2. Streaming-Generierung (Streaming)
* **Offizieller nativer Pfad**: `/v1/models/{model}:streamGenerateContent` (kompatibel mit `/v1beta/models/{model}:streamGenerateContent`)
* **Anfragemethode**: `POST`

#### Beispiel für die zentrale Anfrage-Payload
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [
        {
          "text": "Bitte agieren Sie als mein persönlicher Reiseassistent und planen Sie eine 3-tägige Kirschblüten-Reiseroute für Kyoto."
        }
      ]
    }
  ],
  "systemInstruction": {
    "parts": [
      {
        "text": "Sie sind ein professioneller Reiseplaner mit einem freundlichen und humorvollen Ton."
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

### 3. Einheitliche Interactions-Schnittstelle (v1 / v1beta)
* **Offizieller nativer Pfad**: `/v1/interactions` (kompatibel mit `/v1beta/interactions`)
* **Anfragemethode**: `POST`

Die einheitliche Google Gemini Interactions API ermöglicht die direkte Angabe von `model` (oder `agent`) sowie `input` (Text, multimodal oder mehrstufige Interaktion) und unterstützt native Parameter wie `system_instruction`, `tools` und `response_format`.

#### Beispiel für die zentrale Anfrage-Payload
```json
{
  "model": "gemini-2.5-flash",
  "input": "Bitte helfen Sie mir bei der Planung einer 3-tägigen Kirschblütenreise nach Kyoto.",
  "system_instruction": "Sie sind ein professioneller Reiseplaner mit einem freundlichen und humorvollen Ton.",
  "stream": false
}
```

#### Authentifizierungsmethoden (eine von drei wählen)
* Standard-Header: `Authorization: Bearer sk-your_token`
* Google-Header: `X-Goog-Api-Key: sk-your_token`
* URL-Query-Parameter: `?key=sk-your_token`