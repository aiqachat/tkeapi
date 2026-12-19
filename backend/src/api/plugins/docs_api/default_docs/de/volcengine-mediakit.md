# Volcengine MediaKit API für Medienverarbeitung & -optimierung

Diese Plattform integriert den KI-Verarbeitungsdienst Volcengine AI MediaKit tiefgehend und bietet fortschrittliche Medienbearbeitungs-Algorithmen wie Video-Qualitätsverbesserung, intelligente Video-Zwischenbildberechnung (Frame-Interpolation), Detailwiederherstellung und intelligente Untertitel-Entfernung. Da die Video-Optimierung sehr rechenintensiv ist, laufen alle Aufgaben grundsätzlich asynchron.

### Offizielle Dokumentation
Für Parameterdetails und den genauen Funktionsumfang konsultieren Sie bitte die offizielle Volcengine-Dokumentation:
* [Offizielle AI-MediaKit-Dokumentation](https://docs.volcengine.com/docs/6448/2279230?lang=en)

### 1. Übersicht der verfügbaren Medien-Endpunkte
* **Video-Qualitätsverbesserung (Standard-/Professional-Edition)**: `/api/v1/tools/enhance-video` (`POST`)
* **Video-Qualitätsverbesserung (Fast-Edition)**: `/api/v1/tools/enhance-video-fast` (`POST`)
* **Video-Qualitätsverbesserung (Generative-Large-Model-Edition)**: `/api/v1/tools/enhance-video-generative` (`POST`)
* **Video-Untertitel-Entfernung**: `/api/v1/tools/erase-video-subtitle` (`POST`)
* **Aufgabenstatus-Abfrage (allgemein)**: `/api/v1/tasks/{task_id}` (`GET`)

### 2. Beispiel für die Einreichung einer Video-Qualitätsverbesserungs-Aufgabe
* **Pfad**: `/api/v1/tools/enhance-video`
* **Anfragemethode**: `POST`

#### Request-Payload-Format
```json
{
  "model": "vve-sd",
  "video_url": "https://example.com/assets/input_video.mp4",
  "mode": "standard",
  "scene": "aigc",
  "resolution": "1080p",
  "fps": 60
}
```
* `model`: Voreingestellter Modellname für Medienverarbeitung und -optimierung. Beispiele: `vve-sd` (Standard-Qualitätsverbesserung), `vve-pf` (Professional-Edition), `vve-ft` (Fast-Edition), `vve-gt` (Großmodell-Optimierung), `vvs-er` (Untertitel-Entfernung), `vvs-ep` (präzise Untertitel-Entfernung)
* `video_url`: Netzwerkadresse des zu verarbeitenden Originalvideos (muss ein öffentlich zugänglicher Direktlink sein)
* `resolution`: Zielauflösung für Super-Resolution, wählbar: `720p`, `1080p`, `2k`, `4k`
* `fps`: Ziel-Bildrate (unterstützt Frame-Interpolation bis 60 fps)

#### Antwort bei Einreichung
```json
{
  "task_id": "vve_task_1729495831000",
  "status": "pending"
}
```

### 3. Ergebnis der Video-Aufgabe per Polling abfragen
* **Pfad**: `/api/v1/tasks/vve_task_1729495831000`
* **Anfragemethode**: `GET`

#### Antwortbeispiel
```json
{
  "task_id": "vve_task_1729495831000",
  "status": "success",
  "result": {
    "video_url": "https://example.com/output/enhanced_video.mp4",
    "duration": 15.5,
    "resolution": "1920x1080",
    "fps": 60
  }
}
```

### 4. Medien-Abrechnungs- und Abzugsmechanismus
Volcengine-MediaKit-Medienaufgaben fallen in die Oberkategorie „Video“ und verwenden das Abrechnungsmodell „Abrechnung nach Dauer (CNY/Sekunde)“. Die Abzugsregeln richten sich nach der vom System definierten Abrechnungsregel „Volcengine MediaKit Official Video Super-Resolution Billing“ mit gestaffelten Preisen je nach **Zielauflösung** und **Ziel-Bildrate**. Erst wenn die asynchrone Aufgabe erfolgreich abgeschlossen ist (`status = "success"`), rechnet das Gateway das Kontingent exakt anhand der tatsächlich verarbeiteten Videodauer (`duration`) ab und bucht es ab.