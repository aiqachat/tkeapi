# Penjanaan Imej GPT

Contoh panggilan dalam panduan ini mematuhi **spesifikasi rasmi OpenAI Images**. Titik akhir dan parameter adalah **100% serasi sepenuhnya** dengan spesifikasi rasmi OpenAI; anda boleh memanggil terus menggunakan SDK rasmi OpenAI (seperti pustaka `openai` Python / Node.js) atau parameter asal, atau memanfaatkan sambungan tambahan platform (seperti menghantar URL imej web secara langsung atau tatasusunan rujukan berbilang imej) untuk penyepaduan pantas tanpa mengubah logik perniagaan sedia ada.

Rujukan dokumentasi rasmi: [API Penjanaan Imej (Generate)](https://developers.openai.com/api/reference/resources/images/methods/generate?site_locale=en), [API Suntingan Imej (Edit)](https://developers.openai.com/api/reference/resources/images/methods/edit?site_locale=en).

---

## 1. Alamat Panggilan Asas (Endpoint)

* **Teks ke Imej (Generations)**: `POST https://{{domain}}/v1/images/generations`
* **Suntingan & Lukis Semula Imej (Edits)**: `POST https://{{domain}}/v1/images/edits`
* **Kaedah Pengesahan**: `Authorization: Bearer sk-your_token`
* **Format Permintaan**: `application/json` (disyorkan, menyokong hantaran terus URL imej web) atau `multipart/form-data` (muat naik fail perduaan rasmi)

---

## 2. Model Disyorkan (Models)

| ID Model | Ciri & Kedudukan | Senario Penggunaan Disyorkan |
| :--- | :--- | :--- |
| `gpt-image-2.5-flare` | **Model Utama Disyorkan**. Kelajuan terpantas, kos paling optimum, perincian halus dan pematuhan arahan yang amat baik | Pilihan lalai untuk persekitaran pengeluaran, penjanaan keserentakan tinggi, ilustrasi harian dan aplikasi interaktif |
| `gpt-image-2.5-sunburst` | **Model Kejituan Tinggi Unggulan**. Kapasiti pengkomputeran sangat besar, perincian terunggul serta keupayaan gubahan pemandangan kompleks pada tahap puncak | Reka bentuk visual komersial, cetakan poster, pemandangan kompleks dan senario dengan keperluan tekstur mikro yang ketat |
| `gpt-image-2` | Model asas klasik generasi terdahulu dengan keserasian ke belakang yang baik | Sesuai untuk aliran kerja lama dan sistem perniagaan legasi |

---

## 3. Jadual Rujukan Piawai Resolusi (Size & Aspect Ratio)

Titik akhir ini menyokong nisbah piawai rasmi dan saiz tersuai; pembangun boleh terus menggunakan resolusi piawai di bawah (tidak perlu mengira gandaan secara manual):

| Jenis Nisbah | Nisbah Aspek | 1K Piawai (Lalai Disyorkan) | 2K HD | 4K Ultra-HD (Kualiti Tertinggi) | Senario Penggunaan Lazim |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Segi Empat Sama** | `1:1` | `1024x1024` | `2048x2048` | `2880x2880` | Avatar, gambar utama produk, rekaan segi empat |
| **Lanskap Lebar / Video** | `16:9` | `1280x720` | `2048x1152` | `3840x2160` | Kertas dinding komputer, lakaran kecil video melintang, pembentangan |
| **Potret Telefon / Poster** | `9:16` | `720x1280` | `1152x2048` | `2160x3840` | Kertas dinding telefon, kulit video pendek, poster menegak |
| **Lanskap Tradisional** | `4:3` | `1024x768` | `2048x1536` | `3264x2448` | Paparan tablet, terminal paparan tradisional |
| **Potret Tradisional** | `3:4` | `768x1024` | `1536x2048` | `2448x3264` | Halaman butiran e-dagang, kad media sosial, ilustrasi bergambar |
| **Lanskap Fotografi DSLR** | `3:2` | `1536x1024` | `2048x1360` | `3504x2336` | Fotografi profesional, reka letak majalah |
| **Potret Fotografi DSLR** | `2:3` | `1024x1536` | `1360x2048` | `2336x3504` | Fotografi potret, kulit buku |
| **Ultralebar Sinematik** | `21:9` | `1344x576` | `2016x864` | `3840x1648` | Sepanduk skrin lebar sinematik, kertas dinding monitor ultralebar |
| **Gubahan Adaptif** | `auto` | Ditentukan secara pintar oleh model berdasarkan semantik prompt | - | Penciptaan bebas umum |

> [!TIP]
> **Peraturan Resolusi Tersuai**: Menyokong hantaran sebarang `WIDTHxHEIGHT` (cth., `1536x864`), selagi memenuhi syarat:
> 1. **Gandaan 16**: Kedua-dua lebar dan tinggi mestilah boleh dibahagi tepat dengan 16;
> 2. **Had Nisbah Aspek**: Nisbah sisi panjang ke pendek mestilah antara `1:3` hingga `3:1` (iaitu `0.33 <= W/H <= 3.0`);
> 3. **Julat Jumlah Piksel**: Jumlah piksel mestilah dalam julat `[655,360, 8,294,400]`, dengan panjang maksimum satu sisi `3840` (dimensi tahap 4K melebihi `2560x1440` memerlukan masa pengkomputeran lebih lama).

---

## 4. Penerangan Parameter Permintaan Teras

| Nama Parameter | Jenis | Wajib | Lalai | Penerangan Fungsi Terperinci & Panduan Nilai |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Ya** | - | Nama model; disyorkan `gpt-image-2.5-flare`, `gpt-image-2.5-sunburst` (versi lama ialah `gpt-image-2`) |
| `prompt` | `string` | **Ya** | - | Penerangan kandungan imej, gaya seni visual, gubahan dan perincian persekitaran (maksimum ~32,000 aksara) |
| `size` | `string` | Tidak | `auto` | Resolusi output; boleh menghantar saiz pratetap daripada jadual di atas (cth., `1024x1024`, `3840x2160`) atau dimensi tersuai yang mematuhi syarat |
| `quality` | `string` | Tidak | `auto` | **Peringkat Kualiti**:<br>• `auto`: Adaptif pintar (lalai);<br>• `low`: Ringan dan pantas, sesuai untuk lakaran konsep dan pengesahan pantas;<br>• `medium`: Seimbang untuk interaksi harian;<br>• `high`: Peringkat pengeluaran disyorkan, tekstur kaya dan semula jadi;<br>• `xhigh` / `max`: **Kualiti tertinggi eksklusif GPT-Image-2.5**, pencahayaan makro, helaian halus dan bahan kompleks sangat realistik, sesuai untuk cetakan komersial. |
| `background` | `string` | Tidak | `auto` | **Kawalan Ketelusan Latar Belakang**:<br>• `auto`: Pengesanan automatik (lalai);<br>• `transparent`: **Menjana imej latar belakang lutsinar** (subjek terasing tanpa perlu memotong latar), **mesti digandingkan dengan `output_format="png"` atau `"webp"`**;<br>• `opaque`: Memaksa latar belakang pemandangan legap. |
| `output_format` | `string` | Tidak | `png` | **Format Pengekodan Imej**: `png` (tanpa hilang/menyokong lutsinar), `webp` (pemampatan tinggi moden/menyokong lutsinar), `jpeg` (berkehilangan piawai/tidak menyokong lutsinar) |
| `output_compression` | `integer` | Tidak | `100` | **Kadar Pemampatan Imej**: `0` ~ `100`, hanya berkesan untuk `webp` atau `jpeg`; nilai lebih kecil menghasilkan saiz fail yang lebih ringan |
| `moderation` | `string` | Tidak | `auto` | **Dasar Keselamatan Moderasi Kandungan**: `auto` (penapisan keselamatan rasmi piawai) atau `low` (melonggarkan penapisan untuk mengurangkan sekatan palsu bagi karya seni atau struktur anatomi perubatan tertentu) |
| `n` | `integer` | Tidak | `1` | Bilangan imej yang dijana dalam satu panggilan (`1` ~ `10`) |
| `response_format` | `string` | Tidak | `url` | **Format Pulangan**: `url` (pautan imej dihoskan gerbang) atau `b64_json` (data dikodkan Base64). Gerbang menyesuaikan diri dengan huluan secara automatik dan memulangkan URL imej atau Base64 mengikut parameter ini |
| `image` | `file / string / array` | Tidak | - | **Hanya untuk `/v1/images/edits`**: Imej asas dan imej rujukan suntingan. **Menyokong imej tunggal atau berbilang imej** (hingga 16 imej):<br>• **Imej tunggal**: Hantar satu rentetan URL imej atau satu fail Form-Data;<br>• **Berbilang imej**: Hantar tatasusunan URL imej (cth., `["https://...", "https://..."]`) atau nyatakan beberapa kali `-F "image=@file1" -F "image=@file2"`;<br>• Alias keserasian: Turut menerima tatasusunan `images` atau `image_urls`. |
| `mask` | `file / string` | Tidak | - | **Hanya untuk `/v1/images/edits`**: Topeng suntingan. Mestilah imej PNG dengan saluran lutsinar Alpha; kawasan lutsinar (Alpha=0) ialah kawasan sasaran untuk lukisan semula separa |

---

## 5. Senario Praktikal Teks ke Imej (Text-to-Image)

### A. Integrasi Pantas Biasa (Panggilan Ringkas)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Seorang angkasawan bergaya minimalis berdiri di permukaan merah Marikh dengan latar belakang langit berbintang dan galaksi Bima Sakti yang menakjubkan",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. Penjanaan Kertas Dinding Ultra-HD 4K (16:9 + Kualiti Tertinggi max)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-sunburst",
    "prompt": "Metropolis siberpunk futuristik pada malam hujan, jalanan basah memantulkan cahaya neon, kapal udara meluncur di antara pencakar langit, resolusi ultra tinggi dengan perincian maksimum",
    "size": "3840x2160",
    "quality": "max",
    "output_format": "png",
    "n": 1
  }'
```

### C. Imej Latar Belakang Lutsinar Tulen (Transparent Background)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Ikon folder kaca berkabus berdimensi tiga, reka bentuk moden minimalis, tepi bersih, latar belakang lutsinar sepenuhnya, tiada bayang dan tiada bendasing",
    "size": "1024x1024",
    "background": "transparent",
    "output_format": "png"
  }'
```

---

## 6. Ciri Penuh Suntingan Imej & Lukisan Semula Separa (Image Edits)

Menyokong penghantaran terus imej web melalui JSON (tanpa memuat turun fail) serta muat naik fail Form-Data rasmi.

### A. Suntingan JSON Imej Tunggal / Berbilang Imej (Hantar Terus URL Imej, Hingga 16 Imej)

Untuk satu imej, hantar satu rentetan URL; untuk berbilang imej, hantar tatasusunan URL bagi gabungan berbilang imej dan pemindahan gaya:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": [
      "https://example.com/assets/character.png",
      "https://example.com/assets/cyberpunk_style.png"
    ],
    "prompt": "Kekalkan ciri utama dan wajah watak tanpa berubah, gabungkan watak ke dalam gaya siberpunk futuristik dan pakaian daripada imej kedua",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. Lukisan Semula Separa dengan Topeng (Mask Inpainting)

Tentukan imej topeng lutsinar melalui `mask`; bahagian saluran lutsinar (Alpha=0) akan menjadi kawasan penggantian lukisan semula:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/my_avatar.png",
    "mask": "https://example.com/assets/mask_face.png",
    "prompt": "Pakaikan cermin mata hitam juruterbang bercermin yang bergaya pada kawasan muka yang bertopeng, kekalkan cahaya dan bayang yang realistik",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### C. Form-Data Rasmi (Muat Naik Terus Fail Perduaan Setempat)

Menyokong penghantaran terus satu fail `-F "image=@file.png"` atau beberapa fail `-F "image=@file1.png" -F "image=@file2.png"`:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/my_avatar.png" \
  -F "mask=@/path/to/mask_face.png" \
  -F "prompt=Tambahkan cermin mata hitam yang bergaya pada kawasan bertopeng sambil mengekalkan pencahayaan realistik" \
  -F "size=1024x1024" \
  -F "quality=high" \
  -F "n=1"
```

---

## 7. Contoh Respons (200 OK)

### Format Pulangan URL Lalai:
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_astronaut_gptimage25.png"
    }
  ]
}
```

### Format Pulangan Base64 (Apabila `"response_format": "b64_json"` Dihantar dalam Permintaan):
```json
{
  "created": 1719441600,
  "data": [
    {
      "b64_json": "iVBORw0KGgoAAAANSUhEUgAABAAAAAQACAIAAAD..."
    }
  ]
}
```
