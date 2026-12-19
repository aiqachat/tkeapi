# Qwen-Bildgenerierung

OpenAI-kompatibel: `POST /v1/images/generations`. Nativer Pfad: `/api/v1/services/aigc/multimodal-generation/generation`. [Bildgenerierungs-API](https://help.aliyun.com/zh/model-studio/qwen-image-generation-and-editing-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_2_0_0.4ef45598uDMl78)

> Maßgebliche Modell-IDs entnehmen Sie der „Liste offener Modelle“ der Plattform. Verwenden Sie auf dem OpenAI-kompatiblen Pfad **`prompt` + `image` / `image_urls`**; `messages`, `style` und `quality` werden nicht unterstützt.

---

## 1. OpenAI-kompatible Integration (POST)

* **Pfad**: `https://{{domain}}/v1/images/generations`
* **Authentifizierung**: `Authorization: Bearer sk-your_token`

### A. Text-to-Image

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Cyberpunk-Stadt bei Nacht, Neonreflexionen, ultraklarer Fotorealismus, filmische Komposition",
    "size": "1024*1024",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Einzelbild-Referenz / Image-to-Image

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Die Person aus dem Referenzbild steht am Bibliotheksfenster und blickt in die Ferne, filmisches natürliches Licht",
    "image": "https://example.com/assets/character_face.jpg",
    "size": "1024*1024",
    "n": 1
  }'
```

### C. Mehrfach-Referenzbilderzeugung

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Charakteraussehen aus Bild 1 und Szenenatmosphäre aus Bild 2 kombinieren, einheitlicher Illustrationsstil, warmes natürliches Licht",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/scene.png"
    ],
    "size": "1280*720",
    "n": 2
  }'
```

### D. Negativ-Prompt

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Cyberpunk-Stadt bei Nacht, Neonreflexionen, ultraklarer Fotorealismus",
    "negative_prompt": "verschwommen, niedrige Qualität, verzerrt, Wasserzeichen",
    "size": "1024*1024",
    "n": 1
  }'
```

---

## 2. OpenAI-kompatible Parameterreferenz

| Parameter | Typ | Erforderlich | Beschreibung |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Ja | z. B. `qwen-image-3.0-pro` |
| `prompt` | `string` | Ja | Bildbeschreibung |
| `negative_prompt` | `string` | Nein | Negativ-Prompt |
| `image` | `string / array` | Nein | Referenzbild-URL; einzelner String oder URL-Array |
| `image_urls` | `array` | Nein | Multi-Bild-Referenz-URL-Array (gleichwertig zum `image`-Array; eines von beiden verwenden) |
| `size` | `string` | Nein | z. B. `1024*1024`, `1280*720`; `1024x1024` wird automatisch in `*` konvertiert |
| `n` | `integer` | Nein | Anzahl zu generierender Bilder, Standard `1` |
| `response_format` | `string` | Nein | `url` (Standard, Bild-URL) oder `b64_json` (Base64-Kodierung) |

---

## 3. Native Routen von Alibaba Bailian (Kurzübersicht)

| Funktion | Pfad |
| :--- | :--- |
| Bild einreichen | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Asynchrone Abfrage | `GET /api/v1/tasks/{task_id}` |

Payloads, die bereits die offizielle `input` / `parameters`-Struktur enthalten, werden unverändert durchgereicht; asynchrone Aufgaben erfordern den Header `X-DashScope-Async: enable`.

---

## 4. Antwortbeispiel (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/qwen_img_1.png" },
    { "url": "https://example.com/output/qwen_img_2.png" }
  ]
}
```
