# สร้าง 3D Volcengine

รองรับ OpenAI: `POST /v1/3d/generations`; เส้นทางดั้งเดิม: `POST /api/v3/contents/generations/tasks` [API สร้าง 3D](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## ภาพรวมความสามารถ

| หัวข้อ | Seed3D | Hyper3D | Hitem3D |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **ข้อความเป็น 3D** | ✗ (ภาพเดี่ยวเท่านั้น) | ✓ (เฉพาะ Prompt ภาษาอังกฤษ) | ✗ (ต้องส่งรูปภาพ) |
| **ภาพเดี่ยวเป็น 3D** | ✓ | ✓ | ✓ |
| **หลายภาพ / หลายมุมมองเป็น 3D** | ✗ | ✓ | ✓ |
| **รูปแบบไฟล์ผลลัพธ์** | `glb` (ค่าเริ่มต้น) / `obj` / `usd` / `usdz` | `glb` (ค่าเริ่มต้น) / `obj` / `fbx` / `usdz` ฯลฯ | `1=obj` (ค่าเริ่มต้น) / `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **การคิดค่าบริการ** | `usage.completion_tokens` (คืนเงินหากล้มเหลว/ยกเลิกในคิว) | เหมือนด้านซ้าย | เหมือนด้านซ้าย |

## สถานการณ์การใช้งานและตัวอย่างคำขอ

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D ภาพเดี่ยวเป็น 3D (`doubao-seed3d-2-0-260328`)
> **หมายเหตุ**: รองรับเฉพาะภาพเดี่ยว ไม่รองรับข้อความล้วนหรือหลายภาพ

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. Hyper3D ข้อความ / ภาพเป็น 3D (`hyper3d-gen2-260112`)
> **หมายเหตุ**: รองรับเฉพาะ Prompt ภาษาอังกฤษ (เพิ่ม `images` ได้ทั้ง 1 หรือหลายรูป) และส่งฟิลด์ระดับบนผ่านเอ็นด์พอยต์ OpenAI ได้โดยตรง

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

### C. Hitem3D หลายมุมมองเป็น 3D (`hitem3d-2-0-251223`)
> **หมายเหตุ**: รองรับภาพเดี่ยวและหลายมุมมอง ส่งพารามิเตอร์ระดับบนผ่านเอ็นด์พอยต์ OpenAI ได้เลย โดยสตริงรูปแบบอย่าง `"glb"` จะถูกแปลงเป็นรหัสตัวเลข `1..5` ให้อัตโนมัติ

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

### D. ส่งผ่านโปรโตคอลดั้งเดิม Volcengine (`/api/v3/contents/generations/tasks`)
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
* **ดูสถานะ**: `GET /api/v3/contents/generations/tasks/{task_id}` · **ยกเลิก**: `DELETE /api/v3/contents/generations/tasks/{task_id}` · **รายการ**: `GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## ตัวอย่างการ Polling และผลลัพธ์

### ผลลัพธ์มาตรฐาน OpenAI (`GET /v1/3d/generations/{id}`)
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

### ผลลัพธ์แบบดั้งเดิม Volcengine (`GET /api/v3/contents/generations/tasks/{id}`)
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
> ลิงก์ไฟล์ผลลัพธ์มีอายุจำกัด กรุณาดาวน์โหลดเก็บไว้หลังเสร็จสิ้น (หากเปิดใช้งานการจัดเก็บวัตถุจะเปลี่ยนเป็นลิงก์ถาวรให้อัตโนมัติ)

## พจนานุกรมพารามิเตอร์ทั้งหมด

| พารามิเตอร์ | ประเภท | ใช้กับ | คำอธิบาย |
| :--- | :--- | :--- | :--- |
| `model` | `string` | ทั่วไป | จำเป็น รหัสโมเดล (รองรับชื่อย่อที่ตั้งเองและ `ep-xxx`) |
| `prompt` | `string` | Hyper3D | ข้อความพรอมต์ภาษาอังกฤษ |
| `images` / `image_urls` | `array` | ทั่วไป | URL รูปภาพหรือ Base64 (Seed3D สูงสุด 1 รูป, Hyper3D/Hitem3D ได้หลายรูป) |
| `file_format` | `string \| integer` | ทั่วไป | Seed3D: `glb`(เริ่มต้น)/`obj`/`usd`/`usdz`; Hyper3D: `glb`(เริ่มต้น) ฯลฯ (รองรับ `fileformat`/`ff`); Hitem3D: `1=obj`(เริ่มต้น)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz` (สตริงแปลงให้อัตโนมัติ) |
| `subdivision_level` | `string` | Seed3D / Hyper3D | ระดับความละเอียด: `low` / `medium`(เริ่มต้น) / `high` (Hyper3D รองรับ `subdivisionlevel`/`sl`) |
| `seed` | `integer` | Hyper3D | ค่าสุ่ม Seed |
| `material` | `string` | Hyper3D | ประเภทวัสดุ ค่าเริ่มต้น `"PBR"` (`Shaded` / `All` ฯลฯ) |
| `mesh_mode` | `string` | Hyper3D | รูปทรงตาข่าย ค่าเริ่มต้น `"Quad"` (`Raw` ฯลฯ) |
| `quality_override` | `number` | Hyper3D | ขีดจำกัดจำนวนโพลีกอนแบบกำหนดเอง |
| `addons` | `string` | Hyper3D | ตัวเลือกเสริมพื้นผิว เช่น `"HighPack"` |
| `use_original_alpha` | `boolean` | Hyper3D | คงช่องโปร่งใส Alpha ค่าเริ่มต้น `false` |
| `bbox_condition` | `integer[]` | Hyper3D | กรอบขอบเขต เช่น `[100, 100, 100]` |
| `TAPose` | `boolean` | Hyper3D | ท่ามาตรฐาน A/T-Pose ค่าเริ่มต้น `false` |
| `hd_texture` | `boolean` | Hyper3D | พื้นผิวความละเอียดสูง (HD) ค่าเริ่มต้น `false` |
| `resolution` | `string` | Hitem3D | ระดับความละเอียด ค่าเริ่มต้น `"1536"` (`"512"`/`"1024"`/`"1536"`/`"1536pro"`) |
| `face` | `integer` | Hitem3D | จำนวนหน้าเป้าหมาย เช่น `2000000` |
| `request_type` | `integer` | Hitem3D | ประเภทคำขอการสร้าง ค่าเริ่มต้น `3` |
| `multi_images_bit` | `string` | Hitem3D | บิตมาสก์ทิศทางหลายมุมมอง |
| `callback_url` | `string` | ทั่วไป | URL Webhook แจ้งเตือนเมื่อจบงาน (ต้องเป็น HTTPS สาธารณะ) |
| `content` | `array` | ดั้งเดิม | อาร์เรย์มัลติโมดอลดั้งเดิม `/api/v3/contents/generations/tasks` |

> เอ็นด์พอยต์ OpenAI ส่งพารามิเตอร์ระดับบนได้เลย ส่วนเอ็นด์พอยต์ดั้งเดิมให้ระบุตัวเลือกควบคุมของ Hyper3D / Hitem3D ใน `content.text` ตามรูปแบบ `--<flag> <value>`
