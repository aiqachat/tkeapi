# API für Bilderzeugung & Bildbearbeitung

OpenAI-kompatible Bilderzeugungs-Schnittstelle. Folgen Sie den Parametern und Beispielen unten.

### 1. Bilderzeugung (Image Generations)
* **Pfad**: `/v1/images/generations`
* **Anfragemethode**: `POST`

#### Beschreibung der wichtigsten Anfrageparameter
| Parameter | Typ | Erforderlich | Beschreibung |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Ja | Name des Bilderzeugungsmodells, z. B. `gpt-image-2.5-flare` (OpenAI), `doubao-seedream-5-0-flash-260915` (Volcengine), `qwen-image-3.0-pro` (Alibaba Qwen) |
| `prompt` | `string` | Ja | Text-Prompt zur Beschreibung des gewünschten Bildes |
| `n` | `integer` | Nein | Anzahl erzeugter Bilder (Standard `1`. Hinweis: Volcengine Seedream 5.0 Flash / Pro unterstützen nur Einzelbilder `n=1`; für Bildserien nutzen Sie `seedream-5.0-lite` oder 4.5) |
| `size` | `string` | Nein | Pixelgröße (z. B. `1024x1024`, `1536x1024`, `1024x1536`, `auto`), alternativ zu `resolution` |
| `resolution` | `string` | Nein | Auflösungsstufe: `1k` / `2k` / `4k` (je nach Modell), alternativ zu `size` |
| `response_format` | `string` | Nein | `url` (Standard) oder `b64_json`. Das Gateway passt den Upstream automatisch an und liefert wie gewünscht Bild-URLs oder Base64-Daten zurück |
| `output_format` | `string` | Nein | Bildformat: `png` / `jpeg` / `webp` |
| `watermark` | `boolean` | Nein | `true` mit Wasserzeichen / `false` ohne Wasserzeichen (ohne Angabe Modellstandard) |
| `web_search` | `boolean` | Nein | `true` Websuche ein / `false` aus (Standard `false`; wirksam bei Volcengine/Gemini) |
| `ratio` | `string` | Nein | Seitenverhältnis: `1:1` / `16:9` / `9:16` / `4:3` / `3:4` / `3:2` / `2:3` / `21:9` (wirksam bei Gemini/Kling) |
| `image` | `string / array` | Nein | Referenzbild-URL oder URL-Array für Image-to-Image (OpenAI-Protokollerweiterung zur direkten Übergabe von Web-Bild-URLs, einzeln oder mehrfach) |
| `image_urls` | `array` | Nein | Array von Referenzbild-URLs für Image-to-Image; verwenden Sie dieses Feld bei mehreren Referenzbildern, muss ein Array sein |

> Details zu Alibaba Qwen Image (`qwen-image-3.0-pro`) finden Sie unter **[Qwen-Bilderzeugung]({{doc:wan-image}})**.

#### Curl-Aufrufbeispiel für Bilderzeugung (Text-to-Image)
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Eine Astronautenkatze, die im Weltraum schwebt, realistischer Cyberpunk-Stil",
    "size": "1024x1024",
    "n": 1
  }'
```

#### Antwortbeispiel (direkte Rückgabe der Bild-URL)
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_abc123.png"
    }
  ]
}
```

### 2. Bildbearbeitung & partielles Inpainting (Image Edits)
* **Pfad**: `/v1/images/edits`
* **Anfragemethode**: `POST`

Unterstützt die Übergabe eines Ausgangsbilds (`Image`) und einer Maske (`Mask`) zusammen mit einem Prompt für partielles Löschen und Neuzeichnen. Kompatibel mit den folgenden beiden Parameterformaten:

#### A. Minimales JSON-Format (direkte Übergabe von Web-Bild-URLs)
Dies ist eine zusätzliche Erweiterung des Gateways zur Vereinfachung der Entwicklung. Anstatt aufwändige Multipart-Dateistreams hochzuladen, können Sie Web-URLs der Bilder direkt in der JSON-Payload übergeben.
*Aufrufbeispiel:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/base_image.png",
    "mask": "https://example.com/assets/mask_image.png",
    "prompt": "Fügen Sie im maskierten Bereich eine rote Strickmütze hinzu und halten Sie Licht und Schatten konsistent mit dem Hintergrund",
    "size": "1024x1024",
    "n": 1
  }'
```

#### B. OpenAI-Standard-Form-Data-Format (Upload lokaler Binärdateien)
Zu 100 % kompatibel mit der offiziellen nativen OpenAI-Spezifikation, geeignet für Clients, die lokale Bilder direkt hochladen.
*Aufrufbeispiel:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/base_image.png" \
  -F "mask=@/path/to/mask_image.png" \
  -F "prompt=Fügen Sie im maskierten Bereich eine rote Strickmütze hinzu und halten Sie Licht und Schatten konsistent mit dem Hintergrund" \
  -F "size=1024x1024" \
  -F "n=1"
```

### 3. Image-to-Image & Mehrfach-Referenzbilderzeugung
Sie können Referenzbilder über `image` oder `image_urls` für Image-to-Image / Mehrfachreferenz übergeben (`role` und `type` sind gleichwertig):

* **Einzelbild Image-to-Image** (nur 1 Bild übergeben):
  Wird als einzelnes Referenzbild für Image-to-Image verwendet.
  *Aufrufbeispiel:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Ändern Sie die Fellfarbe dieser Katze in Goldgelb, realistischer Stil",
    "image": "https://example.com/assets/cat.png"
  }
  ```

* **Mehrfachbild- / Motivreferenz-Erzeugung** (mehrere Bilder übergeben):
  Wird für Mehrfachbild- / Motivreferenzen verwendet.
  *Aufrufbeispiel:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Integrieren Sie die Figur aus Bild 1 in die Cyberpunk-Straßenszene aus Bild 2",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/background.png"
    ]
  }
  ```

* **Explizite Bildrollen-Deklaration (Optional)**:
  Wenn Sie den Verwendungszweck jedes Bildes präzise festlegen möchten, können Sie Elemente als Objekte mit dem Feld `role` oder dem gleichwertigen Feld `type` übergeben:
  *Aufrufbeispiel:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Zeichnen Sie die Szene unter Verwendung der Figur aus Bild 1 als Referenz neu",
    "image_urls": [
      {
        "url": "https://example.com/character.png",
        "type": "reference_image"
      }
    ]
  }
  ```
