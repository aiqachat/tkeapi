# คู่มืออินเทอร์เฟซแบบดั้งเดิมของ Google Gemini

หากใช้ Google SDK หรือรูปแบบคำขอของ Gemini ให้เรียกตามเส้นทางด้านล่างด้วยคีย์ API ของแพลตฟอร์มนี้ได้เลย [เอกสารทางการ Gemini API](https://ai.google.dev/gemini-api/docs/generate-content/image-generation?hl=zh-cn)

### 1. การสร้างข้อความ (Non-stream)
* **เส้นทางแบบดั้งเดิมทางการ**: `/v1/models/{model}:generateContent` (เข้ากันได้กับ `/v1beta/models/{model}:generateContent`)
* **เมธอดคำขอ**: `POST`

### 2. การสร้างแบบสตรีม (Streaming)
* **เส้นทางแบบดั้งเดิมทางการ**: `/v1/models/{model}:streamGenerateContent` (เข้ากันได้กับ `/v1beta/models/{model}:streamGenerateContent`)
* **เมธอดคำขอ**: `POST`

#### ตัวอย่างเพย์โหลดคำขอหลัก
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [
        {
          "text": "โปรดสวมบทบาทเป็นผู้ช่วยด้านการเดินทางส่วนตัวของฉัน และวางแผนเส้นทางชมดอกซากุระในเกียวโต 3 วัน"
        }
      ]
    }
  ],
  "systemInstruction": {
    "parts": [
      {
        "text": "คุณคือนักวางแผนการเดินทางมืออาชีพที่มีน้ำเสียงเป็นกันเองและมีอารมณ์ขัน"
      }
    ]
  },
  "generationConfig": {
    "temperature": 0.4,
    "maxOutputTokens": 2000,
    "responseMimeType": "text/plain"
  }
}
```

### 3. อินเทอร์เฟซการโต้ตอบแบบรวม Interactions (v1 / v1beta)
* **เส้นทางแบบดั้งเดิมทางการ**: `/v1/interactions` (เข้ากันได้กับ `/v1beta/interactions`)
* **เมธอดคำขอ**: `POST`

อินเทอร์เฟซการโต้ตอบแบบรวมศูนย์ใหม่ของ Google Gemini รองรับการระบุ `model` (หรือ `agent`) และ `input` (ข้อความ มัลติโมดัล หรือการโต้ตอบหลายรอบ) โดยตรง พร้อมรองรับพารามิเตอร์แบบดั้งเดิม เช่น `system_instruction`, `tools`, `response_format` เป็นต้น

#### ตัวอย่างเพย์โหลดคำขอหลัก
```json
{
  "model": "gemini-2.5-flash",
  "input": "โปรดช่วยฉันวางแผนทริปชมดอกซากุระ 3 วันในเกียวโต",
  "system_instruction": "คุณคือนักวางแผนการเดินทางมืออาชีพที่มีน้ำเสียงเป็นกันเองและมีอารมณ์ขัน",
  "stream": false
}
```

#### วิธีการยืนยันตัวตน (เลือก 1 จาก 3)
* ส่วนหัวมาตรฐาน: `Authorization: Bearer sk-your_token`
* ส่วนหัว Google: `X-Goog-Api-Key: sk-your_token`
* พารามิเตอร์ต่อท้าย URL: `?key=sk-your_token`