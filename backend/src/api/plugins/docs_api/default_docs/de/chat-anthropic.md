# Chat-Nachrichten (Anthropic)

Anthropic-kompatibler Pfad: `POST /v1/messages`, geeignet für Integrationen mit dem Anthropic SDK oder nativem Protokoll. [Messages API](https://docs.anthropic.com/en/api/messages)

* **Pfad**: `https://{{domain}}/v1/messages`
* **Authentifizierung**: `x-api-key: sk-your_token_here`
* **Erforderlicher Header**: `anthropic-version: 2023-06-01`
* **`max_tokens`**: Erforderlich

Bei multimodalen Eingaben ist `content` ein Array; Bilder verwenden `type: image` und **unterstützen ausschließlich Base64** (`source.type = base64`), keine URLs.

---

## 1. Nur Text

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Hallo, stellen Sie sich in einem Satz vor."}
    ]
  }'
```

---

## 2. Multimodal: Bild + Text (Base64)

`data` muss **reines Base64** sein (ohne das Präfix `data:image/...;base64,`).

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
          { "type": "text", "text": "Was ist auf diesem Bild zu sehen? Beschreiben Sie es kurz." }
        ]
      }
    ]
  }'
```

`media_type`: `image/jpeg`, `image/png`, `image/gif`, `image/webp`.

---

## 3. Multimodal: Mehrere Bilder vergleichen

Fügen Sie weitere `image`-Teile (Base64) hinzu und schließen Sie mit einem `text`-Teil ab:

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
          { "type": "text", "text": "Vergleichen Sie die Unterschiede zwischen diesen beiden Bildern." }
        ]
      }
    ]
  }'
```

---

## 4. Häufige Parameter

| Parameter | Typ | Erforderlich | Beschreibung |
| :--- | :--- | :--- | :--- |
| `model` | string | Ja | Claude-Modell-ID |
| `messages` | array | Ja | `content`: String oder `[text / image(base64)]` |
| `max_tokens` | integer | Ja | Maximale Ausgabelänge in Tokens |
| `stream` | boolean | Nein | `true` Streaming (SSE) / `false` auf einmal (Standard `false`) |
| `temperature` | number | Nein | 0~1 |
| `system` | string | Nein | System-Prompt (Feld auf oberster Ebene, nicht innerhalb von `messages`) |

SDK: offizielles `anthropic`-SDK mit `base_url="https://{{domain}}"` (hängt automatisch `/v1` an) und Ihrem Plattform-Token als `api_key`.

> Für OpenAI-kompatiblen Chat (`/v1/chat/completions`) siehe Menüpunkt **Chat**.
