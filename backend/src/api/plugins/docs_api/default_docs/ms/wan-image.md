# Penjanaan Imej Qwen

Serasi OpenAI: `POST /v1/images/generations`. Laluan natif: `/api/v1/services/aigc/multimodal-generation/generation`. [API Penjanaan Imej](https://help.aliyun.com/zh/model-studio/qwen-image-generation-and-editing-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_2_0_0.4ef45598uDMl78)

> Rujuk "Senarai Model Terbuka" platform untuk ID model yang tepat. Pada laluan serasi OpenAI, gunakan **`prompt` + `image` / `image_urls`**; `messages`, `style`, dan `quality` tidak disokong.

---

## 1. Penyepaduan Serasi OpenAI (POST)

* **Laluan**: `https://{{domain}}/v1/images/generations`
* **Pengesahan**: `Authorization: Bearer sk-your_token`

### A. Teks-ke-Imej

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Pemandangan malam bandar siberpunk, pantulan neon, fotorealisme ultra jelas, komposisi sinematik",
    "size": "1024*1024",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Rujukan Imej Tunggal / Imej-ke-Imej

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Watak daripada imej rujukan berdiri di tepi tingkap perpustakaan memandang ke kejauhan, pencahayaan semula jadi sinematik",
    "image": "https://example.com/assets/character_face.jpg",
    "size": "1024*1024",
    "n": 1
  }'
```

### C. Penjanaan dengan Rujukan Berbilang Imej

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Gunakan penampilan watak daripada imej 1 dan suasana adegan daripada imej 2, gaya ilustrasi seragam, cahaya semula jadi yang hangat",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/scene.png"
    ],
    "size": "1280*720",
    "n": 2
  }'
```

### D. Gesaan Negatif

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Pemandangan malam bandar siberpunk, pantulan neon, fotorealisme ultra jelas",
    "negative_prompt": "kabur, kualiti rendah, herot, tera air",
    "size": "1024*1024",
    "n": 1
  }'
```

---

## 2. Kamus Parameter Serasi OpenAI

| Parameter | Jenis | Wajib | Penerangan |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Ya | cth., `qwen-image-3.0-pro` |
| `prompt` | `string` | Ya | Penerangan visual |
| `negative_prompt` | `string` | Tidak | Gesaan negatif |
| `image` | `string / array` | Tidak | URL imej rujukan; rentetan tunggal atau tatasusunan URL |
| `image_urls` | `array` | Tidak | Tatasusunan URL rujukan berbilang imej (setara dengan tatasusunan `image`; gunakan salah satu) |
| `size` | `string` | Tidak | cth., `1024*1024`, `1280*720`; `1024x1024` ditukar secara automatik kepada `*` |
| `n` | `integer` | Tidak | Bilangan imej yang dijana, lalai `1` |
| `response_format` | `string` | Tidak | `url` (lalai, pautan imej) atau `b64_json` (pengekodan Base64) |

---

## 3. Laluan Natif Alibaba Bailian (Ringkas)

| Keupayaan | Laluan |
| :--- | :--- |
| Serahan Imej | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Pertanyaan tak segerak | `GET /api/v1/tasks/{task_id}` |

Muatan yang sudah mengandungi struktur `input` / `parameters` rasmi diteruskan secara langsung tanpa perubahan; tugasan tak segerak memerlukan pengepala `X-DashScope-Async: enable`.

---

## 4. Contoh Respons (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/qwen_img_1.png" },
    { "url": "https://example.com/output/qwen_img_2.png" }
  ]
}
```
