# Gemini Bilderzeugung

OpenAI-kompatibel: `POST /v1/images/generations`. Offizieller nativer Pfad: `POST /v1/models/{model}:generateContent` (kompatibel mit `/v1beta/models/{model}:generateContent`). [Bilderzeugungs-API](https://ai.google.dev/gemini-api/docs/image-generation?hl=zh-cn)

---

## 1. Codebeispiele zum Einreichen einer Bilderzeugungsaufgabe (POST)

* **HTTP Method**: `POST`
* **Anfragepfad**: `https://{{domain}}/v1/images/generations`
* **Authentifizierungs-Header**: `Authorization: Bearer sk-your_token`

### A. Klassisches Text-to-Image (mit Seitenverhältnis- & Auflösungssteuerung)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Sonnendurchfluteter japanischer Garten mit fallenden Kirschblüten, kristallklarem Teich, extrem detaillierten Licht- und Schatteneffekten, im Anime-Stil von Makoto Shinkai",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Image-to-Image / Referenzbilderzeugung

Die Gemini-Bild-Engine unterstützt die Übergabe direkter Web-Bild-URLs oder `data:image/png;base64,...`-Daten für Image-to-Image- oder Mehrfach-Referenzbilderzeugung.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Gestalten Sie diese Katze in der Szene futuristischer mit Sci-Fi-Elementen, fügen Sie leuchtende mechanische Augen hinzu, realistischer Cyberpunk-Stil",
    "image": "https://example.com/assets/my_cat.png",
    "ratio": "1:1",
    "resolution": "1k",
    "response_format": "url"
  }'
```

### C. Mehrfach-Referenzbilderzeugung

Verwenden Sie bei Übergabe mehrerer Referenzbilder das Array `image_urls` (oder `image`). Ideal für die Kombination von Figur + Szene, Stil + Motiv und weiteren Multi-Asset-Kompositionen.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Übernehmen Sie das Erscheinungsbild der Figur aus Bild 1 und die Café-Szene aus Bild 2, einheitlicher Illustrationsstil, warmes natürliches Licht",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/cafe_scene.png"
    ],
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

Gemischte Base64-Eingaben werden ebenfalls unterstützt (mit URLs in einem Array kombinierbar):

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Platzieren Sie die Person aus Bild 1 in den Hintergrund von Bild 2 und achten Sie auf konsistente Licht- und Schattenverhältnisse",
    "image": [
      "https://example.com/person.png",
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg..."
    ],
    "ratio": "1:1",
    "resolution": "1k"
  }'
```

### D. Suchgestützte Bilderzeugung (Search Grounding)

Aktivieren Sie die Websuche, um aktuelle visuelle Informationen in die Bilderzeugung einzubeziehen.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Erstellen Sie ein Konzeptdesign-Rendering eines Flaggschiff-Smartphones von 2026 mit transparentem Display",
    "google_search": true,
    "google_image_search": true,
    "ratio": "16:9",
    "resolution": "1k"
  }'
```

### E. Aufruf im offiziellen nativen Gemini-Format (POST /v1/models/{model}:generateContent)

Wenn Ihre Client-Anwendung (z. B. Google GenAI SDK, ComfyUI, Workflow-Plugins usw.) die offizielle native Google-Anfragestruktur nutzt, rufen Sie einfach den offiziellen Endpunkt mit Ihrem Plattform-API-Schlüssel auf:

```bash
curl -X POST https://{{domain}}/v1/models/gemini-3-pro-image:generateContent \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [
          { "text": "Sonnendurchfluteter japanischer Garten mit fallenden Kirschblüten, extrem detaillierten Licht- und Schatteneffekten, im Anime-Stil von Makoto Shinkai" }
        ]
      }
    ],
    "generationConfig": {
      "imageConfig": {
        "aspectRatio": "16:9",
        "imageSize": "1K"
      },
      "responseModalities": [
        "IMAGE"
      ]
    }
  }'
```

---

## 2. Vollständiges Parameterverzeichnis

| Parameter | Typ | Erforderlich | Standard | Beschreibung & Einschränkungen |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Ja** | - | z. B. `gemini-3.1-flash-image-preview`. |
| `prompt` | `string` | **Ja** | - | Bildbeschreibungs-Prompt. |
| `image` | `string / array` | Nein | - | Referenzbild-URL oder Base64 (einzeln oder als Array). |
| `image_urls` | `array` | Nein | - | Array von Referenzbild-URLs; Alternative zu `image`, empfohlen bei mehreren Bildern. |
| `ratio` | `string` | Nein | `"1:1"` | Seitenverhältnis: `"1:1"` / `"3:4"` / `"4:3"` / `"9:16"` / `"16:9"`. Hat Vorrang vor `size`. |
| `resolution` | `string` | Nein | `"1k"` | Auflösungsstufe: `"1k"` / `"2k"` / `"4k"`. Hat Vorrang vor `size`. |
| `size` | `string` | Nein | - | Kompatibilitätsparameter: mit Doppelpunkt (z. B. `"16:9"`) für das Seitenverhältnis; ohne Doppelpunkt (z. B. `"1k"`) für die Auflösung. **Keine Pixelwerte wie `"1024x1024"` übergeben**. |
| `response_format` | `string` | Nein | `"url"` | `"url"` oder `"b64_json"`. |
| `n` | `integer` | Nein | `1` | Anzahl der zu erzeugenden Bilder. |
| `google_search` | `boolean` | Nein | `false` | `true` Google-Websuche ein / `false` aus. |
| `google_image_search` | `boolean` | Nein | `false` | `true` Bildersuche-Unterstützung ein / `false` aus. |

---

## 3. Antwortbeispiel (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_gemini_garden.png"
    }
  ]
}
```
