# Panduan API Asal Anthropic Claude

Laluan serasi Anthropic Messages. Anda boleh menghantar muatan permintaan Claude secara langsung (seperti `claude-3-5-sonnet-20241022`). [Dokumentasi Rasmi Messages API](https://docs.anthropic.com/en/api/messages)

### 1. Dialog Penjanaan Mesej (Messages API)
* **Laluan Permintaan**: `/v1/messages`
* **Kaedah Permintaan**: `POST`

#### Penerangan Parameter Permintaan Teras
* **model** (string, Wajib)
  Menentukan nama model Claude, seperti `claude-3-5-sonnet-20241022`.
* **messages** (array, Wajib)
  Tatasusunan data sejarah perbualan, berstruktur seperti `[{"role": "user", "content": "Helo"}]`.
* **max_tokens** (integer, Wajib)
  Had maksimum Token yang dijana. Nota: Protokol rasmi Anthropic mewajibkan parameter ini diisi.
* **system** (string, Pilihan)
  Gesaan sistem (System Prompt), digunakan untuk menetapkan peranan dan tingkah laku model.
* **stream** (boolean, Pilihan)
  `true` pulangan strim token demi token (SSE) / `false` pulangan lengkap sekali gus (lalai `false`).
* **temperature** (number, Pilihan)
  Suhu pensampelan, antara `0.0` hingga `1.0`.

#### Contoh Panggilan (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Helo, sila huraikan ciri teras diri anda dalam satu ayat."}
    ]
  }'
```

### 2. Kaedah Pengesahan API
Semasa memanggil API asal Claude, gerbang menyokong dua pengepala pengesahan berikut:
1. **Pengesahan Bearer Token Bersepadu (Disyorkan)**:
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **Kunci API Rasmi Anthropic**:
   ```http
   x-api-key: sk-your_token
   ```