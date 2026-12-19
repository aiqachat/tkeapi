# GPT Bilderzeugung

Die Codebeispiele in diesem Leitfaden folgen der **offiziellen OpenAI-Images-Spezifikation**. Endpunkte und Parameter sind **zu 100 % kompatibel** mit der offiziellen OpenAI-Spezifikation. Sie können sie direkt mit offiziellen OpenAI-SDKs (z. B. Python / Node.js `openai`-Bibliotheken) oder nativen Parametern aufrufen oder die erweiterten Plattformfunktionen (wie die direkte Übergabe von Web-Bild-URLs oder Mehrfach-Referenzarrays) für eine schnelle Integration nutzen, ohne Ihre bestehende Geschäftslogik anzupassen.

Offizielle Referenzen: [Images API (Generate)](https://developers.openai.com/api/reference/resources/images/methods/generate?site_locale=en), [Images API (Edit)](https://developers.openai.com/api/reference/resources/images/methods/edit?site_locale=en).

---

## 1. Endpunkte (Endpoints)

* **Text-to-Image (Generations)**: `POST https://{{domain}}/v1/images/generations`
* **Bildbearbeitung & Inpainting (Edits)**: `POST https://{{domain}}/v1/images/edits`
* **Authentifizierung**: `Authorization: Bearer sk-your_token`
* **Anfrageformat**: `application/json` (empfohlen, unterstützt direkte Übergabe von Web-Bild-URLs) oder `multipart/form-data` (offizieller Binärdatei-Upload)

---

## 2. Empfohlene Modelle (Models)

| Modell-ID | Merkmale & Stärken | Empfohlene Einsatzszenarien |
| :--- | :--- | :--- |
| `gpt-image-2.5-flare` | **Empfohlenes Hauptmodell**. Höchste Geschwindigkeit, geringste Kosten, feine Detailtreue und herausragende Prompt-Befolgung | Erste Wahl für Produktivumgebungen, hochfrequente Generierung, alltägliche Illustrationen und interaktive Apps |
| `gpt-image-2.5-sunburst` | **Flaggschiff-Modell für höchste Detailtreue**. Maximale Rechenleistung, feinste Mikrotexturen und komplexe Szenenkompositionen | Kommerzielles Grafikdesign, Großformatdruck, komplexe Szenen und höchste Anforderungen an Oberflächenqualität |
| `gpt-image-2` | Klassisches Basismodell der Vorgängergeneration mit solider Abwärtskompatibilität | Bestehende Legacy-Workflows und Kompatibilität mit älteren Systemen |

---

## 3. Übersicht der Standardauflösungen (Size & Aspect Ratio)

Die Endpunkte unterstützen offizielle Standard-Seitenverhältnisse sowie benutzerdefinierte Abmessungen. Sie können die folgenden Standardauflösungen direkt übergeben (ohne manuelle Vielfachenberechnung):

| Formattyp | Seitenverhältnis | 1K Standard (Empfohlen) | 2K HD | 4K Ultra-HD (Spitzenqualität) | Typische Einsatzszenarien |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Quadratisch** | `1:1` | `1024x1024` | `2048x2048` | `2880x2880` | Avatare, E-Commerce-Produktbilder, quadratische Designs |
| **Breitbild / Video** | `16:9` | `1280x720` | `2048x1152` | `3840x2160` | Desktop-Hintergründe, Video-Thumbnails, Präsentationen |
| **Hochformat / Poster** | `9:16` | `720x1280` | `1152x2048` | `2160x3840` | Smartphone-Hintergründe, Kurzvideo-Cover, vertikale Poster |
| **Klassisches Querformat** | `4:3` | `1024x768` | `2048x1536` | `3264x2448` | Tablets, klassische Querformat-Displays |
| **Klassisches Hochformat** | `3:4` | `768x1024` | `1536x2048` | `2448x3264` | Produktdetailseiten, Social-Media-Karten, Lookbooks |
| **Foto-Querformat** | `3:2` | `1536x1024` | `2048x1360` | `3504x2336` | DSLR-Fotografie, redaktionelle Doppelseiten |
| **Foto-Hochformat** | `2:3` | `1024x1536` | `1360x2048` | `2336x3504` | Porträtfotografie, Buchcover |
| **Kino-Ultrabreitbild** | `21:9` | `1344x576` | `2016x864` | `3840x1648` | Kinoleinwand-Banner, Ultrawide-Hintergründe |
| **Adaptiv** | `auto` | Wird vom Modell automatisch anhand der Prompt-Semantik bestimmt | - | Allgemeine freie Kreation |

> [!TIP]
> **Regeln für benutzerdefinierte Auflösungen**: Sie können beliebige `WIDTHxHEIGHT`-Werte (z. B. `1536x864`) übergeben, sofern folgende Vorgaben erfüllt sind:
> 1. **Vielfaches von 16**: Sowohl Breite als auch Höhe müssen ganzzahlig durch 16 teilbar sein;
> 2. **Seitenverhältnis-Grenzen**: Das Seitenverhältnis muss zwischen `1:3` und `3:1` liegen (`0.33 <= W/H <= 3.0`);
> 3. **Gesamtpixelbereich**: Die Gesamtpixelzahl muss innerhalb von `[655,360, 8,294,400]` liegen, bei maximal `3840` Pixeln pro Seite (4K-Auflösungen über `2560x1440` erfordern etwas längere Rechenzeit).

---

## 4. Kernparameter der Anfrage

| Parameter | Typ | Erforderlich | Standard | Detaillierte Beschreibung & Empfehlungen |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Ja** | - | Modellname, empfohlen `gpt-image-2.5-flare`, `gpt-image-2.5-sunburst` (oder Vorgänger `gpt-image-2`) |
| `prompt` | `string` | **Ja** | - | Beschreibung von Bildinhalt, künstlerischem Stil, Beleuchtung und Komposition (bis zu ca. 32.000 Zeichen) |
| `size` | `string` | Nein | `auto` | Zielauflösung; akzeptiert Presets aus der obigen Tabelle (z. B. `1024x1024`, `3840x2160`) oder konforme benutzerdefinierte Abmessungen |
| `quality` | `string` | Nein | `auto` | **Qualitätsstufe**:<br>• `auto`: Intelligente adaptive Auswahl (Standard);<br>• `low`: Ressourcenschonend und extrem schnell für Entwürfe und schnelle Tests;<br>• `medium`: Ausgewogen für alltägliche Interaktionen;<br>• `high`: Empfohlen für Produktion, detailreich und natürlich;<br>• `xhigh` / `max`: **Exklusiv für GPT-Image-2.5**, höchster Fotorealismus und feinste Mikrostrukturen für den kommerziellen Druck. |
| `background` | `string` | Nein | `auto` | **Hintergrundtransparenz**:<br>• `auto`: Automatische Erkennung (Standard);<br>• `transparent`: **Erzeugt transparenten Hintergrund** (freigestelltes Motiv), **muss mit `output_format="png"` oder `"webp"` kombiniert werden**;<br>• `opaque`: Erzwingt deckenden Hintergrund. |
| `output_format` | `string` | Nein | `png` | **Bildkodierungsformat**: `png` (verlustfrei, unterstützt Transparenz), `webp` (hohe Kompression, unterstützt Transparenz), `jpeg` (verlustbehaftet, keine Transparenz) |
| `output_compression` | `integer` | Nein | `100` | **Kompressionsrate**: `0` bis `100`, nur für `webp` oder `jpeg` wirksam; kleinere Werte erzeugen kleinere Dateien |
| `moderation` | `string` | Nein | `auto` | **Inhaltsmoderation**: `auto` (Standard-Sicherheitsfilter) oder `low` (gelockerter Filter zur Vermeidung von Fehlblockierungen bei künstlerischen oder anatomischen Motiven) |
| `n` | `integer` | Nein | `1` | Anzahl erzeugter Bilder pro Anfrage (`1` bis `10`) |
| `response_format` | `string` | Nein | `url` | **Rückgabeformat**: `url` (vom Gateway gehostete Bild-URL) oder `b64_json` (Base64-kodierte Daten). Das Gateway passt Upstream-Anfragen automatisch an und liefert das gewünschte Format zurück |
| `image` | `file / string / array` | Nein | - | **Nur für `/v1/images/edits`**: Ausgangs- und Referenzbild(er). **Unterstützt ein oder mehrere Bilder** (bis zu 16):<br>• **Einzelbild**: Einzelnen Bild-URL-String oder eine Form-Data-Datei übergeben;<br>• **Mehrere Bilder**: Array aus Bild-URLs übergeben (z. B. `["https://...", "https://..."]`) oder mehrfach `-F "image=@file1" -F "image=@file2"` angeben;<br>• Kompatibilitätsaliase: Akzeptiert auch `images`- oder `image_urls`-Arrays. |
| `mask` | `file / string` | Nein | - | **Nur für `/v1/images/edits`**: Bearbeitungsmaske. Muss eine PNG-Datei mit Alphakanal sein, wobei transparente Bereiche (Alpha=0) den neu zu zeichnenden Bereich markieren |

---

## 5. Praxisbeispiele für Text-to-Image (Generations)

### A. Schneller Einstieg (Minimaler Aufruf)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Ein minimalistischer Astronaut auf der roten Oberfläche des Mars, atemberaubende kosmische Galaxie im Hintergrund",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. 4K Ultra-HD Wallpaper (16:9 + höchste Qualität max)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-sunburst",
    "prompt": "Futuristische Cyberpunk-Megacity in einer regnerischen Nacht, Spiegelungen leuchtender Neonlichter auf nassem Asphalt, extrem detaillierte 8K-Texturen",
    "size": "3840x2160",
    "quality": "max",
    "output_format": "png",
    "n": 1
  }'
```

### C. Freigestelltes Motiv mit transparentem Hintergrund

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Ein dreidimensionales Ordnersymbol aus mattiertem Glas, minimalistisches modernes UI-Design, saubere Kanten, vollständig transparenter Hintergrund, ohne Schatten",
    "size": "1024x1024",
    "background": "transparent",
    "output_format": "png"
  }'
```

---

## 6. Bildbearbeitung & partielles Inpainting (Edits)

Unterstützt sowohl die direkte Übergabe von Bild-URLs per JSON (ohne lokalen Dateidownload) als auch den Standard-Upload per Form-Data.

### A. Einzelbild- / Mehrbild-JSON-Bearbeitung (direkte Bild-URLs, bis zu 16 Bilder)

Übergeben Sie für ein einzelnes Bild einen einzelnen URL-String oder für Mehrbild-Komposition und Stiltransfer ein Array aus URLs:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": [
      "https://example.com/assets/character.png",
      "https://example.com/assets/cyberpunk_style.png"
    ],
    "prompt": "Behalten Sie die Gesichtsmerkmale und Eigenschaften der Figur bei und integrieren Sie sie in den futuristischen Cyberpunk-Stil und das Outfit des zweiten Bildes",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. Maskiertes Inpainting

Geben Sie über `mask` eine transparente Maske an; transparente Bereiche (Alpha=0) werden neu gezeichnet:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/my_avatar.png",
    "mask": "https://example.com/assets/mask_face.png",
    "prompt": "Fügen Sie im maskierten Gesichtsbereich eine coole verspiegelte Flieger-Sonnenbrille mit realistischen Licht- und Schattenverhältnissen hinzu",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### C. Offizielles Form-Data (direkter Upload lokaler Binärdateien)

Übergeben Sie eine Datei `-F "image=@file.png"` oder mehrere Dateien `-F "image=@file1.png" -F "image=@file2.png"`:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/my_avatar.png" \
  -F "mask=@/path/to/mask_face.png" \
  -F "prompt=Fügen Sie im maskierten Bereich eine coole Sonnenbrille mit realistischen Licht- und Schattenverhältnissen hinzu" \
  -F "size=1024x1024" \
  -F "quality=high" \
  -F "n=1"
```

---

## 7. Antwortbeispiele (200 OK)

### Standard-URL-Ausgabe (Default):
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_astronaut_gptimage25.png"
    }
  ]
}
```

### Base64-Ausgabe (bei Angabe von `"response_format": "b64_json"`):
```json
{
  "created": 1719441600,
  "data": [
    {
      "b64_json": "iVBORw0KGgoAAAANSUhEUgAABAAAAAQACAIAAAD..."
    }
  ]
}
```
