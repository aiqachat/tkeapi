# ข้อความแชท (Anthropic)

เส้นทางที่เข้ากันได้กับ Anthropic: `POST /v1/messages` เหมาะสำหรับระบบที่เชื่อมต่อกับ Anthropic SDK หรือโปรโตคอลแบบดั้งเดิมอยู่แล้ว [Messages API](https://docs.anthropic.com/en/api/messages)

* **เส้นทาง**: `https://{{domain}}/v1/messages`
* **การยืนยันตัวตน**: `x-api-key: sk-your_token_here`
* **Header ที่จำเป็น**: `anthropic-version: 2023-06-01`
* **`max_tokens`**: จำเป็น

สำหรับข้อมูลหลายรูปแบบ (Multimodal) ให้ใช้ `content` เป็นอาร์เรย์ โดยรูปภาพใช้ `type: image` ซึ่ง **รองรับเฉพาะ base64** (`source.type = base64`) และไม่รองรับ URL

---

## 1. ข้อความล้วน

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "สวัสดี ช่วยแนะนำตัวคุณในหนึ่งประโยค"}
    ]
  }'
```

---

## 2. มัลติโมดัล: รูปภาพ + ข้อความ (Base64)

`data` ต้องเป็น **base64 ล้วน** (ห้ามมีคำนำหน้า `data:image/...;base64,`)

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/jpeg",
              "data": "<raw-base64>"
            }
          },
          { "type": "text", "text": "ในภาพนี้มีอะไรบ้าง อธิบายโดยสังเขป" }
        ]
      }
    ]
  }'
```

`media_type`: `image/jpeg`, `image/png`, `image/gif`, `image/webp`

---

## 3. มัลติโมดัล: เปรียบเทียบหลายภาพ

เพิ่ม `image` แบบ base64 ต่อเนื่องกันหลายภาพ แล้วปิดท้ายด้วย `text`:

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-a>"
            }
          },
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-b>"
            }
          },
          { "type": "text", "text": "เปรียบเทียบความแตกต่างระหว่างสองภาพนี้" }
        ]
      }
    ]
  }'
```

---

## 4. พารามิเตอร์ที่ใช้บ่อย

| พารามิเตอร์ | ประเภท | จำเป็น | คำอธิบาย |
| :--- | :--- | :--- | :--- |
| `model` | string | ใช่ | รหัสโมเดล Claude |
| `messages` | array | ใช่ | `content`: สตริง หรือ `[text / image(base64)]` |
| `max_tokens` | integer | ใช่ | ความยาวสูงสุดที่สร้าง |
| `stream` | boolean | ไม่ | `true` ส่งคืนแบบสตรีม (SSE) / `false` ส่งคืนครั้งเดียว (ค่าเริ่มต้น `false`) |
| `temperature` | number | ไม่ | 0~1 |
| `system` | string | ไม่ | พรอมต์ระบบ (ฟิลด์ระดับบนสุด ไม่อยู่ใน messages) |

SDK: ใช้ `anthropic` ทางการ กำหนด `base_url="https://{{domain}}"` (ระบบจะต่อ `/v1` ให้อัตโนมัติ) และใส่โทเค็นของแพลตฟอร์มนี้ใน `api_key`

> สำหรับแชทที่รองรับ OpenAI (`/v1/chat/completions`) โปรดดูที่เมนู "แชท Chat"
