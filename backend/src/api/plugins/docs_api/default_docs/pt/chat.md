# Chat Completions (Chat)

Compatível com OpenAI: `POST /v1/chat/completions`. Acesso unificado aos principais grandes modelos de linguagem.

* **Caminho**: `https://{{domain}}/v1/chat/completions`
* **Autenticação**: `Authorization: Bearer sk-your_token_here`

Para entrada multimodal, altere `content` de string para array; veja os exemplos abaixo para o `type` de cada part. O suporte a imagem/áudio/vídeo depende do modelo escolhido.

---

## 1. Apenas Texto

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "user", "content": "Olá, apresente-se em uma frase."}
    ],
    "stream": false
  }'
```

---

## 2. Multimodal: Imagem + Texto

`type: image_url`, onde `url` suporta HTTP(S) ou `data:image/...;base64,...`.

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
          { "type": "text", "text": "O que há nesta imagem? Explique brevemente." },
          {
            "type": "image_url",
            "image_url": { "url": "https://example.com/cat.jpg" }
          }
        ]
      }
    ]
  }'
```

Para múltiplas imagens, adicione mais parts `image_url`.

---

## 3. Multimodal: Áudio + Texto

Dois formatos comuns (escolha conforme a capacidade do modelo):

**A. Estilo OpenAI `input_audio` (base64)**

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
          { "type": "text", "text": "O que este áudio está dizendo? Resuma em português." },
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

**B. Estilo URL `audio_url` (suportado por alguns canais)**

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
          { "type": "text", "text": "Por favor, transcreva e resuma este áudio." },
          {
            "type": "audio_url",
            "audio_url": { "url": "https://example.com/sample.wav" }
          }
        ]
      }
    ]
  }'
```

> Para conversão de texto em fala (TTS), utilize o endpoint dedicado `POST /v1/audio/speech`; ele não faz parte da multimodalidade de `messages` do chat.

---

## 4. Multimodal: Vídeo + Texto (Alguns Modelos)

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
          { "type": "text", "text": "Resuma o conteúdo principal deste vídeo." },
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

## 5. Parâmetros Comuns

| Parâmetro | Tipo | Obrigatório | Descrição |
| :--- | :--- | :--- | :--- |
| `model` | string | Sim | ID do modelo |
| `messages` | array | Sim | `content`: string ou `[text / image_url / input_audio / audio_url / video_url]` |
| `stream` | boolean | Não | `true` retorno em streaming (SSE) / `false` resposta única (padrão `false`) |
| `temperature` | number | Não | 0~2 |
| `max_tokens` | integer | Não | Comprimento máximo de geração |

SDK: `openai` oficial, `base_url="https://{{domain}}/v1"`, preenchendo `api_key` com o Token desta plataforma.
