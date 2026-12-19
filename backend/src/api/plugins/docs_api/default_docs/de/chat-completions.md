# Chat- & Response-Endpunkte

OpenAI-kompatible Chat-Schnittstelle. Folgen Sie für die Integration einfach den Beispielen unten.

### 1. Chat-Dialog-Schnittstelle (Chat Completions)
* **Pfad**: `/v1/chat/completions`
* **Anfragemethode**: `POST`

#### Beschreibung der wichtigsten Anfrageparameter
| Parameter | Typ | Erforderlich | Beschreibung |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Ja | Zielmodellname, z. B. `gpt-4o`, `claude-3-5-sonnet-20241022`, `gemini-1.5-pro` |
| `messages` | `array` | Ja | Array der Verlaufsnachrichten, z. B. `[{"role": "user", "content": "Hallo"}]` |
| `stream` | `boolean` | Nein | `true` zeichenweises Streaming (SSE) / `false` vollständige Antwort auf einmal (Standard `false`) |
| `temperature` | `number` | Nein | Sampling-Temperatur (0~2); höhere Werte erhöhen die Zufälligkeit, empfohlen `0.7` bis `1.0` |
| `max_tokens` | `integer` | Nein | Maximale Anzahl generierter Tokens |
| `tools` | `array` | Nein | Liste der Tools (Function Calling), die das Modell aufrufen kann |

#### Kommandozeilen-Beispiel (Curl)
```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "system", "content": "You are a helpful assistant."},
      {"role": "user", "content": "Bitte erklären Sie, was Quantenverschränkung ist."}
    ],
    "stream": false
  }'
```

### 2. Responses-Schnittstelle
* **Pfad**: `/v1/responses`
* **Anfragemethode**: `POST`

> [!NOTE]
> Wenn Ihr Client bereits das Responses-Payload-Format verwendet, können Sie `/v1/responses` aufrufen. Abrechnung, Kontingente und Nutzungsprotokolle bleiben weiterhin aktiv.

#### Anfragebeispiel
```json
{
  "model": "gpt-4o",
  "input": [
    {"role": "user", "content": "Pass-Through-Anfrageinhalt"}
  ],
  "stream": false
} 
```