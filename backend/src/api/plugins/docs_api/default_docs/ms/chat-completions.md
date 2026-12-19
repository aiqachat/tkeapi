# Titik Akhir Sembang & Respons

Antara muka sembang serasi OpenAI. Sambungkan mengikut contoh di bawah dengan kunci API platform anda.

### 1. Antara Muka Sembang (Chat Completions)
* **Laluan**: `/v1/chat/completions`
* **Kaedah Permintaan**: `POST`

#### Penerangan Parameter Permintaan Teras
| Nama Parameter | Jenis | Wajib | Penerangan |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Ya | Nama model sasaran, contohnya `gpt-4o`, `claude-3-5-sonnet-20241022`, `gemini-1.5-pro` |
| `messages` | `array` | Ya | Tatasusunan mesej sejarah perbualan, cth. `[{"role": "user", "content": "Helo"}]` |
| `stream` | `boolean` | Tidak | `true` strim aksara demi aksara (SSE) / `false` lengkap sekali gus (lalai `false`) |
| `temperature` | `number` | Tidak | Suhu pensampelan (0~2); nilai lebih tinggi meningkatkan kerawakan, disyorkan `0.7` hingga `1.0` |
| `max_tokens` | `integer` | Tidak | Had bilangan maksimum Token yang dijana oleh model |
| `tools` | `array` | Tidak | Senarai alat (Function Calling) yang boleh dipanggil oleh model |

#### Contoh Panggilan Baris Perintah (Curl)
```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "system", "content": "You are a helpful assistant."},
      {"role": "user", "content": "Sila terangkan apakah itu belitan kuantum."}
    ],
    "stream": false
  }'
```

### 2. Antara Muka Responses
* **Laluan**: `/v1/responses`
* **Kaedah Permintaan**: `POST`

> [!NOTE]
> Jika klien sudah menggunakan format badan permintaan Responses, anda boleh memanggil `/v1/responses`. Pengebilan, kuota dan log penggunaan masih terpakai.

#### Contoh Permintaan
```json
{
  "model": "gpt-4o",
  "input": [
    {"role": "user", "content": "Kandungan permintaan terus"}
  ],
  "stream": false
} 
```