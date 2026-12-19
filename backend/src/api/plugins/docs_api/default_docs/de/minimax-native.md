# Leitfaden für die native MiniMax-Video-API

Wenn Ihr Client bereits offizielle MiniMax-Video-Request-Payloads verwendet, ändern Sie einfach die Base-URL auf diese Plattform und nutzen Sie weiterhin die nativen Pfade und Felder von MiniMax. [Video-Generierungs-API](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

### 1. Video-Aufgabe einreichen
* **Pfad**: `/v2/video_generation`
* **Anfragemethode**: `POST`

Unterstützt das offizielle multimodale `content`-Array sowie native Felder wie `resolution`, `ratio`, `duration`, `callback_url` und `aigc_watermark`.

### 2. Aufgabenstatus abfragen
* **Pfad**: `/v2/query/video_generation/{task_id}`
* **Anfragemethode**: `GET`

### 3. Kompatibilitätshinweise
* Wenn Sie das OpenAI-SDK verwenden, nutzen Sie weiterhin `/v1/video/generations`
* Wenn Sie bereits das offizielle MiniMax-SDK / native Request-Payloads integriert haben, nutzen Sie direkt `/v2/video_generation`
* Beide Einstiegspunkte teilen sich dieselben Modellberechtigungen, Kanal-Routings, Abrechnungsregeln und Protokolle