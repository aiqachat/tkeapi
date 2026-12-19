# 3D Volcengine

Compatível com OpenAI: `POST /v1/3d/generations`; caminho nativo: `POST /api/v3/contents/generations/tasks`. [API Geração 3D](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## Visão geral de capacidades

| Recurso | Seed3D | Hyper3D | Hitem3D |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **Texto para 3D** | ✗ (somente imagem única) | ✓ (somente Prompt em inglês) | ✗ (imagem obrigatória) |
| **Imagem única para 3D** | ✓ | ✓ | ✓ |
| **Múltiplas imagens / Múltiplas vistas** | ✗ | ✓ | ✓ |
| **Formatos de saída** | `glb` (padrão) / `obj` / `usd` / `usdz` | `glb` (padrão) / `obj` / `fbx` / `usdz`, etc. | `1=obj` (padrão) / `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **Cobrança** | `usage.completion_tokens` (reembolso em falha ou cancelamento) | Igual | Igual |

## Cenários e exemplos de requisição

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D Imagem única para 3D (`doubao-seed3d-2-0-260328`)
> **Nota**: Suporta apenas uma única imagem de entrada; texto puro e múltiplas imagens não são suportados.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. Hyper3D Texto / Imagem para 3D (`hyper3d-gen2-260112`)
> **Nota**: Apenas Prompt em inglês (adicione `images` para uma ou mais imagens); envie campos na raiz no endpoint OpenAI.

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

### C. Hitem3D Múltiplas vistas para 3D (`hitem3d-2-0-251223`)
> **Nota**: Suporta imagem única e múltiplas vistas; envie parâmetros na raiz no endpoint OpenAI — formatos como `"glb"` são convertidos automaticamente nos códigos `1..5`.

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

### D. Passthrough nativo Volcengine (`/api/v3/contents/generations/tasks`)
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
* **Consulta**: `GET /api/v3/contents/generations/tasks/{task_id}` · **Cancelamento**: `DELETE /api/v3/contents/generations/tasks/{task_id}` · **Lista**: `GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## Exemplos de resposta

### Resposta compatível OpenAI (`GET /v1/3d/generations/{id}`)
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

### Resposta nativa Volcengine (`GET /api/v3/contents/generations/tasks/{id}`)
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
> Os links de saída têm validade temporária — baixe-os após a conclusão (ou habilite armazenamento de objetos para URLs permanentes).

## Dicionário completo de parâmetros

| Parâmetro | Tipo | Aplica-se a | Descrição |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Comum | Obrigatório, ID do modelo (compatível com aliases e endpoints Ark `ep-xxx`) |
| `prompt` | `string` | Hyper3D | Prompt em inglês |
| `images` / `image_urls` | `array` | Comum | URLs ou Base64 (máx. 1 no Seed3D; múltiplas no Hyper3D/Hitem3D) |
| `file_format` | `string \| integer` | Comum | Seed3D: `glb` (padrão)/`obj`/`usd`/`usdz`; Hyper3D: `glb` (padrão) etc. (aceita `fileformat`/`ff`); Hitem3D: `1=obj` (padrão)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz` (strings mapeadas) |
| `subdivision_level` | `string` | Seed3D / Hyper3D | Nível de subdivisão: `low` / `medium` (padrão) / `high` (Hyper3D aceita `subdivisionlevel`/`sl`) |
| `seed` | `integer` | Hyper3D | Semente aleatória |
| `material` | `string` | Hyper3D | Tipo de material, padrão `"PBR"` (`Shaded` / `All`, etc.) |
| `mesh_mode` | `string` | Hyper3D | Topologia da malha, padrão `"Quad"` (`Raw`, etc.) |
| `quality_override` | `number` | Hyper3D | Limite personalizado de faces |
| `addons` | `string` | Hyper3D | Opções extras de textura, ex.: `"HighPack"` |
| `use_original_alpha` | `boolean` | Hyper3D | Preservar transparência Alpha, padrão `false` |
| `bbox_condition` | `integer[]` | Hyper3D | Caixa delimitadora, ex.: `[100, 100, 100]` |
| `TAPose` | `boolean` | Hyper3D | Rigging padrão em pose A/T, padrão `false` |
| `hd_texture` | `boolean` | Hyper3D | Texturas em alta definição (HD), padrão `false` |
| `resolution` | `string` | Hitem3D | Resolução, padrão `"1536"` (`"512"`/`"1024"`/`"1536"`/`"1536pro"`) |
| `face` | `integer` | Hitem3D | Contagem alvo de faces, ex.: `2000000` |
| `request_type` | `integer` | Hitem3D | Tipo de requisição de geração, padrão `3` |
| `multi_images_bit` | `string` | Hitem3D | Máscara de bits de orientação multi-vista |
| `callback_url` | `string` | Comum | URL webhook de término (HTTPS público obrigatório) |
| `content` | `array` | Nativo | Matriz multimodal nativa de `/api/v3/contents/generations/tasks` |

> No endpoint OpenAI envie os campos na raiz; no endpoint nativo informe os controles Hyper3D / Hitem3D no formato `--<flag> <valor>` em `content.text`.
