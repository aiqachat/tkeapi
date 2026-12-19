# Seedream Bildgenerierung

OpenAI-kompatibel: `POST /v1/images/generations`. Nativer Pfad: `/api/v3/images/generations`. [Seedream 5.5 Offizielle Doku](https://docs.volcengine.com/docs/ark/seedream-5-5?lang=zh) · [Image Generation API](https://www.volcengine.com/docs/82379/1541523)

> [!IMPORTANT]
> **Wesentliche Modellunterschiede**:
> * **Seedream 5.5 (`doubao-seedream-5-5-261028`)** [Neuestes Flaggschiff]: Verbesserte **Multi-Round-Bearbeitungskonsistenz**, **natives RGBA mit Transparenz** für Text-zu-Bild und Multi-Referenz-Bild-zu-Bild (bis zu 10 Standardbilder ohne Alpha-Kanal), **feine Ebenenzerlegung** (1 Basisbild + bis zu **99** Ebenen über `layer_decomposition_options.max_images`) sowie **Rich-Text-OCR** (`text_recognition: true`). Standard: `output_format: "png"`, `background: "auto"`. **Keine Seriengenerierung (`n > 1`), Websuche oder Streaming**.
> * **Seedream 5.0 Flash (`doubao-seedream-5-0-flash-260915`)** [Schnell] / **5.0 Pro (`doubao-seedream-5-0-pro-260628`)**: Einzelbild, interaktive Bearbeitung, Ebenenzerlegung (1 Basis + bis zu 16 Ebenen) und transparenter Hintergrund (nur 1 RGBA-PNG-Eingabe). Standard: `output_format: "jpeg"`, `background: "opaque"`. **Keine Seriengenerierung, OCR, Websuche oder Streaming**.
> * **Seedream 5.0 Lite (`doubao-seedream-5-0-260128`) / 4.5 (`doubao-seedream-4-5-251128`)** [Serienbilder]: Unterstützt **Seriengenerierung (`n: 2~15`)**, Websuche (nur 5.0 Lite) und Streaming; keine Ebenenzerlegung, kein RGBA, kein OCR.

---

## 1. Anfragebeispiele (POST)

* **Pfad**: `https://{{domain}}/v1/images/generations`
* **Auth**: `Authorization: Bearer sk-your_token`

### A. Einzelbild (Seedream 5.5 / 5.0 Flash empfohlen)

`n` muss `1` sein oder weggelassen werden.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Ein Shiba Inu in roter Festtagskleidung unter roten Laternen, warme Illustration",
    "size": "2K",
    "watermark": false
  }'
```

### B. Seriengenerierung (nur 5.0 Lite / 4.5)

OpenAI-Standard `n` (2–15) wird vom Gateway automatisch in `sequential_image_generation: "auto"` und `sequential_image_generation_options: {"max_images": n}` übersetzt. **Nicht unterstützt von 5.5 / 5.0 Flash / 5.0 Pro**.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-0-260128",
    "prompt": "Vierteiliger Comic über ein Kätzchen im Zauberwald, warme Illustration",
    "size": "2K",
    "n": 4,
    "watermark": false
  }'
```

### C. Bild-zu-Bild / Multi-Referenz & Konsistente Mehrfachbearbeitung

5.5 / 5.0 Flash / 5.0 Pro akzeptieren 1–10 Referenzbilder (inkl. `<bbox>x1 y1 x2 y2</bbox>`); 5.0 Lite / 4.5 akzeptieren 1–14 Bilder. **Seedream 5.5** verbessert die Konsistenz über viele Bearbeitungsrunden (vorzugsweise RGB-Eingabe mit `background: "opaque"`).

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Setze der Person eine runde Vintage-Sonnenbrille auf; Gesicht, Frisur, Kleidung, Hintergrund und Komposition bleiben unverändert",
    "image": [
      "https://example.com/assets/portrait_round1.png"
    ],
    "size": "2K",
    "output_format": "png",
    "background": "opaque",
    "watermark": false
  }'
```

### D. Natives RGBA-Bild mit Transparenz (`background: "transparent"`)

* **Seedream 5.5**: Unterstützt **Text-zu-RGBA** und **Bild-zu-RGBA** mit bis zu 10 normalen Referenzbildern (kein Alpha-Kanal in der Eingabe nötig).
* **Seedream 5.0 Flash / Pro**: Nur 1 transparentes PNG als Eingabe.
* Mit `background: "transparent"` ist `output_format: "png"` Pflicht (`jpeg` führt zu einem Fehler).

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Transparenter Acryl-Aufsteller im Weihnachts-Collage-Stil mit feinem weißem Rand, transparenter Hintergrund",
    "size": "2K",
    "output_format": "png",
    "background": "transparent",
    "watermark": false
  }'
```

### E. Feine Ebenenzerlegung & Rich-Text-OCR (`layer_decomposition`)

* **Seedream 5.5**: 1 Eingabebild → **1 Basisbild (`z_index=0`) + bis zu 99 transparente PNG-Ebenen**. Über `layer_decomposition_options.max_images` (`2–100`, Standard `30`) steuerbar; `text_recognition: true` liefert Rich-Text-OCR für reguläre Textebenen.
* **Seedream 5.0 Flash / Pro**: Bis zu 1 Basis + 16 Ebenen; keine `layer_decomposition_options` / kein OCR.
* Hinweis: `background` darf bei der Ebenenzerlegung **nicht** angegeben werden (Fehler). `output_format` gilt nur für das Basisbild; Ebenen sind immer transparente PNGs. Standard-`size` ist `auto`.

```json
{
  "model": "doubao-seedream-5-5-261028",
  "prompt": "Zerlege Titeltext, Hauptillustration und Dekoelemente in separate Ebenen und ergänze das Basisbild natürlich",
  "image": "https://example.com/poster.png",
  "layer_decomposition": true,
  "layer_decomposition_options": {
    "max_images": 30,
    "text_recognition": true
  },
  "size": "auto",
  "output_format": "png",
  "watermark": false
}
```

---

## 2. Parameterreferenz

| Parameter | Typ | Erforderlich | Standard | Beschreibung & Grenzen |
| :--- | :--- | :--- | :--- | :--- |
| `model` | string | **Ja** | - | `doubao-seedream-5-5-261028`, `doubao-seedream-5-0-flash-260915`, `doubao-seedream-5-0-pro-260628`, `doubao-seedream-5-0-260128` |
| `prompt` | string | Bedingt | - | Beschreibung oder Bearbeitungsanweisung (optional bei Ebenenzerlegung) |
| `image` / `image_urls` | string / array | Nein | - | URL oder kleingeschriebenes Base64 (`data:image/png;base64,...`). 5.5/5.0 Generierung: 1–10 Bilder (≤30 MB, Verhältnis `[1/16, 16]`, Pixel `[196, 6000×6000]`); Zerlegung: 1 `png/jpeg` (`[512×512, 6000×6000]`); Lite/4.5: 1–14 |
| `size` / `resolution` | string | Nein | `"2K"` (`"auto"` bei Zerlegung) | Entweder Stufe (`1K`/`1.5K`/`2K`, Zerlegung + `auto`; Lite `2K`/`3K`/`4K`) oder exakte `BxH`-Pixel (nur Generierung, Gesamt-Pixel `[921600, 4624220]`, Verhältnis `[1/16, 16]`) |
| `n` | integer | Nein | `1` | Anzahl Bilder (1–15). `n > 1` nur bei 5.0 Lite / 4.5 (automatisch in Gruppenparameter umgewandelt) |
| `sequential_image_generation` | string | Nein | `"disabled"` | `"auto"` / `"disabled"` (nur Lite / 4.5; unzulässig bei 5.5 / 5.0 Flash / Pro) |
| `sequential_image_generation_options` | object | Nein | - | z. B. `{"max_images": 4}` (nur Lite / 4.5) |
| `layer_decomposition` | boolean | Nein | `false` | `true` Ebenenzerlegung ein / `false` normale Bildgenerierung (5.5: 1 Basis + ≤99 Ebenen; 5.0 Flash/Pro: ≤16 Ebenen) |
| `layer_decomposition_options` | object | Nein | - | **Nur Seedream 5.5**: `max_images` (integer, `[2, 100]`, Standard `30`, inkl. Basis & Ebenen); `text_recognition` (boolean: `true` Rich-Text-OCR ein / `false` aus, Standard `false`) |
| `background` | string | Nein | 5.5:`"auto"`<br>5.0:`"opaque"` | `auto` / `transparent` / `opaque`. **Nur Bildgenerierung** (Fehler bei Zerlegung); `transparent` erfordert `output_format: "png"` |
| `output_format` | string | Nein | 5.5:`"png"`<br>5.0:`"jpeg"` | `png` / `jpeg` (bei Zerlegung nur für Basisbild) |
| `response_format` | string | Nein | `"url"` | `url` (24 Std. gültig) oder `b64_json` |
| `watermark` | boolean | Nein | `true` | `true` KI-Wasserzeichen unten rechts / `false` ohne Wasserzeichen |
| `web_search` | boolean | Nein | `false` | `true` Websuche ein / `false` aus (**nur 5.0 Lite**; nicht bei 5.5 / 5.0 Flash / Pro) |
| `stream` | boolean | Nein | `false` | `true` Streaming / `false` auf einmal (nur 5.0 Lite / 4.5; nicht bei 5.5 / 5.0 Flash / Pro) |
| `seed` | integer | Nein | - | Ganzzahliger Zufalls-Seed (ohne Angabe zufällig, gleicher Wert reproduzierbar) |

---

## 3. Antwortstruktur & Rich-Text-OCR

* **Standard**: `data[].url` (24 Std. gültig) oder `data[].b64_json`.
* **Ebenenzerlegung**: Array nach `z_index` aufsteigend (`z_index=0` = Basisbild, übrige = transparente PNGs mit `bounding_box.absolute` und `bounding_box.normalized` in `[0, 1000]`).
* **Rich-Text-OCR (nur Seedream 5.5)**: Bei `text_recognition: true` enthalten reguläre Textebenen `data[].text_recognition` mit `text`, `lines[].bounding_box` und `lines[].runs[]` (`text` + `style` mit 8 Feldern: `similar_font_family`, `foreground_color`, `bold`, `italic`, `underline`, `strikethrough`, `shadow`, `translucent`).

---

## 4. Modellvergleich

| Funktion | Seedream 5.5 (Neu) | Seedream 5.0 Flash | Seedream 5.0 Pro | Seedream 5.0 Lite | Seedream 4.5 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Model ID** | `doubao-seedream-5-5-261028` | `doubao-seedream-5-0-flash-260915` | `doubao-seedream-5-0-pro-260628` | `doubao-seedream-5-0-260128` | `doubao-seedream-4-5-251128` |
| **Einzelbild** | ✅ | ✅ | ✅ | ✅ | ✅ |
| **Serienbilder (`n > 1`)** | ❌ (n=1) | ❌ (n=1) | ❌ (n=1) | ✅ (≤15) | ✅ (≤15) |
| **Referenzbilder** | 1–10 | 1–10 | 1–10 | 1–14 | 1–14 |
| **RGBA (Text-zu-Bild)** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **RGBA (Bild-zu-Bild)** | ✅ (≤10 beliebig) | ⚠️ 1 RGBA-PNG | ⚠️ 1 RGBA-PNG | ❌ | ❌ |
| **Ebenenzerlegung** | ✅ (1 + ≤99) | ✅ (1 + ≤16) | ✅ (1 + ≤16) | ❌ | ❌ |
| **Max. Ebenen (`max_images`)** | ✅ (2–100, Std. 30) | ❌ | ❌ | ❌ | ❌ |
| **Rich-Text-OCR** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **Websuche / Streaming** | ❌ / ❌ | ❌ / ❌ | ❌ / ❌ | ✅ / ✅ | ❌ / ✅ |
| **Standard Format / Hintergrund** | `png` / `auto` | `jpeg` / `opaque` | `jpeg` / `opaque` | `jpeg` / — | `jpeg` / — |
