# WAN-Videogenerierung

OpenAI-kompatibel: `POST /v1/video/generations`. Nativer Pfad: `/api/v1/services/aigc/video-generation/video-synthesis`. [Video-Generierungs-API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_3_1_0.204b56c3vDOeBa&scm=20140722.H_3049634._.OR_help-T_cn~zh-V_1)

- Einreichen: `POST /v1/video/generations`
- Abfragen (Polling): `GET /v1/video/generations/{task_id}` oder `GET /v1/tasks/{task_id}`

> **Sich gegenseitig ausschließende Modi**: Start-/Endbilder (`first_frame` / `last_frame`) und Referenzmaterialien (`reference_*`, `file`, `link`) können nicht kombiniert werden.

---

## 1. OpenAI-kompatible Integration (POST)

* **Pfad**: `https://{{domain}}/v1/video/generations`
* **Authentifizierung**: `Authorization: Bearer sk-your_token`

### A. Text-to-Video

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Ein Golden Retriever rennt durch goldene Herbstblätter, filmische Zeitlupe, Sonnenlicht fällt durch die Bäume",
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Image-to-Video (Startbild / Start- & Endbild)

1 Bild -> Startbild; 2 Bilder -> Start- & Endbild. Sie können auch explizit `{ "url", "role" }` angeben (`role` kann als `type` geschrieben werden).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Langsame Kamerafahrt nach vorn, die Person dreht sich natürlich um, konsistente Licht- und Schattenführung",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "720P",
    "duration": 5
  }'
```

### C. Multi-Bild-Referenz-Videogenerierung

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Charakteraussehen aus Bild 1 und Straßenszene aus Bild 2 übernehmen, ruhige Verfolgungsfahrt, die Figur geht natürlich",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/street.png", "role": "reference_image" }
    ],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Multimodale Referenz (Bild + Video + Audio)

Erfordert mindestens ein Referenzbild oder ein Referenzvideo; **Audio allein wird nicht unterstützt**.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Bewegungen der Figur folgen dem Referenzvideo, Lippenbewegungen sind synchron zum Referenzaudio",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/voice_ref.mp3"],
    "resolution": "1080P",
    "duration": 5
  }'
```

### E. Datei- / Webseitenlink-Referenz

`files` und `links` sind flache OpenAI-Erweiterungsfelder; sie werden standardmäßig auf die Rollen `file` und `link` abgebildet.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Erklärvideo basierend auf dem Referenzdokument und dem Inhalt der Produktseite generieren",
    "files": ["https://example.com/brief.pdf"],
    "links": ["https://example.com/product-page"],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

---

## 2. Polling-Ergebnis (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. OpenAI-kompatible Parameterreferenz

| Parameter | Typ | Erforderlich | Beschreibung |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Ja | z. B. `wan3.0-video` |
| `prompt` | `string` | Ja | Textbeschreibung |
| `images` / `image_urls` | `array` | Nein | Siehe „Medienformate“ und die Rollentabelle unten |
| `videos` | `array` | Nein | Referenzvideos; Standardrolle `reference_video` |
| `audios` | `array` | Nein | Referenzaudio; Standardrolle `reference_audio`; darf nicht als einzige Referenz verwendet werden |
| `files` | `array` | Nein | Referenzdatei-URLs; Standardrolle `file` |
| `links` | `array` | Nein | Referenz-Webseiten-URLs; Standardrolle `link` |
| `resolution` / `size` | `string` | Nein | Auflösungsstufe: `480P` / `720P` / `1080P` (`size` automatisch großgeschrieben) |
| `ratio` | `string` | Nein | Seitenverhältnis: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` |
| `duration` | `integer` | Nein | Dauer (ganze Sekunden, z. B. `5`, `10`, Standard `5`) |

**Medienformate** (gilt für `images` / `videos` / `audios` / `files` / `links`):

- Reiner URL-String: `"https://..."`
- Objekt mit Rolle: `{ "url": "https://...", "role": "reference_image" }` (`role` kann als `type` geschrieben werden)

**Standard-`role` für `images` nach Anzahl** (wenn nicht explizit angegeben):

| Anzahl | Standard-role |
| :--- | :--- |
| 1 | `first_frame` |
| 2 | `first_frame` + `last_frame` |
| 3+ | Alle `reference_image` |

**Alle möglichen `role`-Werte**:

| role | Quellfeld | Beschreibung |
| :--- | :--- | :--- |
| `first_frame` | `images` / `image_urls` | Startbild |
| `last_frame` | `images` / `image_urls` | Endbild |
| `reference_image` | `images` / `image_urls` | Referenzbild |
| `reference_video` | `videos` | Referenzvideo (Wan-Standard) |
| `reference_audio` | `audios` | Referenzaudio |
| `file` | `files` | Referenzdatei |
| `link` | `links` | Referenzwebseite |

---

## 4. Native Routen von Alibaba Bailian (Kurzübersicht)

| Funktion | Pfad |
| :--- | :--- |
| Video einreichen | `POST /api/v1/services/aigc/video-generation/video-synthesis` |
| Aufgabenabfrage | `GET /api/v1/tasks/{task_id}` |

Payloads, die bereits die offizielle `input` / `parameters`-Struktur enthalten, werden unverändert durchgereicht; asynchrone Aufgaben erfordern `X-DashScope-Async: enable`.

---

## 5. Antwortbeispiele

**Einreichung**:

```json
{
  "id": "video_task_001",
  "task_id": "video_task_001",
  "status": "pending"
}
```

**Abgeschlossen**:

```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/wan_video.mp4" }]
}
```

Beim asynchronen Polling kann auch bei HTTP 200 `"status": "failed"` zurückgegeben werden; siehe [Häufige Gateway-Fehlercodes & Fehlerbehebung]({{error_codes_href}}).
