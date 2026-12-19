# Mensajes de chat (Anthropic)

Ruta compatible con Anthropic: `POST /v1/messages`, adecuada para integraciones con el SDK de Anthropic o protocolo nativo. [Messages API](https://docs.anthropic.com/en/api/messages)

* **Ruta**: `https://{{domain}}/v1/messages`
* **Autenticación**: `x-api-key: sk-your_token_here`
* **Header obligatorio**: `anthropic-version: 2023-06-01`
* **`max_tokens`**: obligatorio

Para entradas multimodales, `content` es un arreglo; las imágenes usan `type: image` y **solo se admite base64** (`source.type = base64`), sin soporte para URL.

---

## 1. Solo texto

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Hola, preséntate en una oración."}
    ]
  }'
```

---

## 2. Multimodal: imagen + texto (Base64)

`data` debe ser **base64 puro** (sin el prefijo `data:image/...;base64,`).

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
          { "type": "text", "text": "¿Qué hay en esta imagen? Descríbelo brevemente." }
        ]
      }
    ]
  }'
```

`media_type`: `image/jpeg`, `image/png`, `image/gif`, `image/webp`.

---

## 3. Multimodal: comparación de múltiples imágenes

Añade varios elementos `image` en base64 seguidos de un elemento `text`:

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
          { "type": "text", "text": "Compara las diferencias entre estas dos imágenes." }
        ]
      }
    ]
  }'
```

---

## 4. Parámetros comunes

| Parámetro | Tipo | Obligatorio | Descripción |
| :--- | :--- | :--- | :--- |
| `model` | string | Sí | ID del modelo Claude |
| `messages` | array | Sí | `content`: cadena, o `[text / image(base64)]` |
| `max_tokens` | integer | Sí | Longitud máxima de generación |
| `stream` | boolean | No | `true` streaming (SSE) / `false` de una vez (predeterminado `false`) |
| `temperature` | number | No | 0~1 |
| `system` | string | No | Prompt del sistema (campo de nivel superior, fuera de messages) |

SDK: oficial `anthropic`, `base_url="https://{{domain}}"` (añadirá `/v1` automáticamente) y el Token de esta plataforma como `api_key`.

> Para chat compatible con OpenAI (`/v1/chat/completions`), consulta el menú **Chat**.
