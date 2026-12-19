# Anthropic Claude Native API-Anleitung

Anthropic-Messages-kompatibler Pfad. Sie können Claude-Request-Payloads direkt senden (z. B. `claude-3-5-sonnet-20241022`). [Offizielle Messages-API-Dokumentation](https://docs.anthropic.com/en/api/messages)

### 1. Nachrichtengenerierung / Dialog (Messages API)
* **Anfragepfad**: `/v1/messages`
* **Anfragemethode**: `POST`

#### Beschreibung der wichtigsten Anfrageparameter
* **model** (string, Erforderlich)
  Gibt den Namen des Claude-Modells an, z. B. `claude-3-5-sonnet-20241022`.
* **messages** (array, Erforderlich)
  Array des Gesprächsverlaufs, strukturiert wie `[{"role": "user", "content": "Hallo"}]`.
* **max_tokens** (integer, Erforderlich)
  Maximale Anzahl zu generierender Tokens. Hinweis: Das offizielle Anthropic-Protokoll schreibt diesen Parameter zwingend vor.
* **system** (string, Optional)
  System-Prompt zur Festlegung der Rolle und des Verhaltens des Modells.
* **stream** (boolean, Optional)
  `true` zeichenweises Streaming (SSE) / `false` vollständige Antwort auf einmal (Standard `false`).
* **temperature** (number, Optional)
  Sampling-Temperatur im Bereich von `0.0` bis `1.0`.

#### Aufrufbeispiel (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Hallo, bitte beschreiben Sie Ihre wichtigsten Eigenschaften in einem Satz."}
    ]
  }'
```

### 2. API-Authentifizierungsmethoden
Beim Aufruf der nativen Claude-API unterstützt das Gateway die folgenden beiden Authentifizierungs-Header:
1. **Einheitliche Bearer-Token-Authentifizierung (Empfohlen)**:
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **Offizieller Anthropic API-Key-Header**:
   ```http
   x-api-key: sk-your_token
   ```