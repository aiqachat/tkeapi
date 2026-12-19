# คู่มือการใช้งาน API วิดีโอแบบเนทีฟของ MiniMax

หากไคลเอนต์ของคุณใช้งาน Payload คำขอวิดีโอทางการของ MiniMax อยู่แล้ว คุณสามารถเปลี่ยน Base URL มาที่แพลตฟอร์มนี้ และใช้ Endpoint กับฟิลด์แบบเนทีฟของ MiniMax ได้ต่อเนื่องทันที [Video API](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

### 1. ส่งงานสร้างวิดีโอ
* **พาธ**: `/v2/video_generation`
* **เมธอดคำขอ**: `POST`

รองรับอาร์เรย์มัลติโมดอล `content` อย่างเป็นทางการ รวมถึงฟิลด์เนทีฟ เช่น `resolution`, `ratio`, `duration`, `callback_url` และ `aigc_watermark`

### 2. ตรวจสอบสถานะงาน
* **พาธ**: `/v2/query/video_generation/{task_id}`
* **เมธอดคำขอ**: `GET`

### 3. หมายเหตุด้านความเข้ากันได้
* หากคุณใช้ OpenAI SDK ให้เรียกผ่าน `/v1/video/generations` ต่อไปได้ตามปกติ
* หากคุณเชื่อมต่อกับ SDK หรือ Request Body ทางการของ MiniMax อยู่แล้ว ให้เรียกผ่าน `/v2/video_generation` ได้โดยตรง
* ทั้งสองช่องทางใช้สิทธิ์โมเดล ช่องทางการกำหนดเส้นทาง ระบบคิดค่าบริการ และบันทึกการใช้งาน (Logs) ชุดเดียวกัน