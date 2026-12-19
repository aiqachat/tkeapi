# อินเทอร์เฟซแชทและ Responses

อินเทอร์เฟซแชทที่เข้ากันได้กับ OpenAI เชื่อมต่อตามตัวอย่างด้านล่างได้เลย

### 1. อินเทอร์เฟซสนทนาแชท (Chat Completions)
* **เส้นทาง**: `/v1/chat/completions`
* **เมธอดคำขอ**: `POST`

#### คำอธิบายพารามิเตอร์คำขอหลัก
| ชื่อพารามิเตอร์ | ประเภท | จำเป็น | คำอธิบาย |
| :--- | :--- | :--- | :--- |
| `model` | `string` | ใช่ | ชื่อโมเดลเป้าหมาย เช่น `gpt-4o`, `claude-3-5-sonnet-20241022`, `gemini-1.5-pro` |
| `messages` | `array` | ใช่ | อาร์เรย์ข้อความประวัติการสนทนา เช่น `[{"role": "user", "content": "สวัสดี"}]` |
| `stream` | `boolean` | ไม่ | `true` ส่งคืนแบบสตรีมทีละตัวอักษร (SSE) / `false` ส่งคืนครบทั้งหมดครั้งเดียว (ค่าเริ่มต้น `false`) |
| `temperature` | `number` | ไม่ | อุณหภูมิการสุ่มตัวอย่าง (0~2) ค่าที่สูงขึ้นเพิ่มความสุ่มมากขึ้น แนะนำ `0.7` ~ `1.0` |
| `max_tokens` | `integer` | ไม่ | ขีดจำกัดจำนวน Token สูงสุดที่โมเดลสร้าง |
| `tools` | `array` | ไม่ | รายการเครื่องมือ (Function Calling) ที่โมเดลสามารถเรียกใช้ได้ |

#### ตัวอย่างการเรียกจากเทอร์มินัล (Curl)
```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "system", "content": "You are a helpful assistant."},
      {"role": "user", "content": "โปรดอธิบายว่าความพัวพันเชิงควอนตัมคืออะไร"}
    ],
    "stream": false
  }'
```

### 2. อินเทอร์เฟซ Responses
* **เส้นทาง**: `/v1/responses`
* **เมธอดคำขอ**: `POST`

> [!NOTE]
> หากไคลเอ็นต์ใช้รูปแบบ Request Body ของ Responses อยู่แล้ว สามารถเรียก `/v1/responses` ได้ โดยการคิดค่าบริการ โควตา และบันทึกการใช้งานยังคงมีผลตามปกติ

#### ตัวอย่างคำขอ
```json
{
  "model": "gpt-4o",
  "input": [
    {"role": "user", "content": "เนื้อหาคำขอแบบส่งต่อโดยตรง"}
  ],
  "stream": false
} 
```