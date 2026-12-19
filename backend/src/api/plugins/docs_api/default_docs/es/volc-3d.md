# 3D Volcengine

Compatible con OpenAI: `POST /v1/3d/generations`; ruta nativa: `POST /api/v3/contents/generations/tasks`. [API Generación 3D](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## Resumen de capacidades

| Capacidad | Seed3D | Hyper3D | Hitem3D |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **Texto a 3D** | ✗ (solo imagen única) | ✓ (solo Prompt en inglés) | ✗ (imagen requerida) |
| **Imagen única a 3D** | ✓ | ✓ | ✓ |
| **Multi-imagen / Multi-vista a 3D** | ✗ | ✓ | ✓ |
| **Formatos de salida** | `glb` (predet.) / `obj` / `usd` / `usdz` | `glb` (predet.) / `obj` / `fbx` / `usdz`, etc. | `1=obj` (predet.) / `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **Facturación** | `usage.completion_tokens` (reembolso por fallo o cancelación) | Igual | Igual |

## Escenarios y ejemplos de uso

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D Imagen única a 3D (`doubao-seed3d-2-0-260328`)
> **Nota**: Admite únicamente una imagen de entrada; no admite solo texto ni múltiples imágenes.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. Hyper3D Texto / Imagen a 3D (`hyper3d-gen2-260112`)
> **Nota**: Solo Prompt en inglés (añade `images` para una o varias imágenes); envía los campos en la raíz del endpoint OpenAI.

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

### C. Hitem3D Multi-vista a 3D (`hitem3d-2-0-251223`)
> **Nota**: Admite imagen única y multi-vista; envía los campos en la raíz de OpenAI y formatos como `"glb"` se convierten automáticamente a los códigos `1..5`.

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

### D. Passthrough nativo de Volcengine (`/api/v3/contents/generations/tasks`)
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
* **Consulta**: `GET /api/v3/contents/generations/tasks/{task_id}` · **Cancelación**: `DELETE /api/v3/contents/generations/tasks/{task_id}` · **Lista**: `GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## Ejemplos de respuesta

### Respuesta compatible con OpenAI (`GET /v1/3d/generations/{id}`)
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

### Respuesta nativa de Volcengine (`GET /api/v3/contents/generations/tasks/{id}`)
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
> Los enlaces de salida caducan tras un tiempo limitado; descárgalos pronto tras completarse (o habilita el almacenamiento de objetos para URLs permanentes).

## Diccionario completo de parámetros

| Parámetro | Tipo | Aplica a | Descripción |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Común | Obligatorio, ID del modelo (compatible con alias y endpoints Ark `ep-xxx`) |
| `prompt` | `string` | Hyper3D | Prompt en inglés |
| `images` / `image_urls` | `array` | Común | URLs de imágenes o Base64 (máx. 1 en Seed3D; múltiples en Hyper3D/Hitem3D) |
| `file_format` | `string \| integer` | Común | Seed3D: `glb` (predet.)/`obj`/`usd`/`usdz`; Hyper3D: `glb` (predet.), etc. (acepta `fileformat`/`ff`); Hitem3D: `1=obj` (predet.)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz` (cadenas mapeadas) |
| `subdivision_level` | `string` | Seed3D / Hyper3D | Nivel de subdivisión: `low` / `medium` (predet.) / `high` (Hyper3D acepta `subdivisionlevel`/`sl`) |
| `seed` | `integer` | Hyper3D | Semilla aleatoria |
| `material` | `string` | Hyper3D | Tipo de material, por defecto `"PBR"` (`Shaded` / `All`, etc.) |
| `mesh_mode` | `string` | Hyper3D | Topología de malla, por defecto `"Quad"` (`Raw`, etc.) |
| `quality_override` | `number` | Hyper3D | Límite personalizado de caras |
| `addons` | `string` | Hyper3D | Extras de textura, ej. `"HighPack"` |
| `use_original_alpha` | `boolean` | Hyper3D | Conservar transparencia Alpha, por defecto `false` |
| `bbox_condition` | `integer[]` | Hyper3D | Caja delimitadora, ej. `[100, 100, 100]` |
| `TAPose` | `boolean` | Hyper3D | Postura estándar A/T-Pose, por defecto `false` |
| `hd_texture` | `boolean` | Hyper3D | Texturas en alta definición (HD), por defecto `false` |
| `resolution` | `string` | Hitem3D | Resolución, por defecto `"1536"` (`"512"`/`"1024"`/`"1536"`/`"1536pro"`) |
| `face` | `integer` | Hitem3D | Conteo objetivo de caras, ej. `2000000` |
| `request_type` | `integer` | Hitem3D | Tipo de solicitud de generación, por defecto `3` |
| `multi_images_bit` | `string` | Hitem3D | Máscara de bits de orientación multi-vista |
| `callback_url` | `string` | Común | URL webhook al finalizar (HTTPS público obligatorio) |
| `content` | `array` | Nativo | Arreglo multimodal nativo de `/api/v3/contents/generations/tasks` |

> En el endpoint OpenAI envía los campos en el nivel raíz; en el nativo escribe los controles Hyper3D / Hitem3D en `content.text` como `--<flag> <valor>`.
