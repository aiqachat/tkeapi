# Penjanaan 3D Volcengine

Serasi OpenAI: `POST /v1/3d/generations`; laluan asli: `POST /api/v3/contents/generations/tasks`. [API Penjanaan 3D](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## Gambaran Keseluruhan Keupayaan

| Keupayaan | Seed3D | Hyper3D | Hitem3D |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **Teks-ke-3D** | ✗ (imej tunggal sahaja) | ✓ (gesaan Inggeris sahaja) | ✗ (imej diperlukan) |
| **Imej Tunggal-ke-3D** | ✓ | ✓ | ✓ |
| **Berbilang Imej / Sudut-ke-3D** | ✗ | ✓ | ✓ |
| **Format Fail Output** | `glb` (lalai) / `obj` / `usd` / `usdz` | `glb` (lalai) / `obj` / `fbx` / `usdz`, dll. | `1=obj` (lalai) / `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **Pengebilan** | `usage.completion_tokens` (dipulangkan jika gagal/batal barisan) | Sama seperti kiri | Sama seperti kiri |

## Senario & Contoh Permintaan

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D Imej Tunggal-ke-3D (`doubao-seed3d-2-0-260328`)
> **Nota**: Menyokong input satu imej sahaja; teks sahaja dan berbilang imej tidak disokong.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. Hyper3D Teks / Imej-ke-3D (`hyper3d-gen2-260112`)
> **Nota**: Gesaan Inggeris sahaja (tambah `images` untuk satu/berbilang imej); hantar medan peringkat atas secara terus pada titik akhir OpenAI.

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

### C. Hitem3D Berbilang Sudut-ke-3D (`hitem3d-2-0-251223`)
> **Nota**: Menyokong imej tunggal dan berbilang sudut; hantar medan peringkat atas pada titik akhir OpenAI — rentetan format seperti `"glb"` dipetakan automatik kepada kod integer `1..5`.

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

### D. Laluan Terus Asli Volcengine (`/api/v3/contents/generations/tasks`)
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
* **Pertanyaan**: `GET /api/v3/contents/generations/tasks/{task_id}` · **Batal**: `DELETE /api/v3/contents/generations/tasks/{task_id}` · **Senarai**: `GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## Contoh Tinjauan & Respons

### Respons Serasi OpenAI (`GET /v1/3d/generations/{id}`)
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

### Respons Asli Volcengine (`GET /api/v3/contents/generations/tasks/{id}`)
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
> Pautan fail output mempunyai tempoh sah terhad — muat turun segera selepas selesai (atau aktifkan storan objek untuk URL kekal).

## Kamus Parameter Lengkap

| Parameter | Jenis | Terpakai Untuk | Keterangan |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Umum | Wajib, ID model (menyokong alias tersuai dan Ark `ep-xxx`) |
| `prompt` | `string` | Hyper3D | Gesaan Bahasa Inggeris |
| `images` / `image_urls` | `array` | Umum | URL imej rujukan atau Base64 (Seed3D maks 1 imej, Hyper3D/Hitem3D berbilang imej) |
| `file_format` | `string \| integer` | Umum | Seed3D: `glb`(lalai)/`obj`/`usd`/`usdz`; Hyper3D: `glb`(lalai) dll. (`fileformat`/`ff` disokong); Hitem3D: `1=obj`(lalai)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz` (rentetan dipetakan automatik) |
| `subdivision_level` | `string` | Seed3D / Hyper3D | Tahap subdivisi: `low` / `medium`(lalai) / `high` (Hyper3D menerima `subdivisionlevel`/`sl`) |
| `seed` | `integer` | Hyper3D | Benih rawak |
| `material` | `string` | Hyper3D | Jenis bahan, lalai `"PBR"` (`Shaded` / `All`, dll.) |
| `mesh_mode` | `string` | Hyper3D | Topologi jaringan, lalai `"Quad"` (`Raw`, dll.) |
| `quality_override` | `number` | Hyper3D | Had bilangan muka poligon tersuai |
| `addons` | `string` | Hyper3D | Pilihan tambahan tekstur, cth. `"HighPack"` |
| `use_original_alpha` | `boolean` | Hyper3D | Kekalkan ketelusan Alpha, lalai `false` |
| `bbox_condition` | `integer[]` | Hyper3D | Kekangan kotak sempadan, cth. `[100, 100, 100]` |
| `TAPose` | `boolean` | Hyper3D | Rig A/T-Pose piawai, lalai `false` |
| `hd_texture` | `boolean` | Hyper3D | Tekstur definisi tinggi (HD), lalai `false` |
| `resolution` | `string` | Hitem3D | Resolusi model, lalai `"1536"` (`"512"`/`"1024"`/`"1536"`/`"1536pro"`) |
| `face` | `integer` | Hitem3D | Sasaran bilangan muka, cth. `2000000` |
| `request_type` | `integer` | Hitem3D | Jenis permintaan penjanaan, lalai `3` |
| `multi_images_bit` | `string` | Hitem3D | Topeng bit orientasi berbilang sudut |
| `callback_url` | `string` | Umum | URL webhook pemberitahuan selesai (HTTPS awam diperlukan) |
| `content` | `array` | Asli | Tatasusunan multimodal asli `/api/v3/contents/generations/tasks` |

> Hantar parameter peringkat atas terus di titik akhir OpenAI; di titik akhir asli, tulis kawalan Hyper3D / Hitem3D sebagai `--<flag> <value>` di dalam `content.text`.
