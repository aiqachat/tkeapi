# Kling Bilderzeugung

OpenAI-kompatibel: `POST /v1/images/generations`. Native Pfade: `/v1/images/generations`, `/v1/images/omni-image`.

---

## 1. Codebeispiele zum Einreichen einer Bilderzeugungsaufgabe (POST)

* **HTTP Method**: `POST`
* **Anfragepfad**: `https://{{domain}}/v1/images/generations`
* **Authentifizierungs-Header**: `Authorization: Bearer sk-your_token`

### A. Klassisches Text-to-Image (mit Seitenverhältnis-Steuerung & negativem Prompt)

Sie können das Generierungsergebnis durch Angabe von Seitenverhältnis, Auflösung und negativem Prompt steuern.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Belebte Großstadtstraße in einer regnerischen Nacht, Neonlichter spiegeln sich auf dem nassen Asphalt, realistischer Sci-Fi-Stil, kinoreifer Low-Light-Look, 4K-Auflösung",
    "negative_prompt": "niedrige Qualität, unscharf, fehlerhafte Anatomie, verzerrt, hässlich",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Image-to-Image & Multi-Subject-Referenz (Image-to-Image / Subject Image)

Übergeben Sie `image` / `image_urls` für Image-to-Image oder Motivreferenz (1 Bild für Image-to-Image, mehrere für Motivreferenz).
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Zeichnen Sie das Cartoon-Charakterdesign aus Bild 1 neu und fügen Sie es unter Beibehaltung der Pose in den Hintergrund ein",
    "image_urls": [
      "https://example.com/assets/cartoon_char.png",
      "https://example.com/assets/background_scene.png"
    ],
    "ratio": "3:4",
    "n": 1
  }'
```

---

## 2. Vollständiges Parameterverzeichnis

| Parameter | Typ | Erforderlich | Standard | Beschreibung & Einschränkungen |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Ja** | - | Bilderzeugungsmodell, z. B. `kling-v3-omni`. |
| `prompt` | `string` | **Ja** | - | Bildbeschreibungs-Prompt, maximal 2.000 Zeichen. |
| `negative_prompt` | `string` | Nein | - | Negativer Prompt. |
| `ratio` / `aspect_ratio` | `string` | Nein | `"1:1"` | Bildformat. Optionen: `"1:1"`, `"16:9"`, `"9:16"`, `"4:3"`, `"3:4"`. |
| `resolution` / `size` | `string` | Nein | `"1k"` | Auflösungsstufe: `"1k"` / `"2k"`. |
| `image` | `string / array` | Nein | - | Referenzbild-URL (String oder Array). |
| `image_urls` | `array` | Nein | - | Array von Referenzbild-URLs. |
| `n` | `integer` | Nein | `1` | Anzahl erzeugter Bilder, typischerweise `1`–`4`. |
| `watermark` | `boolean` | Nein | `false` | `true` mit Wasserzeichen / `false` ohne Wasserzeichen. |
| `response_format` | `string` | Nein | `"url"` | `"url"` oder `"b64_json"`. |

---

## 3. Antwortbeispiel (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_kling_city.png"
    }
  ]
}
```
