# Penjanaan Imej Seedream

Serasi OpenAI: `POST /v1/images/generations`. Laluan asli: `/api/v3/images/generations`. [Dokumen Rasmi Seedream 5.5](https://docs.volcengine.com/docs/ark/seedream-5-5?lang=zh) · [Image Generation API](https://www.volcengine.com/docs/82379/1541523)

> [!IMPORTANT]
> **Perbezaan Utama Model**:
> * **Seedream 5.5 (`doubao-seedream-5-5-261028`)** [Utama Terkini]: Meningkatkan **konsistensi suntingan berbilang pusingan**, **RGBA lutsinar asli** untuk teks-ke-imej dan imej-ke-imej (hingga 10 rujukan biasa tanpa saluran alfa diperlukan), **penguraian lapisan terperinci** (1 asas + hingga **99** lapisan melalui `layer_decomposition_options.max_images`) dan **OCR teks kaya** (`text_recognition: true`). Lalai: `output_format: "png"`, `background: "auto"`. **Tiada penjanaan berkumpulan (`n > 1`), carian web atau penstriman**.
> * **Seedream 5.0 Flash (`doubao-seedream-5-0-flash-260915`)** [Pantas] / **5.0 Pro (`doubao-seedream-5-0-pro-260628`)**: Imej tunggal, suntingan interaktif, penguraian lapisan (1 + hingga 16 lapisan), dan latar lutsinar (hanya 1 PNG RGBA). Lalai: `jpeg` & `opaque`. **Tiada kumpulan, OCR, carian web atau penstriman**.
> * **Seedream 5.0 Lite (`doubao-seedream-5-0-260128`) / 4.5 (`doubao-seedream-4-5-251128`)** [Kumpulan]: Menyokong **penjanaan berkumpulan (`n: 2~15`)**, carian web (5.0 Lite sahaja) dan penstriman; tiada lapisan, RGBA atau OCR.

---

## 1. Contoh Permintaan (POST)

* **Laluan**: `https://{{domain}}/v1/images/generations`
* **Pengesahan**: `Authorization: Bearer sk-your_token`

### A. Imej Tunggal (Disyorkan: Seedream 5.5 / 5.0 Flash)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Seekor Shiba Inu berpakaian perayaan merah di bawah tanglung merah, ilustrasi mesra",
    "size": "2K",
    "watermark": false
  }'
```

### B. Penjanaan Berkumpulan (5.0 Lite / 4.5 Sahaja)

Menghantar `n` (2–15) ditukar secara automatik kepada `sequential_image_generation: "auto"` dan `sequential_image_generation_options: {"max_images": n}`. **Tidak disokong pada 5.5 / 5.0 Flash / 5.0 Pro**.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-0-260128",
    "prompt": "Komik 4 panel anak kucing meneroka hutan ajaib, ilustrasi hangat",
    "size": "2K",
    "n": 4,
    "watermark": false
  }'
```

### C. Imej-ke-Imej / Suntingan Konsisten Berbilang Pusingan

5.5 / 5.0 Flash / 5.0 Pro menerima 1–10 rujukan (termasuk `<bbox>x1 y1 x2 y2</bbox>`); Lite / 4.5 menerima 1–14. Bagi **Seedream 5.5**, gunakan imej RGB dengan `background: "opaque"` untuk konsistensi terbaik antara pusingan.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Tambahkan cermin mata hitam bulat vintaj sambil mengekalkan ciri wajah, gaya rambut, pakaian, latar belakang dan komposisi",
    "image": [
      "https://example.com/assets/portrait_round1.png"
    ],
    "size": "2K",
    "output_format": "png",
    "background": "opaque",
    "watermark": false
  }'
```

### D. Imej RGBA Lutsinar Asli (`background: "transparent"`)

* **Seedream 5.5**: Menyokong **teks-ke-RGBA** dan **imej-ke-RGBA** (hingga 10 rujukan biasa tanpa saluran alfa).
* **Seedream 5.0 Flash / Pro**: Hanya 1 PNG lutsinar sebagai input.
* Apabila `background: "transparent"` ditetapkan, `output_format` mesti **`png`** (`jpeg` menghasilkan ralat).

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Dirian akrilik lutsinar gaya kolaj Krismas dengan garisan putih nipis, latar lutsinar",
    "size": "2K",
    "output_format": "png",
    "background": "transparent",
    "watermark": false
  }'
```

### E. Penguraian Lapisan Terperinci & OCR Teks Kaya (`layer_decomposition`)

* **Seedream 5.5**: 1 imej → **1 asas (`z_index=0`) + hingga 99 lapisan PNG lutsinar**. Kawal bilangan dengan `layer_decomposition_options.max_images` (`2–100`, lalai `30`) dan aktifkan `text_recognition: true` untuk OCR teks kaya pada lapisan teks biasa.
* **Seedream 5.0 Flash / Pro**: 1 asas + hingga 16 lapisan; tiada `layer_decomposition_options` atau OCR.
* Nota: **Jangan** hantar `background` semasa penguraian lapisan (ralat). `output_format` hanya untuk imej asas; lapisan sentiasa PNG lutsinar dan `size` lalai ialah `auto`.

```json
{
  "model": "doubao-seedream-5-5-261028",
  "prompt": "Asingkan teks tajuk, ilustrasi utama dan hiasan kepada lapisan berasingan dengan latar asas yang dipulihkan secara semula jadi",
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

## 2. Kamus Parameter

| Parameter | Jenis | Wajib | Lalai | Penerangan |
| :--- | :--- | :--- | :--- | :--- |
| `model` | string | **Ya** | - | `doubao-seedream-5-5-261028`, `doubao-seedream-5-0-flash-260915`, `doubao-seedream-5-0-pro-260628`, `doubao-seedream-5-0-260128` |
| `prompt` | string | Bersyarat | - | Penerangan atau arahan suntingan (pilihan untuk penguraian automatik) |
| `image` / `image_urls` | string / array | Tidak | - | URL atau Base64 huruf kecil (`data:image/png;base64,...`). 5.5/5.0: 1–10 imej (≤30 MB, `[196, 6000×6000]`); lapisan: 1 `png/jpeg` (`[512×512, 6000×6000]`); Lite/4.5: 1–14 |
| `size` / `resolution` | string | Tidak | `"2K"` (`"auto"` lapisan) | Mod 1: `1K`/`1.5K`/`2K` (lapisan + `auto`; Lite `2K`/`3K`/`4K`). Mod 2 (penjanaan sahaja): `LxT` piksel (`[921600, 4624220]`, nisbah `[1/16, 16]`) |
| `n` | integer | Tidak | `1` | Bilangan (1–15). `n > 1` untuk 5.0 Lite / 4.5 sahaja |
| `sequential_image_generation` | string | Tidak | `"disabled"` | `"auto"` / `"disabled"` (Lite / 4.5 sahaja) |
| `sequential_image_generation_options` | object | Tidak | - | Cth. `{"max_images": 4}` (Lite / 4.5 sahaja) |
| `layer_decomposition` | boolean | Tidak | `false` | `true` aktifkan penguraian lapisan / `false` penjanaan imej biasa (5.5: 1 asas + ≤99 lapisan; 5.0 Flash/Pro: ≤16 lapisan) |
| `layer_decomposition_options` | object | Tidak | - | **Seedream 5.5 sahaja**: `max_images` (integer, `[2, 100]`, lalai `30`, termasuk asas & lapisan); `text_recognition` (boolean: `true` aktifkan / `false` matikan OCR teks kaya, lalai `false`) |
| `background` | string | Tidak | 5.5:`"auto"`<br>5.0:`"opaque"` | `auto` / `transparent` / `opaque`. **Penjanaan imej sahaja**; `transparent` memerlukan `output_format: "png"` |
| `output_format` | string | Tidak | 5.5:`"png"`<br>5.0:`"jpeg"` | `png` / `jpeg` (asas sahaja untuk lapisan) |
| `response_format` | string | Tidak | `"url"` | `url` (sah 24 jam) atau `b64_json` |
| `watermark` | boolean | Tidak | `true` | `true` tambah tera air AI penjuru kanan bawah / `false` tiada tera air |
| `web_search` | boolean | Tidak | `false` | `true` aktifkan / `false` matikan carian web (**5.0 Lite sahaja**; bukan 5.5 / 5.0 Flash / Pro) |
| `stream` | boolean | Tidak | `false` | `true` output strim / `false` sekaligus (5.0 Lite / 4.5 sahaja; bukan 5.5 / 5.0 Flash / Pro) |
| `seed` | integer | Tidak | - | Integer benih rawak (rawak jika tiada, nilai sama boleh diulang) |

---

## 3. Struktur Respons & OCR Teks Kaya

* **Biasa**: `data[].url` (sah 24 jam) atau `data[].b64_json`.
* **Lapisan**: Tatasusunan ikut `z_index` (`0` = asas; selebihnya PNG lutsinar dengan `bounding_box.absolute` dan `normalized` `[0, 1000]`).
* **OCR Teks Kaya (Seedream 5.5 sahaja)**: Lapisan teks biasa memulangkan `data[].text_recognition` (`text`, `lines[].bounding_box`, `lines[].runs[]` dengan `text` dan `style`: `similar_font_family`, `foreground_color`, `bold`, `italic`, `underline`, `strikethrough`, `shadow`, `translucent`).

---

## 4. Perbandingan Model

| Ciri | Seedream 5.5 (Terkini) | Seedream 5.0 Flash | Seedream 5.0 Pro | Seedream 5.0 Lite | Seedream 4.5 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Model ID** | `doubao-seedream-5-5-261028` | `doubao-seedream-5-0-flash-260915` | `doubao-seedream-5-0-pro-260628` | `doubao-seedream-5-0-260128` | `doubao-seedream-4-5-251128` |
| **Imej Tunggal** | ✅ | ✅ | ✅ | ✅ | ✅ |
| **Kumpulan (`n > 1`)** | ❌ (n=1) | ❌ (n=1) | ❌ (n=1) | ✅ (≤15) | ✅ (≤15) |
| **Rujukan** | 1–10 | 1–10 | 1–10 | 1–14 | 1–14 |
| **RGBA (Teks)** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **RGBA (Imej)** | ✅ (≤10 biasa) | ⚠️ 1 PNG RGBA | ⚠️ 1 PNG RGBA | ❌ | ❌ |
| **Lapisan** | ✅ (1 + ≤99) | ✅ (1 + ≤16) | ✅ (1 + ≤16) | ❌ | ❌ |
| **Had Lapisan (`max_images`)** | ✅ (2–100, lalai 30) | ❌ | ❌ | ❌ | ❌ |
| **OCR Teks Kaya** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **Carian / Strim** | ❌ / ❌ | ❌ / ❌ | ❌ / ❌ | ✅ / ✅ | ❌ / ✅ |
| **Format / Latar Lalai** | `png` / `auto` | `jpeg` / `opaque` | `jpeg` / `opaque` | `jpeg` / — | `jpeg` / — |
