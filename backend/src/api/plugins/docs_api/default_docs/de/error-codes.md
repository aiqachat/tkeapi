# Häufige Gateway-Fehlercodes & Fehlerbehebung

Beim Aufruf großer Sprachmodelle über das API-Gateway besteht eine fehlgeschlagene Antwort aus einem **HTTP-Statuscode** + einem **JSON-Fehlerbody**. Der nach außen zurückgegebene HTTP-Code stimmt mit `status_code` in den Konsolen-„Aufrufprotokollen“ **überein**, sodass Vorgänge bequem über `log_id` nachverfolgt werden können.

---

## 1. Einheitliches Fehlerantwortformat

### Lokale Abfangung durch die Plattform (Authentifizierung, Guthaben, Ratenlimits usw.)

```json
{
  "error": {
    "message": "Unzureichendes Kontoguthaben (unter 0,5 CNY)",
    "type": "api_error",
    "code": "402"
  }
}
```

| Feld | Beschreibung |
| :--- | :--- |
| `error.message` | Fehlerursache (bei Upstream-Fehlern werden URL-Domains und `sk-`-Schlüssel maskiert) |
| `error.type` | Bei Plattform-Abfangung lautet der Wert `api_error` |
| `error.code` | **HTTP-Statuscode als String** (z. B. `"402"`), kein semantischer OpenAI-Fehlercode |

### Upstream-Pass-Through

Liefert der Upstream-Anbieter gültiges JSON zurück, wird der Fehlerbody unter Umständen **unverändert durchgereicht** (einschließlich anbieterspezifischer Felder wie `type` / `code`), während der HTTP-Statuscode weiterhin dem `status_code` im Protokoll entspricht.

---

## 2. Schnellübersicht der Statuscodes

| HTTP | Bedeutung | Typische `message` |
| :---: | :--- | :--- |
| **400** | Ungültige Parameter, falscher Modelltyp, **Inhaltsmoderation / Urheberrechtssperre** | Parameterfehler; `PolicyViolation` / `OutputVideoSensitiveContentDetected` / Urheberrechtsbeschränkung |
| **401** | Authentifizierung fehlgeschlagen | `Missing Authorization Header` / `Invalid Bearer Token Format` / `Invalid API Key` |
| **402** | **Unzureichendes verfügbares Kontoguthaben** | `Unzureichendes Kontoguthaben…` / `Unzureichendes Guthaben` |
| **403** | Unzureichende Berechtigungen (Token / IP / Modell-Whitelist usw.) | `API key disabled` / `Model xxx not allowed for this token` / `Tageskontingent erschöpft` / `IP x.x.x.x not whitelisted` |
| **404** | Modell nicht gefunden, vorübergehend nicht verfügbar oder externe Ressource nicht erreichbar | `Model not found: xxx`; oder Meldung mit `status 404` (z. B. fehlgeschlagener Bild-Download) |
| **429** | **Ratenlimit oder Obergrenze für laufende Aufgaben** | `RPS limit exceeded` / `RPM limit exceeded` / `Guthaben zu niedrig, zu viele aktive Aufgaben, bitte aufladen` |
| **500** | Interner Gateway-Fehler | `Internal server error` |
| **502** | Upstream nicht erreichbar / Verbindungsfehler | `Upstream request failed` oder Originalmeldung des Upstreams |
| **504** | Zeitüberschreitung / Gateway-Unterbrechung | Enthält `timeout`, `gateway` usw. |

> **Häufig verwechselt**: Unzureichendes Guthaben → **402**; Inhaltsmoderation/Urheberrecht → **400**; fehlende Token-Berechtigung → **403**; **429** steht ausschließlich für RPS/RPM-Limits oder die Parallelitätsbegrenzung bei niedrigem Guthaben.

---

## 3. Fehlerbehebung nach Szenario

### 400 Bad Request (Anfrageformat / Typfehler / Inhaltssperre)

* **Ursachen**: Ungültiges JSON, fehlende Pflichtfelder, Aufruf eines Bild-/Videomodells über den Chat-Endpunkt oder Blockierung durch Upstream-Richtlinien zu Inhaltssicherheit, Urheberrecht oder sensiblen Inhalten (z. B. `PolicyViolation`).
* **Lösung**: `model` und Endpunktpfad prüfen; JSON validieren. Bei Moderationssperren bitte den Prompt oder die Referenzmaterialien anpassen – dies ist **kein** Token-Berechtigungsproblem (für Berechtigungen siehe 403).

### 401 Unauthorized (Authentifizierung fehlgeschlagen)

* **Ursachen**: Fehlendes `Authorization`-Header-Feld, ungültiges Bearer-Format oder nicht existierender Key.
* **Lösung**: `Authorization: Bearer sk-xxx` (mit genau einem Leerzeichen). Deaktivierte oder abgelaufene Tokens geben **403** zurück.

### 402 Payment Required (Unzureichendes Guthaben)

* **Ursachen**: Das verfügbare Guthaben reicht nicht aus, um die Vorabbuchung oder den Mindestbetrag zu decken.
* **Lösung**: Guthaben in der Konsole aufladen. Bei asynchronen Aufgaben werden **GET-Polling / DELETE-Abbruch** auch bei Überziehung noch durchgelassen, während **POST-Einreichungen** blockiert werden.

### 403 Forbidden (Berechtigung / Token-Kontingent)

* **Ursachen**:
  - Token deaktiviert (`API key disabled`) oder abgelaufen (`API key expired`)
  - Modell nicht in der Token-Whitelist (`Model xxx not allowed for this token`)
  - IP nicht in der Whitelist (`IP x.x.x.x not whitelisted`)
  - Tages-/Wochen-/Monats-/Gesamtkontingent des Tokens erschöpft (z. B. `Tageskontingent erschöpft`)
  - Dedizierter Creation-Center-Token außerhalb der Playground-Umgebung aufgerufen
* **Lösung**: Token-Schalter, Modell-/IP-Whitelists und Kontingente prüfen. Inhaltsprüfungs- oder Urheberrechtssperren geben **400** zurück, nicht 403.

### 404 Not Found (Modell oder Ressource nicht gefunden)

* **Ursachen**: Die Modell-ID existiert nicht oder ist derzeit nicht verfügbar; oder eine Eingaberessourcen-URL (z. B. Bild-/Videolink) kann nicht geladen werden (`status 404`).
* **Lösung**: Prüfen Sie die Modell-ID im Modell-Marktplatz und stellen Sie sicher, dass Bild-/Video-URLs öffentlich erreichbar sind.

### 429 Too Many Requests (Ratenlimit / Begrenzung laufender Aufgaben)

* **Ursachen**: `rps_limit` / `rpm_limit` des Tokens überschritten; bei niedrigem Guthaben wurde das Limit gleichzeitiger asynchroner Aufgaben desselben Typs erreicht.
* **Lösung**: Mit exponentiellem Backoff erneut versuchen; Guthaben aufladen oder gleichzeitige asynchrone Aufgaben reduzieren.

### 500 / 502 / 504 (Gateway- oder Upstream-Fehler)

* **502**: Upstream-HTTP-Status außerhalb von 2xx oder Verbindungsfehler; nicht standardmäßige fachliche Statuscodes werden auf 502 normalisiert.
* **504**: Verbindungs- oder Generierungs-Timeout.
* **500**: Vorübergehender Serverfehler.
* **Lösung**: Später erneut versuchen und `error_message` in den Aufrufprotokollen prüfen.

---

## 4. Besondere Hinweise zu asynchronen Aufgaben

Für Video- und andere Langläufer-Aufgaben gilt: Wenn **Einreichung und Polling** auf Transportebene erfolgreich sind, kann der HTTP-Status **200** lauten; über Erfolg oder Misserfolg entscheidet `status` im Body:

```json
{
  "id": "video_task_xxx",
  "status": "failed",
  "error": { "message": "Fehlerursache des Upstream-Anbieters" }
}
```

Im Protokoll erfasst `status_code` den abgeleiteten 4xx/5xx-Status, während der Polling-Endpunkt selbst weiterhin 200 zurückgeben kann. Maßgeblich sind stets `status` und die Protokolle.

---

## 5. Protokollnachverfolgung

1. **Protokolle**: Jede Anfrage speichert `log_id`, `status_code`, `error_message`, Latenz und Abrechnung; filtern Sie bei der Fehleranalyse nach Zeitstempel und `log_id`. Der HTTP-Code stimmt mit `status_code` überein.
2. **Status „In Bearbeitung“**: Nach erfolgreicher asynchroner Einreichung kann im Protokoll kurzzeitig `status_code=0` (in Bearbeitung) stehen, bis der Wert nach Abschluss des Pollings auf den Endstatus aktualisiert wird.

---

## 6. Funktionsspezifische Hinweise (Gemeinsam für Beispielseiten)

Die folgenden Szenarien treten auch in den Dokumenten unter „Häufige Aufrufbeispiele“ auf und werden **zentral an dieser Stelle gepflegt**:

| Funktion | Häufiges Symptom | Code / Erläuterung |
| :--- | :--- | :--- |
| **Chat** | Kontext zu lang, ungültige Parameter | Upstream reicht evtl. ein OpenAI-artiges `error`-Objekt durch; Plattform-Abfangungen liefern weiterhin `api_error` + HTTP-Code |
| **Bild** | Modelltyp passt nicht zu `/v1/images/generations` | **400**; ebenso bei fehlerhaften Parametern für Mehrfach- oder Referenzbilder |
| **Qwen-Bild** | Falsches `size`-Format, ungültige Referenzbild-URL | **400**; `1024x1024` ist zulässig und wird vom Gateway automatisch in `1024*1024` konvertiert |
| **Video (Asynchron)** | Einreichung erfolgreich, aber Polling liefert `status: failed` | Polling-HTTP **200**; `status_code` im Protokoll ist 4xx/5xx, siehe Abschnitt 4 |
| **Wan-Video** | Mischen von Start-/Endframes mit Referenzmaterial oder nur Audio ohne Bild/Video | **400** |
| **Wan-Video** | Mischen von `files` / `links` mit Start-/Endframe-Rollen | **400** |
| **Video (Synchron abgefangen)** | Guthaben, Ratenlimit, kein Kanal | **402 / 429 / 404** entsprechend der obigen Tabelle |
| **Native Routen** | Tippfehler in DashScope-/Volcengine-Pfaden | **404** oder Upstream **400**; Pfad und gelisteten Modellnamen prüfen |

