# Geração de Imagem Gemini

Compatível com OpenAI: `POST /v1/images/generations`. Caminho nativo oficial: `POST /v1/models/{model}:generateContent` (compatível com `/v1beta/models/{model}:generateContent`). [API de Geração de Imagens](https://ai.google.dev/gemini-api/docs/image-generation?hl=zh-cn)

---

## 1. Exemplos de Código para Envio de Tarefa de Imagem (POST)

* **HTTP Method**: `POST`
* **Caminho da Solicitação**: `https://{{domain}}/v1/images/generations`
* **Cabeçalho de Autenticação**: `Authorization: Bearer sk-your_token`

### A. Texto para Imagem Clássico (com Controle de Proporção e Resolução)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Jardim japonês banhado pelo sol com pétalas de cerejeira caindo, lago cristalino, iluminação e sombras ultradetalhadas, estilo de anime de Makoto Shinkai",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Imagem para Imagem (Image-to-Image) / Geração por Imagem de Referência

O motor de imagens do Gemini suporta o envio direto de URL de imagem da web ou dados `data:image/png;base64,...` para geração imagem-para-imagem ou referência multi-imagem.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Deixe este gato com aparência mais sci-fi na cena, adicione olhos mecânicos brilhantes, estilo cyberpunk realista",
    "image": "https://example.com/assets/my_cat.png",
    "ratio": "1:1",
    "resolution": "1k",
    "response_format": "url"
  }'
```

### C. Geração por Referência Multi-Imagem

Ao enviar múltiplas imagens de referência, utilize o array `image_urls` (ou o array `image`). Ideal para composições combinando personagem + cenário, estilo + sujeito e outros múltiplos recursos.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Use a aparência do personagem da imagem 1 e o cenário do café da imagem 2, estilo de ilustração unificado, iluminação natural quente",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/cafe_scene.png"
    ],
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

Também suporta entradas mistas em Base64 (combináveis com URLs em um array):

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Coloque a pessoa da imagem 1 no fundo da imagem 2, mantendo a iluminação e as sombras consistentes",
    "image": [
      "https://example.com/person.png",
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg..."
    ],
    "ratio": "1:1",
    "resolution": "1k"
  }'
```

### D. Geração de Imagem Embasada em Pesquisa (Search Grounding)

Permite ativar a pesquisa na web para auxiliar a geração de imagens com informações visuais atualizadas.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Crie uma imagem de design conceitual de um smartphone topo de linha de 2026 apresentando uma tela transparente",
    "google_search": true,
    "google_image_search": true,
    "ratio": "16:9",
    "resolution": "1k"
  }'
```

### E. Chamada de Geração de Imagem no Formato Nativo Oficial do Gemini (POST /v1/models/{model}:generateContent)

Se o seu cliente (como Google GenAI SDK, ComfyUI, plugins de fluxo de trabalho, etc.) usar a estrutura de solicitação nativa oficial do Google, basta chamar o endpoint oficial com a sua chave de API desta plataforma:

```bash
curl -X POST https://{{domain}}/v1/models/gemini-3-pro-image:generateContent \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [
          { "text": "Jardim japonês banhado pelo sol com pétalas de cerejeira caindo, iluminação e sombras ultradetalhadas, estilo de anime de Makoto Shinkai" }
        ]
      }
    ],
    "generationConfig": {
      "imageConfig": {
        "aspectRatio": "16:9",
        "imageSize": "1K"
      },
      "responseModalities": [
        "IMAGE"
      ]
    }
  }'
```

---

## 2. Dicionário Completo de Parâmetros

| Parâmetro | Tipo | Obrigatório | Padrão | Descrição e Restrições |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Sim** | - | Ex.: `gemini-3.1-flash-image-preview`. |
| `prompt` | `string` | **Sim** | - | Descrição da imagem (prompt). |
| `image` | `string / array` | Não | - | URL da imagem de referência ou Base64 (única ou array). |
| `image_urls` | `array` | Não | - | Array de URLs de imagens de referência; alternativa a `image`, recomendado para múltiplas imagens. |
| `ratio` | `string` | Não | `"1:1"` | Proporção: `"1:1"` / `"3:4"` / `"4:3"` / `"9:16"` / `"16:9"`. Tem precedência sobre `size`. |
| `resolution` | `string` | Não | `"1k"` | Nível de resolução: `"1k"` / `"2k"` / `"4k"`. Tem precedência sobre `size`. |
| `size` | `string` | Não | - | Parâmetro de compatibilidade: com dois pontos (ex.: `"16:9"`) indica proporção; sem dois pontos (ex.: `"1k"`) indica resolução. **Não passe valores em pixels como `"1024x1024"`**. |
| `response_format` | `string` | Não | `"url"` | `"url"` ou `"b64_json"`. |
| `n` | `integer` | Não | `1` | Número de imagens a gerar. |
| `google_search` | `boolean` | Não | `false` | `true` ativar / `false` desativar busca Google na web. |
| `google_image_search` | `boolean` | Não | `false` | `true` ativar / `false` desativar busca de imagens auxiliar. |

---

## 3. Exemplo de Resposta (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_gemini_garden.png"
    }
  ]
}
```
