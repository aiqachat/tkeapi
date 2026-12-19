# Geração de Imagens Qwen

Compatível com OpenAI: `POST /v1/images/generations`. Caminho nativo: `/api/v1/services/aigc/multimodal-generation/generation`. [API de Geração de Imagens](https://help.aliyun.com/zh/model-studio/qwen-image-generation-and-editing-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_2_0_0.4ef45598uDMl78)

> Consulte a "Lista de Modelos Abertos" da plataforma para os IDs exatos dos modelos. Na rota compatível com OpenAI, utilize **`prompt` + `image` / `image_urls`**; `messages`, `style` e `quality` não são suportados.

---

## 1. Integração Compatível com OpenAI (POST)

* **Caminho**: `https://{{domain}}/v1/images/generations`
* **Autenticação**: `Authorization: Bearer sk-your_token`

### A. Texto para Imagem

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Paisagem noturna urbana cyberpunk, reflexos de neon, fotorrealismo ultranítido, composição cinematográfica",
    "size": "1024*1024",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Referência de Imagem Única / Imagem para Imagem

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "O personagem da imagem de referência parado junto à janela de uma biblioteca olhando para o horizonte, iluminação natural cinematográfica",
    "image": "https://example.com/assets/character_face.jpg",
    "size": "1024*1024",
    "n": 1
  }'
```

### C. Geração por Referência Multi-Imagem

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Use a aparência do personagem da imagem 1 e a atmosfera do cenário da imagem 2, estilo de ilustração unificado, luz natural quente",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/scene.png"
    ],
    "size": "1280*720",
    "n": 2
  }'
```

### D. Prompt Negativo

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Paisagem noturna urbana cyberpunk, reflexos de neon, fotorrealismo ultranítido",
    "negative_prompt": "borrado, baixa qualidade, deformado, marca d’água",
    "size": "1024*1024",
    "n": 1
  }'
```

---

## 2. Dicionário de Parâmetros Compatíveis com OpenAI

| Parâmetro | Tipo | Obrigatório | Descrição |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Sim | Ex.: `qwen-image-3.0-pro` |
| `prompt` | `string` | Sim | Descrição visual |
| `negative_prompt` | `string` | Não | Prompt negativo |
| `image` | `string / array` | Não | URL da imagem de referência; string única ou array de URLs |
| `image_urls` | `array` | Não | Array de URLs de referência multi-imagem (equivalente ao array `image`; use qualquer um) |
| `size` | `string` | Não | Ex.: `1024*1024`, `1280*720`; `1024x1024` é convertido automaticamente para `*` |
| `n` | `integer` | Não | Quantidade de imagens a gerar, padrão `1` |
| `response_format` | `string` | Não | `url` (padrão, link da imagem) ou `b64_json` (codificação Base64) |

---

## 3. Rotas Nativas Alibaba Bailian (Resumo)

| Capacidade | Caminho |
| :--- | :--- |
| Envio de imagem | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Consulta assíncrona | `GET /api/v1/tasks/{task_id}` |

Payloads que já contenham a estrutura oficial `input` / `parameters` são repassados integralmente sem alterações; tarefas assíncronas exigem o cabeçalho `X-DashScope-Async: enable`.

---

## 4. Exemplo de Resposta (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/qwen_img_1.png" },
    { "url": "https://example.com/output/qwen_img_2.png" }
  ]
}
```
