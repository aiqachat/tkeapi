# Panduan API Asal Google Gemini

Jika anda menggunakan Google SDK atau format permintaan Gemini, panggil laluan di bawah menggunakan kunci API platform ini. [Dokumentasi Rasmi Gemini API](https://ai.google.dev/gemini-api/docs/generate-content/image-generation?hl=zh-cn)

### 1. Penjanaan Teks (Non-stream)
* **Laluan Asal Rasmi**: `/v1/models/{model}:generateContent` (serasi dengan `/v1beta/models/{model}:generateContent`)
* **Kaedah Permintaan**: `POST`

### 2. Penjanaan Penstriman (Streaming)
* **Laluan Asal Rasmi**: `/v1/models/{model}:streamGenerateContent` (serasi dengan `/v1beta/models/{model}:streamGenerateContent`)
* **Kaedah Permintaan**: `POST`

#### Contoh Muatan Permintaan Teras
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [
        {
          "text": "Sila berlakon sebagai pembantu perjalanan peribadi saya dan rancang jadual perjalanan 3 hari melihat bunga sakura di Kyoto."
        }
      ]
    }
  ],
  "systemInstruction": {
    "parts": [
      {
        "text": "Anda ialah perancang perjalanan profesional dengan nada yang mesra dan melucukan."
      }
    ]
  },
  "generationConfig": {
    "temperature": 0.4,
    "maxOutputTokens": 2000,
    "responseMimeType": "text/plain"
  }
}
```

### 3. Antara Muka Interaksi Bersepadu Interactions (v1 / v1beta)
* **Laluan Asal Rasmi**: `/v1/interactions` (Serasi dengan `/v1beta/interactions`)
* **Kaedah Permintaan**: `POST`

Antara muka interaksi bersepadu Google Gemini yang menyokong penetapan terus `model` (atau `agent`) dan `input` (teks, multimodal atau berbilang pusingan), serta menyokong parameter asal seperti `system_instruction`, `tools`, `response_format`, dan sebagainya.

#### Contoh Muatan Permintaan Teras
```json
{
  "model": "gemini-2.5-flash",
  "input": "Sila bantu saya merancang jadual perjalanan 3 hari melihat bunga sakura di Kyoto.",
  "system_instruction": "Anda ialah perancang perjalanan profesional dengan nada yang mesra dan melucukan.",
  "stream": false
}
```

#### Kaedah Pengesahan (Pilih Satu daripada Tiga)
* Pengepala Piawai: `Authorization: Bearer sk-your_token`
* Pengepala Google: `X-Goog-Api-Key: sk-your_token`
* Parameter Pertanyaan URL: `?key=sk-your_token`