# คู่มืออินเทอร์เฟซแบบดั้งเดิมของ Anthropic Claude

เส้นทางที่เข้ากันได้กับ Anthropic Messages สามารถส่ง Request Payload ของ Claude ได้โดยตรง (เช่น `claude-3-5-sonnet-20241022`) [เอกสารทางการ Messages API](https://docs.anthropic.com/en/api/messages)

### 1. การสนทนาสร้างข้อความ (Messages API)
* **เส้นทางคำขอ**: `/v1/messages`
* **เมธอดคำขอ**: `POST`

#### คำอธิบายพารามิเตอร์คำขอหลัก
* **model** (string, จำเป็น)
  ระบุชื่อโมเดล Claude เช่น `claude-3-5-sonnet-20241022`
* **messages** (array, จำเป็น)
  อาร์เรย์ข้อมูลประวัติการสนทนา มีโครงสร้างเช่น `[{"role": "user", "content": "สวัสดี"}]`
* **max_tokens** (integer, จำเป็น)
  ขีดจำกัดจำนวน Token สูงสุดที่สร้าง หมายเหตุ: โปรโตคอลทางการของ Anthropic กำหนดให้ต้องระบุพารามิเตอร์นี้
* **system** (string, ไม่บังคับ)
  พรอมต์ระบบ (System Prompt) ใช้สำหรับกำหนดบทบาทและพฤติกรรมของโมเดล
* **stream** (boolean, ไม่บังคับ)
  `true` ส่งคืนแบบสตรีมทีละตัวอักษร (SSE) / `false` ส่งคืนครบทั้งหมดครั้งเดียว (ค่าเริ่มต้น `false`)
* **temperature** (number, ไม่บังคับ)
  อุณหภูมิการสุ่มตัวอย่าง อยู่ระหว่าง `0.0` ถึง `1.0`

#### ตัวอย่างการเรียกใช้งาน (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "สวัสดี ช่วยอธิบายจุดเด่นหลักของคุณในหนึ่งประโยค"}
    ]
  }'
```

### 2. วิธีการยืนยันตัวตนของอินเทอร์เฟซ
เมื่อเรียกใช้อินเทอร์เฟซแบบดั้งเดิมของ Claude เกตเวย์รองรับส่วนหัวคำขอสำหรับยืนยันตัวตนสองรูปแบบต่อไปนี้:
1. **การยืนยันตัวตนแบบ Bearer Token มาตรฐาน (แนะนำ)**:
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **ส่วนหัว API Key ทางการของ Anthropic**:
   ```http
   x-api-key: sk-your_token
   ```