# Penjanaan Imej Kling

Serasi OpenAI: `POST /v1/images/generations`. Laluan asal: `/v1/images/generations`, `/v1/images/omni-image`.

---

## 1. Contoh Kod Penyerahan Tugas Penjanaan Imej (POST)

* **HTTP Method**: `POST`
* **Laluan Permintaan**: `https://{{domain}}/v1/images/generations`
* **Pengepala Pengesahan**: `Authorization: Bearer sk-your_token`

### A. Teks ke Imej Klasik (dengan Kawalan Nisbah & Gesaan Negatif)

Anda boleh mengawal hasil penjanaan dengan menentukan nisbah, resolusi dan gesaan negatif.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Jalanan bandar yang sibuk pada malam hujan dengan pantulan lampu neon di atas jalan yang basah, gaya sci-fi realistik, pencahayaan malap sinematik, resolusi 4K",
    "negative_prompt": "kualiti rendah, kabur, anatomi rosak, herot, hodoh",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Imej ke Imej & Rujukan Berbilang Subjek (Image-to-Image / Subject Image)

Hantar `image` / `image_urls` untuk penjanaan imej ke imej atau rujukan subjek (1 imej untuk imej ke imej, berbilang imej untuk rujukan subjek).
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Lukis semula reka bentuk watak kartun daripada imej pertama dan gabungkannya ke dalam latar belakang dengan gaya dan aksi yang konsisten",
    "image_urls": [
      "https://example.com/assets/cartoon_char.png",
      "https://example.com/assets/background_scene.png"
    ],
    "ratio": "3:4",
    "n": 1
  }'
```

---

## 2. Kamus Parameter Lengkap

| Parameter | Jenis | Wajib | Lalai | Penerangan & Kekangan |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Ya** | - | Model penjanaan imej, seperti `kling-v3-omni`. |
| `prompt` | `string` | **Ya** | - | Gesaan penerangan imej, had maksimum 2,000 aksara. |
| `negative_prompt` | `string` | Tidak | - | Gesaan negatif. |
| `ratio` / `aspect_ratio` | `string` | Tidak | `"1:1"` | Nisbah bingkai. Pilihan: `"1:1"`, `"16:9"`, `"9:16"`, `"4:3"`, `"3:4"`. |
| `resolution` / `size` | `string` | Tidak | `"1k"` | Tahap resolusi: `"1k"` / `"2k"`. |
| `image` | `string / array` | Tidak | - | URL imej rujukan (rentetan atau tatasusunan). |
| `image_urls` | `array` | Tidak | - | Tatasusunan URL imej rujukan. |
| `n` | `integer` | Tidak | `1` | Bilangan imej yang dijana, lazimnya `1`–`4`. |
| `watermark` | `boolean` | Tidak | `false` | `true` tambah tera air / `false` tiada tera air. |
| `response_format` | `string` | Tidak | `"url"` | `"url"` atau `"b64_json"`. |

---

## 3. Contoh Hasil Respons (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_kling_city.png"
    }
  ]
}
```
