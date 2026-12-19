# Volcengine-3D

OpenAI-kompatibel: `POST /v1/3d/generations`; nativer Pfad: `POST /api/v3/contents/generations/tasks`. [3D-Generierungs-API](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## Funktionsübersicht

| Merkmal | Seed3D | Hyper3D | Hitem3D |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **Text-zu-3D** | ✗ (nur Einzelbild) | ✓ (nur englischer Prompt) | ✗ (Bild erforderlich) |
| **Einzelbild-zu-3D** | ✓ | ✓ | ✓ |
| **Mehrbild / Multi-View-zu-3D** | ✗ | ✓ | ✓ |
| **Ausgabeformate** | `glb` (Standard) / `obj` / `usd` / `usdz` | `glb` (Standard) / `obj` / `fbx` / `usdz` usw. | `1=obj` (Standard) / `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **Abrechnung** | `usage.completion_tokens` (Erstattung bei Fehler/Storno) | Wie links | Wie links |

## Nutzungsszenarien & Anfragebeispiele

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D Einzelbild-zu-3D (`doubao-seed3d-2-0-260328`)
> **Hinweis**: Unterstützt nur ein einzelnes Eingabebild; reiner Text und mehrere Bilder werden nicht unterstützt.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. Hyper3D Text / Bild-zu-3D (`hyper3d-gen2-260112`)
> **Hinweis**: Nur englischer Prompt (optional mit `images` für 1/mehrere Bilder); übergeben Sie Top-Level-Felder direkt am OpenAI-Endpunkt.

```json
{
  "model": "hyper3d-gen2-260112",
  "prompt": "A futuristic cybernetic robotic cat figurine, studio lighting",
  "material": "PBR",
  "mesh_mode": "Quad",
  "subdivision_level": "high",
  "file_format": "glb",
  "bbox_condition": [100, 100, 100],
  "hd_texture": true,
  "seed": 42
}
```

### C. Hitem3D Multi-View-zu-3D (`hitem3d-2-0-251223`)
> **Hinweis**: Unterstützt Einzelbild und mehrere Ansichten; Top-Level-Felder am OpenAI-Endpunkt genügen — Formatstrings wie `"glb"` werden automatisch in Integer-Codes `1..5` konvertiert.

```json
{
  "model": "hitem3d-2-0-251223",
  "images": [
    "https://example.com/front.png",
    "https://example.com/side.png",
    "https://example.com/back.png"
  ],
  "resolution": "1536",
  "face": 2000000,
  "request_type": 3,
  "file_format": "glb"
}
```

### D. Natives Volcengine-Passthrough (`/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed3d-2-0-260328",
    "content": [
      { "type": "image_url", "image_url": { "url": "https://example.com/object.png" } }
    ],
    "file_format": "glb",
    "subdivision_level": "medium"
  }'
```
* **Abfrage**: `GET /api/v3/contents/generations/tasks/{task_id}` · **Storno**: `DELETE /api/v3/contents/generations/tasks/{task_id}` · **Liste**: `GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## Polling & Antwortbeispiele

### OpenAI-kompatible Antwort (`GET /v1/3d/generations/{id}`)
```json
{
  "id": "cgt-20260401000000-abcde",
  "object": "3d.generation",
  "status": "completed",
  "created": 1775000000,
  "data": [{ "url": "https://example.com/output/model.zip" }],
  "usage": { "prompt_tokens": 0, "completion_tokens": 12000, "total_tokens": 12000 }
}
```

### Native Volcengine-Antwort (`GET /api/v3/contents/generations/tasks/{id}`)
```json
{
  "id": "cgt-20260401000000-abcde",
  "model": "doubao-seed3d-2-0-260328",
  "status": "succeeded",
  "content": { "file_url": "https://example.com/output/model.zip" },
  "usage": { "completion_tokens": 12000, "total_tokens": 12000 },
  "created_at": 1775000000,
  "updated_at": 1775000180
}
```
> Die Download-Links sind zeitlich begrenzt — laden Sie Ergebnisse zeitnah herunter (oder aktivieren Sie Object Storage für dauerhafte URLs).

## Vollständiges Parameter-Wörterbuch

| Parameter | Typ | Gilt für | Beschreibung |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Allgemein | Erforderliche Modell-ID (kompatibel mit Aliase und Ark `ep-xxx`) |
| `prompt` | `string` | Hyper3D | Englischer Prompt |
| `images` / `image_urls` | `array` | Allgemein | Bild-URLs oder Base64 (Seed3D max. 1 Bild, Hyper3D/Hitem3D mehrere) |
| `file_format` | `string \| integer` | Allgemein | Seed3D: `glb` (Std.)/`obj`/`usd`/`usdz`; Hyper3D: `glb` (Std.) usw. (`fileformat`/`ff` unterstützt); Hitem3D: `1=obj` (Std.)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz` (Strings konvertiert) |
| `subdivision_level` | `string` | Seed3D / Hyper3D | Feinheitsstufe: `low` / `medium` (Std.) / `high` (Hyper3D akzeptiert `subdivisionlevel`/`sl`) |
| `seed` | `integer` | Hyper3D | Zufalls-Seed |
| `material` | `string` | Hyper3D | Materialtyp, Standard `"PBR"` (`Shaded` / `All` usw.) |
| `mesh_mode` | `string` | Hyper3D | Netz-Topologie, Standard `"Quad"` (`Raw` usw.) |
| `quality_override` | `number` | Hyper3D | Benutzerdefinierte Polygonzahl-Obergrenze |
| `addons` | `string` | Hyper3D | Textur-Zusatzoptionen, z. B. `"HighPack"` |
| `use_original_alpha` | `boolean` | Hyper3D | Alpha-Transparenz beibehalten, Standard `false` |
| `bbox_condition` | `integer[]` | Hyper3D | Bounding-Box-Vorgabe, z. B. `[100, 100, 100]` |
| `TAPose` | `boolean` | Hyper3D | Standard-A/T-Pose-Rigging, Standard `false` |
| `hd_texture` | `boolean` | Hyper3D | Hochauflösende (HD) Texturen, Standard `false` |
| `resolution` | `string` | Hitem3D | Auflösung, Standard `"1536"` (`"512"`/`"1024"`/`"1536"`/`"1536pro"`) |
| `face` | `integer` | Hitem3D | Ziel-Polygonanzahl, z. B. `2000000` |
| `request_type` | `integer` | Hitem3D | Typ der Generierungsanfrage, Standard `3` |
| `multi_images_bit` | `string` | Hitem3D | Bitmaske für Mehransichten |
| `callback_url` | `string` | Allgemein | Webhook-URL bei Abschluss (öffentliches HTTPS erforderlich) |
| `content` | `array` | Nativ | Natives multimodales Array für `/api/v3/contents/generations/tasks` |

> Am OpenAI-Endpunkt übergeben Sie Felder direkt auf Top-Level; am nativen Endpunkt schreiben Sie Hyper3D-/Hitem3D-Optionen gemäß Spezifikation als `--<flag> <wert>` in `content.text`.
