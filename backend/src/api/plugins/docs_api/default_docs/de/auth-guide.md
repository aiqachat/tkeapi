# Schnellstart & Authentifizierungsanleitung

Willkommen beim einheitlichen API-Gateway. Nutzen Sie die unten stehende Base URL und Ihren API-Schlüssel, um Modelle aufzurufen.

### 1. Basis-Aufrufadresse (Base URL)
Die einheitliche Basis-Anfrageadresse der API lautet:
```bash
https://{{domain}}
```

### 2. Authentifizierungsmethoden
Das Gateway führt an allen API-Endpunkten strikte Berechtigungsprüfungen durch. Sie können Ihren „API-Schlüssel (Token)“ auf eine der folgenden Arten in Ihrer Anfrage mitgeben:

1. **Standard-Authorization-Header (Empfohlen)**
   Fügen Sie dem HTTP-Request-Header ein Standard-Bearer-Token hinzu:
   ```http
   Authorization: Bearer sk-your_token_string_here
   ```

2. **Google-Protokoll-kompatibler Request-Header**
   Wenn Ihre Client-Anwendung das native Google-Protokoll verwendet, können Sie den offiziellen API-Key-Request-Header nutzen:
   ```http
   X-Goog-Api-Key: sk-your_token_string_here
   ```

3. **URL-Query-Parameter**
   In eingeschränkten Umgebungen oder bei einfachen GET-/POST-Anfragen können Sie den Schlüssel auch direkt als URL-Query-Parameter anhängen:
   ```bash
   https://{{domain}}/v1/chat/completions?key=sk-your_token_string_here
   ```

> [!IMPORTANT]
> Ihr API-Schlüssel (Token) ist der Abrechnungsnachweis Ihres Kontos – bitte bewahren Sie ihn sicher auf. Kodieren Sie Schlüssel niemals im Klartext in öffentlich zugänglichem Client-Code (z. B. Frontend-HTML/JS). Es wird empfohlen, Anfragen über einen Backend-Dienst weiterzuleiten oder Schlüssel in Umgebungsvariablen zu speichern.