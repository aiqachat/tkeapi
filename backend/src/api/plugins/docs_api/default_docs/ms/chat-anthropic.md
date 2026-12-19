# Mesej Sembang (Anthropic)

Laluan serasi Anthropic: `POST /v1/messages`, sesuai untuk perkhidmatan yang disepadukan dengan SDK Anthropic atau protokol asal. [Messages API](https://docs.anthropic.com/en/api/messages)

* **Laluan**: `https://{{domain}}/v1/messages`
* **Pengesahan**: `x-api-key: sk-your_token_here`
* **Pengepala Wajib**: `anthropic-version: 2023-06-01`
* **`max_tokens`**: wajib

Untuk input multimodal, `content` ialah tatasusunan; imej menggunakan `type: image` dan **hanya menyokong base64** (`source.type = base64`), sumber URL tidak disokong.

---

## 1. Teks Sahaja

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Helo, perkenalkan diri anda dalam satu ayat."}
    ]
  }'
```

---

## 2. Multimodal: Imej + Teks (Base64)

`data` mestilah **base64 tulen** (tanpa awalan `data:image/...;base64,`).

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/jpeg",
              "data": "<raw-base64>"
            }
          },
          { "type": "text", "text": "Apakah yang terdapat dalam imej ini? Terangkan secara ringkas." }
        ]
      }
    ]
  }'
```

`media_type`: `image/jpeg`, `image/png`, `image/gif`, `image/webp`.

---

## 3. Multimodal: Perbandingan Pelbagai Imej

Tambahkan beberapa bahagian `image` base64, diikuti dengan bahagian `text`:

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-a>"
            }
          },
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-b>"
            }
          },
          { "type": "text", "text": "Bandingkan perbezaan antara kedua-dua imej ini." }
        ]
      }
    ]
  }'
```

---

## 4. Parameter Biasa

| Parameter | Jenis | Wajib | Penerangan |
| :--- | :--- | :--- | :--- |
| `model` | string | Ya | ID Model Claude |
| `messages` | array | Ya | `content`: rentetan, atau `[text / image(base64)]` |
| `max_tokens` | integer | Ya | Had maksimum token output |
| `stream` | boolean | Tidak | `true` strim (SSE) / `false` sekaligus (lalai `false`) |
| `temperature` | number | Tidak | 0~1 |
| `system` | string | Tidak | Gesaan sistem (medan peringkat atas, bukan dalam messages) |

SDK: `anthropic` rasmi, `base_url="https://{{domain}}"` (akan menggabungkan `/v1` secara automatik), isi `api_key` dengan Token platform ini.

> Untuk sembang serasi OpenAI (`/v1/chat/completions`), lihat menu **Chat**.
