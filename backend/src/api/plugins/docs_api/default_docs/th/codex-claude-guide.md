# คู่มือการเชื่อมต่อ Codex และ Claude Code

สำหรับไคลเอ็นต์ AI Agent (เช่น Codex, Claude Code ฯลฯ) คู่มือนี้อธิบายวิธีตั้งค่าอินเทอร์เฟซระบบ (System API) การตั้งค่าพร็อกซีเส้นทางโมเดล และการตั้งค่าการสอบถามโควตากับยอดคงเหลือของบัญชีในไคลเอ็นต์อย่างละเอียด

---

## 1. การเชื่อมต่อ Claude Code

### 1. การตั้งค่าอินเทอร์เฟซและโมเดล
* **โมเดลตระกูล Claude**: รองรับการใช้อินเทอร์เฟซมาตรฐาน `/v1/messages` ดูการตั้งค่าตามภาพด้านล่าง:

  ![การตั้งค่าอินเทอร์เฟซ Messages ใน Claude Code](/assets/docs/codex-claude/image1.png)

* **โมเดลขั้นสูง (เช่น GPT-5.6 / Grok-4.5)**: แนะนำให้ใช้อินเทอร์เฟซ `/v1/responses` ดูการตั้งค่าตามภาพด้านล่าง:

  ![การตั้งค่าอินเทอร์เฟซ Responses ใน Claude Code](/assets/docs/codex-claude/image2.png)

  > [!TIP]
  > ในการตั้งค่าไคลเอ็นต์ ต้องคลิก "Fetch Model List" (ดึงรายการโมเดล) ก่อน จึงจะปรากฏเมนูแบบเลื่อนลงของโมเดลที่เรียกใช้ได้

### 2. การตั้งค่าพร็อกซีและเส้นทาง
* หลังจากเพิ่มช่องทางโมเดลแล้ว โปรดตรวจสอบให้แน่ใจว่าได้ทำเครื่องหมายและ **เปิดใช้งานพร็อกซี** แล้ว:

  ![การตั้งค่าเปิดใช้งานพร็อกซี](/assets/docs/codex-claude/image3.png)

* นอกจากนี้โปรดตรวจสอบว่าได้เปิดใช้งาน **Smart Routing (การกำหนดเส้นทางอัจฉริยะ)** หรือไม่:

  ![การตรวจสอบการเปิดใช้งานเส้นทาง](/assets/docs/codex-claude/image4.png)

### 3. การตั้งค่าการสอบถามโควตา
หากต้องการแสดงยอดคงเหลือและปริมาณการใช้โควตาของบัญชีอินเทอร์เฟซระบบ แบบเรียลไทม์ในไคลเอ็นต์ สามารถกำหนดฟังก์ชันตัวแยกข้อมูล (Extractor) ดังต่อไปนี้:

```javascript
({
  request: {
    url: "{{baseUrl}}/v1/balance",
    method: "GET",
    headers: {
      "Authorization": "Bearer {{apiKey}}"
    }
  },
  extractor: function (response) {
    if (response.success) {
      return {
        planName: "ยอดเงินคงเหลือในบัญชีผู้ใช้",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "CNY"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "การค้นหาล้มเหลว"
    };
  }
})
```

---

## 2. การเชื่อมต่อ Codex

### 1. การตั้งค่าอินเทอร์เฟซและโมเดล
* **โมเดลขนาดใหญ่รุ่นใหม่ (เช่น GPT-5.6 / Grok-4.5)**: แนะนำให้ใช้อินเทอร์เฟซ `/v1/responses` ดูการตั้งค่าตามภาพด้านล่าง (ต้องคลิก "Fetch Model List" เพื่อแสดงเมนูแบบเลื่อนลง):

  ![การตั้งค่า Responses ใน Codex](/assets/docs/codex-claude/image5.png)

* **โมเดลทั่วไป (เช่น DeepSeek, GLM ฯลฯ)**: สามารถใช้อินเทอร์เฟซ `/v1/chat/completions` (Chat) มาตรฐานได้ ดูการตั้งค่าตามภาพหน้าจอต่อไปนี้:

  ![การตั้งค่า Chat ใน Codex 1](/assets/docs/codex-claude/image6.png)

  ![การตั้งค่า Chat ใน Codex 2](/assets/docs/codex-claude/image7.png)

> [!WARNING]
> **ข้อควรทราบเกี่ยวกับการเชื่อมต่อโมเดลตระกูล Claude**:
> โมเดล Claude บนแพลตฟอร์มรองรับอินเทอร์เฟซ Chat ด้วยเช่นกัน แต่ไคลเอ็นต์ Codex อาจส่งพารามิเตอร์ที่ไม่เข้ากันกับ Claude เข้ามา ดังนั้น **ห้ามใช้ Codex เรียก Claude ผ่านอินเทอร์เฟซ Chat** โปรดเปลี่ยนไปใช้อินเทอร์เฟซเฉพาะของ Claude แทน

### 2. การตั้งค่าการสอบถามยอดคงเหลือ
สคริปต์ตัวแยกข้อมูลสำหรับสอบถามยอดเงินคงเหลือในบัญชีบนไคลเอ็นต์ Codex มีดังนี้:

```javascript
({
  request: {
    url: "{{baseUrl}}/balance",
    method: "GET",
    headers: {
      "Authorization": "Bearer {{apiKey}}"
    }
  },
  extractor: function (response) {
    if (response.success) {
      return {
        planName: "ยอดเงินคงเหลือในบัญชีผู้ใช้",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "USD"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "การค้นหาล้มเหลว"
    };
  }
})
```

---

## 3. คำถามที่พบบ่อยและคำแนะนำ (QA)

### 1. เหตุใดการใช้พรอมต์แคชของไคลเอ็นต์ Agent จึงค่อนข้างสูง
ไคลเอ็นต์ Agent เช่น Codex และ Claude Code จะแนบ System Prompt (พรอมต์ระบบ) และนิยามเครื่องมือขนาดยาวมาให้โดยอัตโนมัติเมื่อส่งคำขอ ดังนั้นแม้การสนทนาต่อรอบจะมีอินพุต/เอาต์พุตไม่กี่ตัวอักษร ก็อาจมีการใช้ Prompt Token ในปริมาณหนึ่งเนื่องจากพรอมต์ตั้งต้นมีขนาดใหญ่

![พรอมต์ระบบของ Agent และกลไกแคช](/assets/docs/codex-claude/image8.png)

### 2. เงื่อนไขการเข้าถึงแคช (Cache Hit)
Context Caching (การแคชบริบท) โดยปกติจะต้องสนทนา **ต่อเนื่องหลายรอบ** จึงจะเข้าถึงแคชและได้รับส่วนลดแคช คำขอเดี่ยวแบบแยกอิสระโดยทั่วไปจะไม่เข้าถึงแคช
