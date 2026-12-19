# Pelengkapan Sembang (Chat)

Serasi OpenAI: `POST /v1/chat/completions`. Akses bersepadu kepada model bahasa besar arus perdana.

* **Laluan**: `https://{{domain}}/v1/chat/completions`
* **Pengesahan**: `Authorization: Bearer sk-your_token_here`

Untuk input multimodal, tukar `content` daripada rentetan kepada tatasusunan; lihat contoh di bawah bagi `type` setiap bahagian. Sokongan untuk imej/audio/video bergantung pada model yang dipilih.

---

## 1. Teks Sahaja

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "user", "content": "Helo, perkenalkan diri anda dalam satu ayat."}
    ],
    "stream": false
  }'
```

---

## 2. Multimodal: Imej + Teks

`type: image_url`, dengan `url` menyokong HTTP(S) atau `data:image/...;base64,...`.

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "Apakah yang terdapat dalam imej ini? Terangkan secara ringkas." },
          {
            "type": "image_url",
            "image_url": { "url": "https://example.com/cat.jpg" }
          }
        ]
      }
    ]
  }'
```

Untuk berbilang imej, teruskan menambah beberapa bahagian `image_url`.

---

## 3. Multimodal: Audio + Teks

Dua cara penulisan lazim (pilih mengikut keupayaan model):

**A. Gaya OpenAI `input_audio` (base64)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o-audio-preview",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "Apakah yang diperkatakan dalam audio ini? Ringkaskan dalam Bahasa Melayu." },
          {
            "type": "input_audio",
            "input_audio": {
              "data": "<base64-audio>",
              "format": "wav"
            }
          }
        ]
      }
    ]
  }'
```

**B. Gaya URL `audio_url` (sebahagian saluran)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-audio-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "Sila transkripsikan dan ringkaskan audio ini." },
          {
            "type": "audio_url",
            "audio_url": { "url": "https://example.com/sample.wav" }
          }
        ]
      }
    ]
  }'
```

> Teks ke Pertuturan (TTS) menggunakan titik akhir berasingan `POST /v1/audio/speech`, dan bukan sebahagian daripada multimodal `messages` sembang.

---

## 4. Multimodal: Video + Teks (Model Terpilih)

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-video-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "Ringkaskan kandungan utama video ini." },
          {
            "type": "video_url",
            "video_url": { "url": "https://example.com/demo.mp4" }
          }
        ]
      }
    ]
  }'
```

---

## 5. Parameter Biasa

| Parameter | Jenis | Wajib | Penerangan |
| :--- | :--- | :--- | :--- |
| `model` | string | Ya | ID Model |
| `messages` | array | Ya | `content`: rentetan atau `[text / image_url / input_audio / audio_url / video_url]` |
| `stream` | boolean | Tidak | `true` strim (SSE) / `false` sekaligus (lalai `false`) |
| `temperature` | number | Tidak | 0~2 |
| `max_tokens` | integer | Tidak | Panjang penjanaan maksimum |

SDK: `openai` rasmi, `base_url="https://{{domain}}/v1"`, isi `api_key` dengan Token platform ini.
