# Penjanaan Imej Midjourney

Serasi OpenAI: `POST /v1/images/generations`. [Parameter Rasmi Midjourney](https://docs.midjourney.com/hc/en-us/articles/32859204029709-Parameter-List)

> [!IMPORTANT]
> **Wajib Baca Sebelum Penyepaduan**:
> * **Penggantian Nama Model**: `MJ-v7`, `MJ-v8.1` dan `MJ-v8.2` dalam panduan ini **hanyalah nama contoh**—gantikannya dengan ID model sebenar daripada "Pasaran Model / Senarai Model Tersedia" platform semasa membuat panggilan.
> * **Penjanaan Tetap 4 Imej**: Setiap permintaan sentiasa menjana dan memulangkan **4** URL imej calon grid 2×2 (dalam tatasusunan `data`); bilangan imej tersuai bagi setiap permintaan tidak disokong.
> * **Parameter Ditentukan melalui Prompt**: Resolusi piksel sewenang-wenangnya tidak boleh ditetapkan secara langsung; nisbah aspek (`--ar`), kualiti (`--q`), rujukan gaya/subjek (`--sref` / `--oref`) dan lain-lain semuanya dikawal melalui arahan akhiran pada penghujung teks `prompt`.

---

## 1. Contoh Permintaan Penjanaan Imej (POST)

* **Laluan Permintaan**: `https://{{domain}}/v1/images/generations`
* **Pengepala**: `Authorization: Bearer sk-your_token`, `Content-Type: application/json`

### ① Teks-ke-Imej
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MJ-v7",
    "prompt": "Futuristic cyberpunk city at night, neon lights, flying drones, rainy street --ar 16:9 --q 2"
  }'
```

### ② Imej-ke-Imej (Rujukan Imej Tunggal)
Menyokong 1 imej rujukan asas bagi setiap permintaan (JPEG/PNG/WEBP, ≤10MB), dihantar melalui medan `image`, dengan `--iw 0-3` (lalai `1`) untuk melaras pemberat imej rujukan:
```json
{
  "model": "MJ-v7",
  "image": "https://example.com/reference.png",
  "prompt": "Contoh Prompt --ar 16:9 --iw 1.5"
}
```

### ③ Rujukan Berbilang Imej (Subjek / Komposisi / Warna)
Letakkan beberapa URL imej terus pada permulaan `prompt` (dipisahkan oleh ruang), digandingkan dengan `--iw` untuk mengawal sejauh mana imej rujukan mempengaruhi hasil:
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/1.png https://example.com/2.png Dua orang sedang menari --ar 16:9 --q 2 --iw 1.5"
}
```

### ④ Berbilang Imej Rujukan Gaya (`--sref`)
Digunakan untuk mewarisi gaya keseluruhan (palet warna, sapuan berus, rasa lensa, tekstur, dll.) daripada beberapa imej. Pisahkan beberapa URL dengan ruang, dan gunakan `--sw` (`0`–`1000`, lalai `100`) untuk mengawal kekuatan rujukan gaya:
```json
{
  "model": "MJ-v8.1",
  "prompt": "A luxury electric SUV driving through a futuristic smart city, cinematic advertising photography --ar 16:9 --q 2 --sref https://example.com/style_car_ad_01.jpg https://example.com/style_neon_city_02.jpg https://example.com/style_lighting_03.jpg --sw 300"
}
```

### ⑤ Rujukan Omni: Ketekalan Watak / Objek (`--oref`, `MJ-v7` Sahaja)
Digunakan untuk mengekalkan ketekalan watak, maskot IP, objek, kenderaan dan sebagainya. `--oref` hanya menyokong **satu** URL imej rujukan, dipadankan dengan `--ow` (`1`–`1000`, lalai `100`) untuk mengawal kekuatan padanan. Disokong dalam `MJ-v7` sahaja; `MJ-v8.1` dan `MJ-v8.2` tidak menyokong `--cref` atau `--oref` (dan `--oref` tidak serasi dengan `--q 4` dalam `MJ-v7`):
```json
{
  "model": "MJ-v7",
  "prompt": "A young female sci-fi explorer standing in a desert alien planet, wearing a white futuristic spacesuit, cinematic lighting, ultra detailed --ar 9:16 --q 2 --oref https://example.com/character_front.jpg --ow 100"
}
```

### ⑥ Gabungan Rujukan Kandungan + Rujukan Gaya
URL imej pada permulaan `prompt` bertindak sebagai **rujukan kandungan/subjek** (kekuatan dikawal oleh `--iw`), manakala URL imej selepas `--sref` bertindak sebagai **rujukan gaya** (kekuatan dikawal oleh `--sw`):
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/product_reference_01.jpg https://example.com/product_reference_02.jpg A premium wireless headphone floating above a reflective black surface, commercial product photography, dramatic studio lighting --ar 1:1 --q 2 --iw 1.3 --sref https://example.com/style_luxury_ad_01.jpg https://example.com/style_black_gold_02.jpg --sw 250"
}
```

### ⑦ Gabungan Rujukan Omni + Rujukan Gaya (`--oref` + `--sref`, `MJ-v7` Sahaja)
Sesuai untuk penjanaan tekal watak drama pendek, manusia maya, watak anime dan duta jenama; gabungkan `--oref` (satu imej rujukan subjek/watak + `--ow`) dengan `--sref` (berbilang imej rujukan gaya + `--sw`) (`MJ-v7` sahaja):
```json
{
  "model": "MJ-v7",
  "prompt": "A handsome young male fantasy warrior walking through a burning battlefield, heroic pose, detailed armor, cinematic composition --ar 16:9 --q 2 --oref https://example.com/hero_face_01.jpg --ow 100 --sref https://example.com/style_epic_fantasy_01.jpg https://example.com/style_movie_color_02.jpg --sw 200"
}
```

---

## 2. Penerangan Parameter & Keupayaan

### 2.1 Medan Badan Permintaan
| Parameter | Jenis | Wajib | Penerangan |
| :--- | :--- | :---: | :--- |
| `model` | `string` | **Ya** | ID model platform (cth., `MJ-v7`, `MJ-v8.1`, `MJ-v8.2`; semak senarai model sebenar platform) |
| `prompt` | `string` | **Ya** | Teks gesaan serta akhiran parameter rasmi (cth., `--ar 16:9 --q 2`) |
| `image` | `string / array` | Tidak | URL atau Base64 imej rujukan tunggal (untuk rujukan berbilang imej, `--sref`, dan `--oref` (`MJ-v7` sahaja), masukkan URL terus dalam `prompt`) |

### 2.2 Nisbah Aspek Standard (`--ar`) & Peraturan Resolusi
Kawal nisbah gambar melalui `--ar nisbah_integer` (nisbah perpuluhan bukan standard tidak disokong dan akan dianggarkan secara automatik; resolusi natif maksimum ~1.04 juta piksel):
* `1:1` (segi empat sama lalai, avatar/ikon): `1024×1024` (`2048×2048` selepas tingkat skala)
* `16:9` (kertas dinding/video melintang): `1456×816` / `1024×576` (`2048×1152` selepas tingkat skala)
* `9:16` (skrin menegak mudah alih/suapan menegak): `816×1456` / `576×1024` (`1152×2048` selepas tingkat skala)
* `3:2` (fotografi melintang): `1344×896` / `1024×682` (`2048×1364` selepas tingkat skala)
* `2:3` (poster menegak): `682×1024` (`1364×2048` selepas tingkat skala)
* `4:3`: `1232×928`; `4:5` (menegak standard): `819×1024` (`1638×2048` selepas tingkat skala); `21:9` (ultra lebar): `1024×432` (`2048×864` selepas tingkat skala)

### 2.3 Matriks Keserasian Versi Parameter Prompt
| Parameter | Penerangan | `MJ-v7` | `MJ-v8.1` | `MJ-v8.2` |
| :--- | :--- | :---: | :---: | :---: |
| `--ar` | Nisbah aspek (cth., `--ar 16:9`) | ✅ | ✅ | ✅ |
| `--q` / `--quality` | Peringkat kualiti pemaparan | ✅ (`1,2,4`) | ✅ (`1,4`) | ✅ (`1,2,3,4`) |
| `--raw` / `--style raw` | Mod mentah, mengurangkan pengindahan lalai MJ | ✅ | ✅ | ✅ |
| `--hd` | Pemaparan HD 2K natif | ❌ | ✅ | ✅ |
| `--chaos` / `--c` | Kerawakan & kepelbagaian hasil (`0`–`100`) | ✅ | ✅ | ✅ |
| `--seed` | Benih rawak untuk menghasilkan semula imej | ✅ | ✅ | ✅ |
| `--stylize` / `--s` | Kekuatan penggayaan (`0`–`1000`, lalai `250`) | ✅ | ✅ | ✅ |
| `--iw` | Pemberat imej rujukan (lalai `1`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) |
| `--no` | Kecualikan elemen | ✅ | ✅ | ✅ |
| `--sref` | Imej rujukan gaya (dengan `--sw 0-1000`, lalai `100`) | ✅ | ✅ | ✅ |
| `--oref` | Rujukan omni (ketekalan objek / watak; dengan `--ow 1-1000`, lalai `100`, satu imej, `MJ-v7` sahaja) | ✅ | ❌ | ❌ |
| `--cref` | Rujukan watak (ditamatkan, V6/Niji 6 lama sahaja; guna `--oref` dalam V7, diganti Edit Model dalam V8.1/V8.2) | ❌ | ❌ | ❌ |
| `--stop` | Hentikan pemaparan di pertengahan jalan | ✅ | ❌ | ❌ |
| `--tile` | Corak jubin lancar | ✅ | ✅ | ✅ |
| `--exp` | Peningkatan tona dinamik | ✅ | ✅ | ✅ |
| `--weird` | Keanehan surealis (`0`–`3000`) | ✅ | ✅ | ✅ |
| `--draft` | Mod draf | ✅ | ✅ (peraturan berbeza) | ✅ |
| `::` | Pemberatan segmen berbilang gesaan | ✅ | ❌ | ❌ |

---

## 3. Contoh Hasil Respons (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/mj_1.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_2.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_3.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_4.png", "size": "1456x816" }
  ]
}
```
