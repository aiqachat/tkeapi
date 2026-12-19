# สร้างรูปภาพ Seedream

รองรับ OpenAI: `POST /v1/images/generations` พาธดั้งเดิม: `/api/v3/images/generations` [เอกสารทางการ Seedream 5.5](https://docs.volcengine.com/docs/ark/seedream-5-5?lang=zh) · [Image Generation API](https://www.volcengine.com/docs/82379/1541523)

> [!IMPORTANT]
> **ความแตกต่างหลักของโมเดล**:
> * **Seedream 5.5 (`doubao-seedream-5-5-261028`)** [รุ่นเรือธงล่าสุด]: อัปเกรด**ความคงเส้นคงวาในการแก้ไขหลายรอบ**, **สร้างภาพ RGBA พื้นหลังโปร่งใสโดยตรง** ทั้งจากข้อความและภาพอ้างอิงสูงสุด 10 ภาพ (ไม่ต้องมีช่องโปร่งใสมาก่อน), **แยกเลเยอร์ละเอียด** (พื้นหลัง 1 + สูงสุด **99** เลเยอร์ผ่าน `layer_decomposition_options.max_images`) และ **Rich-Text OCR** (`text_recognition: true`) ค่าเริ่มต้น: `output_format: "png"`, `background: "auto"` **ไม่รองรับภาพชุด (`n > 1`), ค้นหาเว็บ และสตรีมมิง**
> * **Seedream 5.0 Flash (`doubao-seedream-5-0-flash-260915`)** [เร็ว] / **5.0 Pro (`doubao-seedream-5-0-pro-260628`)**: ภาพเดี่ยว, แก้ไขแบบโต้ตอบ, แยกเลเยอร์ (1 + สูงสุด 16 เลเยอร์) และพื้นหลังโปร่งใส (รับเฉพาะ PNG โปร่งใส 1 ภาพ) ค่าเริ่มต้น: `jpeg`, `opaque` **ไม่รองรับภาพชุด, OCR, ค้นหาเว็บ และสตรีมมิง**
> * **Seedream 5.0 Lite (`doubao-seedream-5-0-260128`) / 4.5 (`doubao-seedream-4-5-251128`)** [ภาพชุด]: รองรับ**สร้างภาพชุด (`n: 2~15`)**, ค้นหาเว็บ (5.0 Lite เท่านั้น) และสตรีมมิง; ไม่รองรับแยกเลเยอร์, RGBA และ OCR

---

## 1. ตัวอย่างคำขอ (POST)

* **พาธ**: `https://{{domain}}/v1/images/generations`
* **ยืนยันตัวตน**: `Authorization: Bearer sk-your_token`

### A. สร้างภาพเดี่ยว (แนะนำ Seedream 5.5 / 5.0 Flash)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "สุนัขชิบะอินุสวมชุดเทศกาลสีแดงใต้โคมแดง ภาพประกอบอบอุ่น",
    "size": "2K",
    "watermark": false
  }'
```

### B. สร้างภาพชุด (เฉพาะ 5.0 Lite / 4.5)

เมื่อส่ง `n` (2–15) เกตเวย์จะแปลงเป็น `sequential_image_generation: "auto"` และ `sequential_image_generation_options: {"max_images": n}` อัตโนมัติ **5.5 / 5.0 Flash / 5.0 Pro ไม่รองรับภาพชุด**

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-0-260128",
    "prompt": "การ์ตูน 4 ช่อง ลูกแมวสำรวจป่าเวทมนตร์ ภาพประกอบอบอุ่น",
    "size": "2K",
    "n": 4,
    "watermark": false
  }'
```

### C. ภาพต่อภาพ / แก้ไขต่อเนื่องหลายรอบ

5.5 / 5.0 Flash / 5.0 Pro รับภาพอ้างอิง 1–10 ภาพ (รองรับพิกัด `<bbox>x1 y1 x2 y2</bbox>`); Lite / 4.5 รับ 1–14 ภาพ สำหรับ **Seedream 5.5** แนะนำใช้ภาพ RGB ร่วมกับ `background: "opaque"` เพื่อความคงเส้นคงวาสูงสุดระหว่างรอบ

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "ใส่แว่นกันแดดทรงกลมวินเทจให้ตัวละคร โดยคงใบหน้า ทรงผม เสื้อผ้า พื้นหลัง และองค์ประกอบเดิมไว้ทั้งหมด",
    "image": [
      "https://example.com/assets/portrait_round1.png"
    ],
    "size": "2K",
    "output_format": "png",
    "background": "opaque",
    "watermark": false
  }'
```

### D. ภาพ RGBA พื้นหลังโปร่งใสโดยตรง (`background: "transparent"`)

* **Seedream 5.5**: รองรับทั้ง**ข้อความเป็น RGBA** และ**ภาพเป็น RGBA** (สูงสุด 10 ภาพอ้างอิงทั่วไป ไม่ต้องโปร่งใสมาก่อน)
* **Seedream 5.0 Flash / Pro**: เฉพาะ PNG โปร่งใส 1 ภาพ
* เมื่อตั้ง `background: "transparent"` ต้องใช้ `output_format: "png"` (`jpeg` จะเกิดข้อผิดพลาด)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "สแตนดี้อะคริลิกใสสไตล์คอลลาจคริสต์มาส ขอบขาวบาง พื้นหลังโปร่งใส",
    "size": "2K",
    "output_format": "png",
    "background": "transparent",
    "watermark": false
  }'
```

### E. แยกเลเยอร์ละเอียด & Rich-Text OCR (`layer_decomposition`)

* **Seedream 5.5**: ภาพเข้า 1 ภาพ → **พื้นหลัง 1 (`z_index=0`) + เลเยอร์ PNG โปร่งใสสูงสุด 99 เลเยอร์** กำหนดจำนวนด้วย `layer_decomposition_options.max_images` (`2–100`, ค่าเริ่มต้น `30`) และเปิด `text_recognition: true` เพื่อดึง OCR สำหรับเลเยอร์ข้อความมาตรฐาน
* **Seedream 5.0 Flash / Pro**: สูงสุด 1 พื้นหลัง + 16 เลเยอร์ ไม่รองรับ `layer_decomposition_options` และ OCR
* หมายเหตุ: **ห้าม**ส่ง `background` ขณะแยกเลเยอร์ (จะเกิดข้อผิดพลาด); `output_format` มีผลกับพื้นหลังเท่านั้น เลเยอร์เป็น PNG โปร่งใสเสมอ และ `size` เริ่มต้นเป็น `auto`

```json
{
  "model": "doubao-seedream-5-5-261028",
  "prompt": "แยกหัวข้อข้อความ ภาพประกอบหลัก และของตกแต่งออกเป็นเลเยอร์อิสระ พร้อมเติมพื้นหลังให้สมบูรณ์",
  "image": "https://example.com/poster.png",
  "layer_decomposition": true,
  "layer_decomposition_options": {
    "max_images": 30,
    "text_recognition": true
  },
  "size": "auto",
  "output_format": "png",
  "watermark": false
}
```

---

## 2. พจนานุกรมพารามิเตอร์

| พารามิเตอร์ | ชนิด | จำเป็น | ค่าเริ่มต้น | คำอธิบาย |
| :--- | :--- | :--- | :--- | :--- |
| `model` | string | **ใช่** | - | `doubao-seedream-5-5-261028`, `doubao-seedream-5-0-flash-260915`, `doubao-seedream-5-0-pro-260628`, `doubao-seedream-5-0-260128` |
| `prompt` | string | ตามเงื่อนไข | - | คำอธิบายหรือคำสั่งแก้ไข (เว้นว่างได้เมื่อแยกเลเยอร์อัตโนมัติ) |
| `image` / `image_urls` | string / array | ไม่ | - | URL หรือ Base64 ตัวพิมพ์เล็ก (`data:image/png;base64,...`) 5.5/5.0: 1–10 ภาพ (≤30 MB, `[196, 6000×6000]`); แยกเลเยอร์: 1 `png/jpeg` (`[512×512, 6000×6000]`); Lite/4.5: 1–14 |
| `size` / `resolution` | string | ไม่ | `"2K"` (`"auto"` แยกเลเยอร์) | โหมด 1: `1K`/`1.5K`/`2K` (แยกเลเยอร์ + `auto`; Lite `2K`/`3K`/`4K`) โหมด 2 (สร้างภาพเท่านั้น): `WxH` พิกเซล (`[921600, 4624220]`, สัดส่วน `[1/16, 16]`) |
| `n` | integer | ไม่ | `1` | จำนวนภาพ (1–15) `n > 1` ใช้ได้เฉพาะ 5.0 Lite / 4.5 |
| `sequential_image_generation` | string | ไม่ | `"disabled"` | `"auto"` / `"disabled"` (Lite / 4.5 เท่านั้น) |
| `sequential_image_generation_options` | object | ไม่ | - | เช่น `{"max_images": 4}` (Lite / 4.5 เท่านั้น) |
| `layer_decomposition` | boolean | ไม่ | `false` | `true` เปิดแยกเลเยอร์ / `false` สร้างภาพปกติ (5.5: 1+≤99; 5.0 Flash/Pro: 1+≤16) |
| `layer_decomposition_options` | object | ไม่ | - | **เฉพาะ Seedream 5.5**: `max_images` (`[2, 100]`, เริ่มต้น `30`), `text_recognition` (boolean: `true` เปิด / `false` ปิด OCR, เริ่มต้น `false`) |
| `background` | string | ไม่ | 5.5:`"auto"`<br>5.0:`"opaque"` | `auto` / `transparent` / `opaque` **สร้างภาพเท่านั้น**; `transparent` ต้องใช้ `output_format: "png"` |
| `output_format` | string | ไม่ | 5.5:`"png"`<br>5.0:`"jpeg"` | `png` / `jpeg` (แยกเลเยอร์ใช้กับพื้นหลังเท่านั้น) |
| `response_format` | string | ไม่ | `"url"` | `url` (ใช้ได้ 24 ชม.) หรือ `b64_json` |
| `watermark` | boolean | ไม่ | `true` | `true` เพิ่มลายน้ำมุมขวาล่าง / `false` ไม่เพิ่ม |
| `web_search` | boolean | ไม่ | `false` | `true` เปิด / `false` ปิดค้นหาเว็บ (**5.0 Lite เท่านั้น**) |
| `stream` | boolean | ไม่ | `false` | `true` สตรีมมิง / `false` ส่งคืนครั้งเดียว (5.0 Lite / 4.5 เท่านั้น) |
| `seed` | integer | ไม่ | - | จำนวนเต็ม Seed แบบสุ่ม (ไม่ระบุคือสุ่ม, ค่าเดิมทำซ้ำได้) |

---

## 3. โครงสร้างผลลัพธ์ & Rich-Text OCR

* **ปกติ**: `data[].url` (อายุ 24 ชม.) หรือ `data[].b64_json`
* **แยกเลเยอร์**: อาร์เรย์เรียงตาม `z_index` (`0` = พื้นหลัง; ที่เหลือเป็น PNG โปร่งใสพร้อม `bounding_box.absolute` และ `normalized` `[0, 1000]`)
* **Rich-Text OCR (เฉพาะ Seedream 5.5)**: เลเยอร์ข้อความมาตรฐานจะคืน `data[].text_recognition` (`text`, `lines[].bounding_box`, `lines[].runs[]` พร้อม `text` และ `style`: `similar_font_family`, `foreground_color`, `bold`, `italic`, `underline`, `strikethrough`, `shadow`, `translucent`)

---

## 4. ตารางเปรียบเทียบโมเดล

| ความสามารถ | Seedream 5.5 (ล่าสุด) | Seedream 5.0 Flash | Seedream 5.0 Pro | Seedream 5.0 Lite | Seedream 4.5 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Model ID** | `doubao-seedream-5-5-261028` | `doubao-seedream-5-0-flash-260915` | `doubao-seedream-5-0-pro-260628` | `doubao-seedream-5-0-260128` | `doubao-seedream-4-5-251128` |
| **ภาพเดี่ยว** | ✅ | ✅ | ✅ | ✅ | ✅ |
| **ภาพชุด (`n > 1`)** | ❌ (n=1) | ❌ (n=1) | ❌ (n=1) | ✅ (≤15) | ✅ (≤15) |
| **ภาพอ้างอิง** | 1–10 | 1–10 | 1–10 | 1–14 | 1–14 |
| **RGBA (ข้อความ)** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **RGBA (ภาพ)** | ✅ (≤10 ทั่วไป) | ⚠️ 1 PNG โปร่งใส | ⚠️ 1 PNG โปร่งใส | ❌ | ❌ |
| **แยกเลเยอร์** | ✅ (1 + ≤99) | ✅ (1 + ≤16) | ✅ (1 + ≤16) | ❌ | ❌ |
| **จำกัดจำนวน (`max_images`)** | ✅ (2–100, เริ่ม 30) | ❌ | ❌ | ❌ | ❌ |
| **Rich-Text OCR** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **ค้นหา / สตรีม** | ❌ / ❌ | ❌ / ❌ | ❌ / ❌ | ✅ / ✅ | ❌ / ✅ |
| **รูปแบบ / พื้นหลังเริ่มต้น** | `png` / `auto` | `jpeg` / `opaque` | `jpeg` / `opaque` | `jpeg` / — | `jpeg` / — |
