# Mensagens de Chat (Anthropic)

Caminho compatível com Anthropic: `POST /v1/messages`, ideal para integrações com o SDK da Anthropic ou protocolo nativo. [Messages API](https://docs.anthropic.com/en/api/messages)

* **Caminho**: `https://{{domain}}/v1/messages`
* **Autenticação**: `x-api-key: sk-your_token_here`
* **Header Obrigatório**: `anthropic-version: 2023-06-01`
* **`max_tokens`**: Obrigatório

Para entrada multimodal, `content` é um array; imagens usam `type: image`, **suportando apenas base64** (`source.type = base64`), sem suporte a URL.

---

## 1. Apenas Texto

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Olá, apresente-se em uma frase."}
    ]
  }'
```

---

## 2. Multimodal: Imagem + Texto (Base64)

`data` deve ser **base64 puro** (sem o prefixo `data:image/...;base64,`).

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
          { "type": "text", "text": "O que há nesta imagem? Explique brevemente." }
        ]
      }
    ]
  }'
```

`media_type`: `image/jpeg`, `image/png`, `image/gif`, `image/webp`.

---

## 3. Multimodal: Comparar Múltiplas Imagens

Continue adicionando várias partes `image` em base64 e finalize com uma parte `text`:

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
          { "type": "text", "text": "Compare as diferenças entre estas duas imagens." }
        ]
      }
    ]
  }'
```

---

## 4. Parâmetros Comuns

| Parâmetro | Tipo | Obrigatório | Descrição |
| :--- | :--- | :--- | :--- |
| `model` | string | Sim | ID do modelo Claude |
| `messages` | array | Sim | `content`: string, ou `[text / image(base64)]` |
| `max_tokens` | integer | Sim | Comprimento máximo de geração |
| `stream` | boolean | Não | `true` retorno em streaming (SSE) / `false` resposta única (padrão `false`) |
| `temperature` | number | Não | 0~1 |
| `system` | string | Não | Prompt de sistema (campo de nível superior, fora de messages) |

SDK: `anthropic` oficial, `base_url="https://{{domain}}"` (adiciona `/v1` automaticamente) e o Token desta plataforma em `api_key`.

> Para chat compatível com OpenAI (`/v1/chat/completions`), consulte o menu **Chat**.
