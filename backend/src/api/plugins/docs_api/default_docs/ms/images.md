# API Penjanaan & Suntingan Imej

Titik akhir penjanaan imej serasi OpenAI. Panggil mengikut parameter dan contoh di bawah.

### 1. Penjanaan Imej (Image Generations)
* **Laluan**: `/v1/images/generations`
* **Kaedah Permintaan**: `POST`

#### Penerangan Parameter Permintaan Utama
| Nama Parameter | Jenis | Wajib | Penerangan |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Ya | Nama model penjanaan imej, seperti `gpt-image-2.5-flare` (OpenAI), `doubao-seedream-5-0-flash-260915` (Volcengine), `qwen-image-3.0-pro` (Alibaba Qwen) |
| `prompt` | `string` | Ya | Gesaan teks yang menerangkan gambaran visual yang dikehendaki |
| `n` | `integer` | Tidak | Bilangan imej yang dijana (lalai `1`. Nota: Volcengine Seedream 5.0 Flash / Pro hanya menyokong satu imej `n=1`; gunakan `seedream-5.0-lite` atau 4.5 untuk set berbilang imej) |
| `size` | `string` | Tidak | Saiz piksel (cth. `1024x1024`, `1536x1024`, `1024x1536`, `auto`), alternatif kepada `resolution` |
| `resolution` | `string` | Tidak | Tahap resolusi: `1k` / `2k` / `4k` (mengikut sokongan model), alternatif kepada `size` |
| `response_format` | `string` | Tidak | `url` (lalai) atau `b64_json`. Gerbang menyesuaikan diri dengan huluan secara automatik dan mengembalikan URL imej atau data Base64 mengikut format yang diminta |
| `output_format` | `string` | Tidak | Format imej: `png` / `jpeg` / `webp` |
| `watermark` | `boolean` | Tidak | `true` tambah tera air / `false` tiada tera air (lalai model jika tidak dihantar) |
| `web_search` | `boolean` | Tidak | `true` aktifkan / `false` matikan carian web (lalai `false`; berkesan untuk Volcengine/Gemini) |
| `ratio` | `string` | Tidak | Nisbah aspek: `1:1` / `16:9` / `9:16` / `4:3` / `3:4` / `3:2` / `2:3` / `21:9` (berkesan untuk Gemini/Kling) |
| `image` | `string / array` | Tidak | URL imej rujukan atau tatasusunan URL untuk imej ke imej (sambungan protokol OpenAI yang menyokong pautan imej web, tunggal atau berbilang) |
| `image_urls` | `array` | Tidak | Tatasusunan URL imej rujukan untuk imej ke imej. Digunakan apabila menentukan berbilang imej rujukan; mestilah dalam format tatasusunan |

> Untuk Imej Alibaba Qwen (`qwen-image-3.0-pro`), lihat **[Penjanaan Imej Qwen]({{doc:wan-image}})**.

#### Contoh Panggilan Curl Penjanaan Imej (Teks ke Imej)
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Seekor kucing angkasawan terapung di angkasa lepas, gaya siberpunk realistik",
    "size": "1024x1024",
    "n": 1
  }'
```

#### Contoh Respons (Mengembalikan URL Imej Secara Langsung)
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_abc123.png"
    }
  ]
}
```

### 2. Suntingan Imej & Lukisan Semula Separa (Image Edits)
* **Laluan**: `/v1/images/edits`
* **Kaedah Permintaan**: `POST`

Menyokong penghantaran imej asas (Image) dan topeng (Mask) bersama gesaan untuk pemadaman dan lukisan semula separa. Serasi dengan dua kaedah penghantaran parameter berikut:

#### A. Format Parameter JSON Ringkas (Hantar Terus URL Imej Web)
Ini ialah ciri sambungan tambahan gerbang untuk memudahkan pembangunan. Anda tidak perlu mengurus muat naik strim fail multipart yang rumit dan boleh menghantar terus URL web imej dalam muatan JSON.
*Contoh Panggilan:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/base_image.png",
    "mask": "https://example.com/assets/mask_image.png",
    "prompt": "Tambahkan topi kait merah pada kawasan yang disapu topeng dan kekalkan pencahayaan serta bayang yang konsisten dengan latar belakang",
    "size": "1024x1024",
    "n": 1
  }'
```

#### B. Format Form-Data Piawai OpenAI (Muat Naik Fail Perduaan Setempat)
Serasi 100% dengan spesifikasi asal rasmi OpenAI, sesuai untuk senario di mana klien memuat naik imej setempat secara langsung.
*Contoh Panggilan:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/base_image.png" \
  -F "mask=@/path/to/mask_image.png" \
  -F "prompt=Tambahkan topi kait merah pada kawasan yang disapu topeng dan kekalkan pencahayaan serta bayang yang konsisten dengan latar belakang" \
  -F "size=1024x1024" \
  -F "n=1"
```

### 3. Imej ke Imej (Image-to-Image) & Penjanaan Rujukan Berbilang Imej
Anda boleh menghantar imej rujukan melalui `image` atau `image_urls` untuk imej ke imej / rujukan berbilang imej (`role` dan `type` adalah setara):

* **Imej ke Imej Tunggal** (hanya 1 imej dihantar):
  Digunakan sebagai rujukan imej tunggal untuk penjanaan imej ke imej.
  *Contoh Panggilan:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Tukarkan warna bulu kucing ini kepada kuning keemasan, gaya realistik",
    "image": "https://example.com/assets/cat.png"
  }
  ```

* **Penjanaan Rujukan Berbilang Imej / Subjek** (berbilang imej dihantar):
  Digunakan sebagai rujukan berbilang imej / rujukan subjek.
  *Contoh Panggilan:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Lukis semula reka bentuk watak kartun daripada imej pertama dan gabungkannya ke dalam latar belakang dengan aksi yang konsisten",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/background.png"
    ]
  }
  ```

* **Pengisytiharan Peranan Imej Eksplisit (Pilihan)**:
  Jika anda ingin menentukan tujuan setiap imej dengan tepat, hantar elemen sebagai objek dengan medan `role` atau medan `type` yang setara:
  *Contoh Panggilan:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Lukis semula pemandangan dengan merujuk watak dalam imej pertama",
    "image_urls": [
      {
        "url": "https://example.com/character.png",
        "type": "reference_image"
      }
    ]
  }
  ```
