# Volcengine 3D Generation

OpenAI compatible: `POST /v1/3d/generations`; native path: `POST /api/v3/contents/generations/tasks`. [3D Generation API](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## Capability Overview

| Capability | Seed3D | Hyper3D | Hitem3D |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **Text-to-3D** | ✗ (single-image only) | ✓ (English prompt only) | ✗ (image required) |
| **Single-Image-to-3D** | ✓ | ✓ | ✓ |
| **Multi-Image / Multi-View-to-3D** | ✗ | ✓ | ✓ |
| **Output File Formats** | `glb` (default) / `obj` / `usd` / `usdz` | `glb` (default) / `obj` / `fbx` / `usdz`, etc. | `1=obj` (default) / `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **Billing** | `usage.completion_tokens` (refunded on failure / queued cancel) | Same as left | Same as left |

## Scenarios & Request Examples

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D Single-Image-to-3D (`doubao-seed3d-2-0-260328`)
> **Note**: Supports single-image input only; text-only and multi-image inputs are not supported.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. Hyper3D Text / Image-to-3D (`hyper3d-gen2-260112`)
> **Note**: English prompt only; add one or more `images` for image-to-3D. Pass top-level fields directly on the OpenAI endpoint.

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

### C. Hitem3D Multi-View-to-3D (`hitem3d-2-0-251223`)
> **Note**: Supports single-image and multi-view inputs. Pass top-level fields directly; string formats such as `"glb"` are auto-mapped to integer codes `1..5`.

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

### D. Volcengine Native Passthrough (`/api/v3/contents/generations/tasks`)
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
* **Query**: `GET /api/v3/contents/generations/tasks/{task_id}` · **Cancel**: `DELETE /api/v3/contents/generations/tasks/{task_id}` · **List**: `GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## Polling & Response Examples

### OpenAI-Compatible Response (`GET /v1/3d/generations/{id}`)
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

### Volcengine Native Response (`GET /api/v3/contents/generations/tasks/{id}`)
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
> Generated download URLs expire after a limited period — download files promptly (or enable object storage persistence for permanent site URLs).

## Complete Parameter Dictionary

| Parameter | Type | Applies To | Description |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Common | Required model ID (supports custom aliases and Ark `ep-xxx` endpoints) |
| `prompt` | `string` | Hyper3D | English prompt |
| `images` / `image_urls` | `array` | Common | Reference image URLs or Base64 URIs; Seed3D accepts 1 max, Hyper3D/Hitem3D support multiple |
| `file_format` | `string \| integer` | Common | Seed3D: `glb` (default)/`obj`/`usd`/`usdz`; Hyper3D: `glb` (default), etc. (supports `fileformat`/`ff`); Hitem3D: `1=obj` (default)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz` (strings auto-mapped) |
| `subdivision_level` | `string` | Seed3D / Hyper3D | Subdivision tier: `low` / `medium` (default) / `high` (Hyper3D also accepts `subdivisionlevel`/`sl`) |
| `seed` | `integer` | Hyper3D | Random seed |
| `material` | `string` | Hyper3D | Material type, default `"PBR"` (e.g., `Shaded`, `All`) |
| `mesh_mode` | `string` | Hyper3D | Mesh topology, default `"Quad"` (e.g., `Raw`) |
| `quality_override` | `number` | Hyper3D | Custom polygon count cap |
| `addons` | `string` | Hyper3D | Texture enhancement option, e.g., `"HighPack"` |
| `use_original_alpha` | `boolean` | Hyper3D | Preserve alpha transparency, default `false` |
| `bbox_condition` | `integer[]` | Hyper3D | Bounding box constraint, e.g., `[100, 100, 100]` |
| `TAPose` | `boolean` | Hyper3D | Standard A/T-Pose rigging, default `false` |
| `hd_texture` | `boolean` | Hyper3D | Enable HD textures, default `false` |
| `resolution` | `string` | Hitem3D | Resolution tier, default `"1536"` (`"512"` / `"1024"` / `"1536"` / `"1536pro"`) |
| `face` | `integer` | Hitem3D | Target face count, e.g., `2000000` |
| `request_type` | `integer` | Hitem3D | Generation request type, default `3` |
| `multi_images_bit` | `string` | Hitem3D | Multi-view orientation bitmask |
| `callback_url` | `string` | Common | Completion webhook URL (public HTTPS required) |
| `content` | `array` | Native | Native `/api/v3/contents/generations/tasks` multimodal array |

> Pass top-level fields directly on the OpenAI endpoint; on the native endpoint, follow the official spec and place Hyper3D/Hitem3D controls as `--<flag> <value>` in `content.text`.
