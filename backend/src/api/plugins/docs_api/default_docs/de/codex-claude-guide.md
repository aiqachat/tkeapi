# Integrationsleitfaden für Codex & Claude Code

Dieser Leitfaden erläutert ausführlich, wie Sie in KI-Agent-Clients (wie Codex, Claude Code usw.) die System-API-Endpunkte einrichten, Proxy-Routing konfigurieren sowie Kontingent- und Kontostandabfragen einbinden.

---

## 1. Integration in Claude Code

### 1. Schnittstellen- & Modellkonfiguration
* **Claude-Modellreihe**: Unterstützt die Standard-Schnittstelle `/v1/messages`. Konfiguration siehe Screenshot unten:

  ![Claude Code Messages Schnittstellenkonfiguration](/assets/docs/codex-claude/image1.png)

* **Erweiterte Modelle (z. B. GPT-5.6 / Grok-4.5)**: Empfohlen wird die Schnittstelle `/v1/responses`. Konfiguration siehe Screenshot unten:

  ![Claude Code Responses Schnittstellenkonfiguration](/assets/docs/codex-claude/image2.png)

  > [!TIP]
  > Klicken Sie in den Client-Einstellungen auf „Modellliste abrufen“, damit das Dropdown-Menü der verfügbaren Modelle angezeigt wird.

### 2. Proxy- & Routing-Einstellungen
* Nach dem Hinzufügen von Modellkanälen stellen Sie bitte sicher, dass **Proxy aktivieren** ausgewählt ist:

  ![Proxy-Einstellungen aktivieren](/assets/docs/codex-claude/image3.png)

* Prüfen Sie außerdem, ob **Smart Routing** aktiviert ist:

  ![Smart Routing prüfen](/assets/docs/codex-claude/image4.png)

### 3. Konfiguration der Guthabenabfrage
Um Kontostand und Verbrauch Ihres System-API-Kontos in Echtzeit im Client anzuzeigen, können Sie folgende Extraktor-Funktion konfigurieren:

```javascript
({
  request: {
    url: "{{baseUrl}}/v1/balance",
    method: "GET",
    headers: {
      "Authorization": "Bearer {{apiKey}}"
    }
  },
  extractor: function (response) {
    if (response.success) {
      return {
        planName: "Benutzerkontoguthaben",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "CNY"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Abfrage fehlgeschlagen"
    };
  }
})
```

---

## 2. Integration in Codex

### 1. Schnittstellen- & Modellkonfiguration
* **Modelle der nächsten Generation (z. B. GPT-5.6 / Grok-4.5)**: Empfohlen wird die Schnittstelle `/v1/responses`. Konfiguration siehe Screenshot unten (klicken Sie auf „Modellliste abrufen“, um das Dropdown-Menü anzuzeigen):

  ![Codex Responses Konfiguration](/assets/docs/codex-claude/image5.png)

* **Allgemeine Modelle (z. B. DeepSeek, GLM usw.)**: Können die Standard-Schnittstelle `/v1/chat/completions` (Chat) verwenden. Konfiguration siehe Screenshots unten:

  ![Codex Chat Konfiguration 1](/assets/docs/codex-claude/image6.png)

  ![Codex Chat Konfiguration 2](/assets/docs/codex-claude/image7.png)

> [!WARNING]
> **Wichtiger Hinweis zur Integration der Claude-Modellreihe**:
> Claude-Modelle auf der Plattform unterstützen zwar auch die Chat-Schnittstelle; der Codex-Client sendet beim Aufruf jedoch Parameter mit, die mit Claude nicht kompatibel sind. Daher **darf Codex Claude-Modelle nicht über die Chat-Schnittstelle aufrufen** – verwenden Sie stattdessen bitte die dedizierte Claude-Schnittstelle.

### 2. Konfiguration der Guthabenabfrage
Das Extraktor-Skript für die Kontostandabfrage im Codex-Client lautet wie folgt:

```javascript
({
  request: {
    url: "{{baseUrl}}/balance",
    method: "GET",
    headers: {
      "Authorization": "Bearer {{apiKey}}"
    }
  },
  extractor: function (response) {
    if (response.success) {
      return {
        planName: "Benutzerkontoguthaben",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "USD"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Abfrage fehlgeschlagen"
    };
  }
})
```

---

## 3. Häufig gestellte Fragen & Tipps (FAQ)

### 1. Warum ist der Prompt-Cache-Verbrauch bei Agent-Clients relativ hoch?
Agent-Clients wie Codex und Claude Code senden beim Auslösen einer Anfrage standardmäßig umfangreiche System-Prompts und Tool-Definitionen mit. Selbst bei kurzem Ein-/Ausgabetext pro Gesprächsrunde entsteht daher durch den großen vorangestellten Prompt ein entsprechender Prompt-Token-Verbrauch.

![Agent-System-Prompt und Cache-Mechanismus](/assets/docs/codex-claude/image8.png)

### 2. Bedingungen für Cache-Treffer
Context Caching wird in der Regel erst nach **mehreren aufeinanderfolgenden Gesprächsrunden** wirksam und gewährt dann Cache-Rabatte; eine einzelne unabhängige Anfrage führt normalerweise zu keinem Cache-Treffer.
