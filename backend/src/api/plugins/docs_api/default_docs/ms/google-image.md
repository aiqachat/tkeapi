# Penjanaan Imej Gemini

Serasi OpenAI: `POST /v1/images/generations`. Laluan asal rasmi: `POST /v1/models/{model}:generateContent` (serasi dengan `/v1beta/models/{model}:generateContent`). [API Penjanaan Imej](https://ai.google.dev/gemini-api/docs/image-generation?hl=zh-cn)

---

## 1. Contoh Kod Penyerahan Tugas Penjanaan Imej (POST)

* **HTTP Method**: `POST`
* **Laluan Permintaan**: `https://{{domain}}/v1/images/generations`
* **Pengepala Pengesahan**: `Authorization: Bearer sk-your_token`

### A. Teks ke Imej Klasik (dengan Kawalan Nisbah & Resolusi)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Taman Jepun disinari cahaya matahari dengan kelopak bunga sakura berguguran, kolam yang jernih, kesan cahaya dan bayang sangat terperinci, gaya anime Makoto Shinkai",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Imej ke Imej (Image-to-Image) / Penjanaan dengan Imej Rujukan

Enjin imej Gemini menyokong penghantaran URL imej web terus atau data `data:image/png;base64,...` untuk melaksanakan penjanaan imej ke imej atau rujukan berbilang imej.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Jadikan kucing ini kelihatan lebih sci-fi dalam pemandangan ini, tambahkan mata mekanikal bercahaya, gaya realistik siberpunk",
    "image": "https://example.com/assets/my_cat.png",
    "ratio": "1:1",
    "resolution": "1k",
    "response_format": "url"
  }'
```

### C. Penjanaan dengan Rujukan Berbilang Imej

Semasa menghantar berbilang imej rujukan, gunakan tatasusunan `image_urls` (atau tatasusunan `image`). Sesuai untuk gabungan watak + pemandangan, gaya + subjek dan gubahan berbilang bahan.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Gunakan penampilan watak daripada imej pertama dan suasana kafe daripada imej kedua, gaya ilustrasi seragam, pencahayaan semula jadi yang hangat",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/cafe_scene.png"
    ],
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

Juga menyokong campuran Base64 (boleh digabungkan dengan URL dalam tatasusunan):

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Letakkan individu daripada imej pertama ke dalam latar belakang imej kedua, kekalkan konsistensi cahaya dan bayang",
    "image": [
      "https://example.com/person.png",
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg..."
    ],
    "ratio": "1:1",
    "resolution": "1k"
  }'
```

### D. Penjanaan Imej Berpandukan Carian (Search Grounding)

Boleh mengaktifkan carian web untuk membantu mendapatkan maklumat visual terkini semasa melukis.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Lakarkan gambar rajah reka bentuk konsep telefon pintar terbaharu tahun 2026 yang menampilkan skrin lutsinar",
    "google_search": true,
    "google_image_search": true,
    "ratio": "16:9",
    "resolution": "1k"
  }'
```

### E. Panggilan Penjanaan Imej Format Asal Rasmi Gemini (POST /v1/models/{model}:generateContent)

Jika aplikasi klien anda (seperti Google GenAI SDK, ComfyUI, pemalam aliran kerja, dll.) menggunakan struktur permintaan asal rasmi Google, hanya panggil titik akhir rasmi menggunakan kunci API platform ini:

```bash
curl -X POST https://{{domain}}/v1/models/gemini-3-pro-image:generateContent \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [
          { "text": "Taman Jepun disinari cahaya matahari dengan bunga sakura berguguran, kesan cahaya dan bayang sangat terperinci, gaya anime Makoto Shinkai" }
        ]
      }
    ],
    "generationConfig": {
      "imageConfig": {
        "aspectRatio": "16:9",
        "imageSize": "1K"
      },
      "responseModalities": [
        "IMAGE"
      ]
    }
  }'
```

---

## 2. Kamus Parameter Lengkap

| Parameter | Jenis | Wajib | Lalai | Penerangan & Kekangan |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Ya** | - | Cth., `gemini-3.1-flash-image-preview`. |
| `prompt` | `string` | **Ya** | - | Gesaan penerangan visual. |
| `image` | `string / array` | Tidak | - | URL imej rujukan atau Base64 (tunggal atau tatasusunan). |
| `image_urls` | `array` | Tidak | - | Tatasusunan URL rujukan berbilang imej; pilihan alternatif kepada `image`, disyorkan untuk berbilang imej. |
| `ratio` | `string` | Tidak | `"1:1"` | Nisbah aspek: `"1:1"` / `"3:4"` / `"4:3"` / `"9:16"` / `"16:9"`. Keutamaan lebih tinggi daripada `size`. |
| `resolution` | `string` | Tidak | `"1k"` | Tahap resolusi: `"1k"` / `"2k"` / `"4k"`. Keutamaan lebih tinggi daripada `size`. |
| `size` | `string` | Tidak | - | Penulisan serasi: dengan titik bertindih (cth., `"16:9"`) menandakan nisbah; tanpa titik bertindih (cth., `"1k"`) menandakan resolusi. **Jangan hantar nilai piksel seperti `"1024x1024"`**. |
| `response_format` | `string` | Tidak | `"url"` | `"url"` atau `"b64_json"`. |
| `n` | `integer` | Tidak | `1` | Bilangan imej yang dijana. |
| `google_search` | `boolean` | Tidak | `false` | `true` aktifkan / `false` matikan Google Search. |
| `google_image_search` | `boolean` | Tidak | `false` | `true` aktifkan / `false` matikan bantuan carian imej. |

---

## 3. Contoh Hasil Respons (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_gemini_garden.png"
    }
  ]
}
```
