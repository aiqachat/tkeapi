# Chat-Vervollständigung (Chat)

OpenAI-kompatibel: `POST /v1/chat/completions`. Einheitlicher Zugriff auf gängige große Sprachmodelle.

* **Pfad**: `https://{{domain}}/v1/chat/completions`
* **Authentifizierung**: `Authorization: Bearer sk-your_token_here`

Für multimodale Eingaben ändern Sie `content` von einem String in ein Array; die `type`-Werte der einzelnen Teile finden Sie in den Beispielen unten. Ob Bilder, Audio oder Video unterstützt werden, hängt vom gewählten Modell ab.

---

## 1. Nur Text

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "user", "content": "Hallo, stellen Sie sich in einem Satz vor."}
    ],
    "stream": false
  }'
```

---

## 2. Multimodal: Bild + Text

`type: image_url`, wobei `url` HTTP(S) oder `data:image/...;base64,...` unterstützt.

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
          { "type": "text", "text": "Was ist auf diesem Bild zu sehen? Erklären Sie es kurz." },
          {
            "type": "image_url",
            "image_url": { "url": "https://example.com/cat.jpg" }
          }
        ]
      }
    ]
  }'
```

Bei mehreren Bildern fügen Sie weitere `image_url`-Teile hinzu.

---

## 3. Multimodal: Audio + Text

Zwei gängige Schreibweisen (je nach Modellfähigkeit wählen):

**A. OpenAI-Stil `input_audio` (Base64)**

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
          { "type": "text", "text": "Was wird in dieser Audiodatei gesagt? Fassen Sie es auf Deutsch zusammen." },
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

**B. URL-Stil `audio_url` (von einigen Kanälen unterstützt)**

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
          { "type": "text", "text": "Bitte transkribieren und fassen Sie diese Audiodatei zusammen." },
          {
            "type": "audio_url",
            "audio_url": { "url": "https://example.com/sample.wav" }
          }
        ]
      }
    ]
  }'
```

> Text-to-Speech (TTS) nutzt den dedizierten Endpunkt `POST /v1/audio/speech` und gehört nicht zur Multimodalität von Chat-`messages`.

---

## 4. Multimodal: Video + Text (ausgewählte Modelle)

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
          { "type": "text", "text": "Fassen Sie den Hauptinhalt dieses Videos zusammen." },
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

## 5. Häufige Parameter

| Parameter | Typ | Erforderlich | Beschreibung |
| :--- | :--- | :--- | :--- |
| `model` | string | Ja | Modell-ID |
| `messages` | array | Ja | `content`: String oder `[text / image_url / input_audio / audio_url / video_url]` |
| `stream` | boolean | Nein | `true` Streaming (SSE) / `false` auf einmal (Standard `false`) |
| `temperature` | number | Nein | 0~2 |
| `max_tokens` | integer | Nein | Maximale Ausgabelänge |

SDK: offizielles `openai`-SDK mit `base_url="https://{{domain}}/v1"` und Ihrem Plattform-Token als `api_key`.
