# Midjourney-Bildgenerierung

OpenAI-kompatibel: `POST /v1/images/generations`. [Offizielle Midjourney-Parameterliste](https://docs.midjourney.com/hc/en-us/articles/32859204029709-Parameter-List)

> [!IMPORTANT]
> **Wichtige Hinweise vor der Integration**:
> * **Modellnamen ersetzen**: `MJ-v7`, `MJ-v8.1` und `MJ-v8.2` in diesem Leitfaden sind **nur Beispielnamen** – ersetzen Sie sie beim Aufruf durch die tatsächlichen Modell-IDs aus dem Bereich „Modell-Marktplatz / Liste verfügbarer Modelle“ der Plattform.
> * **Fest auf 4 Bilder festgelegt**: Jede Anfrage generiert und liefert immer **4** 2×2-Raster-Kandidaten-Bild-URLs (im Array `data`); eine benutzerdefinierte Bildanzahl pro Anfrage wird nicht unterstützt.
> * **Parametersteuerung über den Prompt**: Beliebige Pixelauflösungen lassen sich nicht direkt übergeben; Seitenverhältnis (`--ar`), Qualität (`--q`), Stil-/Omni-Referenzen (`--sref` / `--oref`) usw. werden sämtlich über Suffix-Flags am Ende des `prompt`-Textes gesteuert.

---

## 1. Aufrufbeispiele für die Bildgenerierung (POST)

* **Anfragepfad**: `https://{{domain}}/v1/images/generations`
* **Header**: `Authorization: Bearer sk-your_token`, `Content-Type: application/json`

### ① Text-to-Image
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MJ-v7",
    "prompt": "Futuristic cyberpunk city at night, neon lights, flying drones, rainy street --ar 16:9 --q 2"
  }'
```

### ② Image-to-Image (Einzelbild-Referenz)
Unterstützt 1 Basis-Referenzbild pro Anfrage (JPEG/PNG/WEBP, ≤10 MB), übergeben über das Feld `image`, wobei `--iw 0-3` (Standard `1`) die Gewichtung des Referenzbildes regelt:
```json
{
  "model": "MJ-v7",
  "image": "https://example.com/reference.png",
  "prompt": "Beispiel-Prompt --ar 16:9 --iw 1.5"
}
```

### ③ Multi-Bild-Referenz (Motiv / Komposition / Farbe)
Setzen Sie mehrere Bild-URLs direkt an den Anfang von `prompt` (durch Leerzeichen getrennt) in Kombination mit `--iw`, um den Einfluss der Referenzbilder auf das Ergebnis zu steuern:
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/1.png https://example.com/2.png Zwei Personen tanzen --ar 16:9 --q 2 --iw 1.5"
}
```

### ④ Mehrere Stil-Referenzbilder (`--sref`)
Dient zur Übernahme des Gesamtstils (Farbpalette, Pinselführung, Kameragefühl, Texturen usw.) mehrerer Bilder. Trennen Sie mehrere URLs durch Leerzeichen und steuern Sie die Stilgewichtung über `--sw` (`0`–`1000`, Standard `100`):
```json
{
  "model": "MJ-v8.1",
  "prompt": "A luxury electric SUV driving through a futuristic smart city, cinematic advertising photography --ar 16:9 --q 2 --sref https://example.com/style_car_ad_01.jpg https://example.com/style_neon_city_02.jpg https://example.com/style_lighting_03.jpg --sw 300"
}
```

### ⑤ Omni-Referenz: Charakter- / Objektkonsistenz (`--oref`, nur `MJ-v7`)
Dient zur Wahrung der Konsistenz von Personen, IP-Charakteren, Objekten, Fahrzeugen usw. `--oref` unterstützt nur eine **einzelne** Referenzbild-URL und nutzt `--ow` (`1`–`1000`, Standard `100`) zur Stärkeregelung. Nur in `MJ-v7` verfügbar; `MJ-v8.1` und `MJ-v8.2` unterstützen weder `--cref` noch `--oref` (zudem ist `--oref` in `MJ-v7` nicht mit `--q 4` kompatibel):
```json
{
  "model": "MJ-v7",
  "prompt": "A young female sci-fi explorer standing in a desert alien planet, wearing a white futuristic spacesuit, cinematic lighting, ultra detailed --ar 9:16 --q 2 --oref https://example.com/character_front.jpg --ow 100"
}
```

### ⑥ Kombination aus Inhaltsreferenz und Stilreferenz
Bild-URLs am Anfang von `prompt` dienen als **Inhalts-/Motivreferenz** (Gewichtung über `--iw`), während Bild-URLs nach `--sref` als **Stilreferenz** dienen (Gewichtung über `--sw`):
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/product_reference_01.jpg https://example.com/product_reference_02.jpg A premium wireless headphone floating above a reflective black surface, commercial product photography, dramatic studio lighting --ar 1:1 --q 2 --iw 1.3 --sref https://example.com/style_luxury_ad_01.jpg https://example.com/style_black_gold_02.jpg --sw 250"
}
```

### ⑦ Kombination aus Omni-Referenz und Stilreferenz (`--oref` + `--sref`, nur `MJ-v7`)
Ideal für konsistente Generierungen von Kurzfilm-Charakteren, virtuellen Menschen, Anime-Figuren und Markenbotschaftern; `--oref` (einzelnes Subjekt-/Charakter-Referenzbild + `--ow`) lässt sich mit `--sref` (mehrere Stil-Referenzbilder + `--sw`) kombinieren (nur `MJ-v7`):
```json
{
  "model": "MJ-v7",
  "prompt": "A handsome young male fantasy warrior walking through a burning battlefield, heroic pose, detailed armor, cinematic composition --ar 16:9 --q 2 --oref https://example.com/hero_face_01.jpg --ow 100 --sref https://example.com/style_epic_fantasy_01.jpg https://example.com/style_movie_color_02.jpg --sw 200"
}
```

---

## 2. Parameter & Funktionen

### 2.1 Felder im Request-Body
| Parameter | Typ | Erforderlich | Beschreibung |
| :--- | :--- | :---: | :--- |
| `model` | `string` | **Ja** | Plattform-Modell-ID (z. B. `MJ-v7`, `MJ-v8.1`, `MJ-v8.2`; maßgeblich ist die tatsächliche Modellliste der Plattform) |
| `prompt` | `string` | **Ja** | Prompt-Text sowie offizielle Parameter-Suffixe (z. B. `--ar 16:9 --q 2`) |
| `image` | `string / array` | Nein | Einzelbild-Referenz als URL oder Base64 (für Multi-Bild-Referenzen, `--sref` und `--oref` (nur `MJ-v7`) fügen Sie URLs direkt in `prompt` ein) |

### 2.2 Standard-Seitenverhältnisse (`--ar`) & Auflösungsregeln
Steuern Sie die Bildproportionen über `--ar B:H` (kleinstes ganzzahliges Verhältnis; dezimale Sonderformate werden nicht unterstützt und automatisch angenähert; native Auflösung max. ca. 1,04 Millionen Pixel):
* `1:1` (Standard-Quadrat, Avatare/Icons): `1024×1024` (nach Upscaling `2048×2048`)
* `16:9` (Querformat-Wallpaper/Videos): `1456×816` / `1024×576` (nach Upscaling `2048×1152`)
* `9:16` (Smartphone-Hochformat/vertikale Feeds): `816×1456` / `576×1024` (nach Upscaling `1152×2048`)
* `3:2` (Querformat-Fotografie): `1344×896` / `1024×682` (nach Upscaling `2048×1364`)
* `2:3` (Hochformat-Poster): `682×1024` (nach Upscaling `1364×2048`)
* `4:3`: `1232×928`; `4:5` (Standard-Hochformat): `819×1024` (nach Upscaling `1638×2048`); `21:9` (Ultrawide): `1024×432` (nach Upscaling `2048×864`)

### 2.3 Kompatibilitätsmatrix der Prompt-Parameter nach Version
| Parameter | Beschreibung | `MJ-v7` | `MJ-v8.1` | `MJ-v8.2` |
| :--- | :--- | :---: | :---: | :---: |
| `--ar` | Seitenverhältnis (z. B. `--ar 16:9`) | ✅ | ✅ | ✅ |
| `--q` / `--quality` | Render-Qualitätsstufe | ✅ (`1,2,4`) | ✅ (`1,4`) | ✅ (`1,2,3,4`) |
| `--raw` / `--style raw` | Raw-Modus, reduziert die Standard-MJ-Verschönerung | ✅ | ✅ | ✅ |
| `--hd` | Natives 2K-HD-Rendering | ❌ | ✅ | ✅ |
| `--chaos` / `--c` | Zufälligkeit & Vielfalt der Ergebnisse (`0`–`100`) | ✅ | ✅ | ✅ |
| `--seed` | Zufalls-Seed zur Reproduzierbarkeit von Bildern | ✅ | ✅ | ✅ |
| `--stylize` / `--s` | Stilisierungsstärke (`0`–`1000`, Standard `250`) | ✅ | ✅ | ✅ |
| `--iw` | Referenzbild-Gewichtung (Standard `1`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) |
| `--no` | Elemente ausschließen | ✅ | ✅ | ✅ |
| `--sref` | Stil-Referenzbilder (mit `--sw 0-1000`, Standard `100`) | ✅ | ✅ | ✅ |
| `--oref` | Omni-Referenz (Objekt- / Charakterkonsistenz; mit `--ow 1-1000`, Standard `100`, nur Einzelbild, nur `MJ-v7`) | ✅ | ❌ | ❌ |
| `--cref` | Charakterreferenz (veraltet, nur V6/Niji 6; in V7 `--oref` nutzen, in V8.1/V8.2 durch Edit Model ersetzt) | ❌ | ❌ | ❌ |
| `--stop` | Rendering vorzeitig anhalten | ✅ | ❌ | ❌ |
| `--tile` | Nahtlose Kachelmuster | ✅ | ✅ | ✅ |
| `--exp` | Dynamische Tonwertverstärkung | ✅ | ✅ | ✅ |
| `--weird` | Surreale Ausgefallenheit (`0`–`3000`) | ✅ | ✅ | ✅ |
| `--draft` | Entwurfsmodus | ✅ | ✅ (abweichende Regeln) | ✅ |
| `::` | Segmentweise Gewichtung mehrerer Prompts | ✅ | ❌ | ❌ |

---

## 3. Antwortbeispiel (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/mj_1.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_2.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_3.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_4.png", "size": "1456x816" }
  ]
}
```
