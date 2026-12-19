# API de Geração e Edição de Imagens

Interface de geração de imagens compatível com OpenAI. Chame seguindo os parâmetros e exemplos abaixo.

### 1. Geração de Imagens (Image Generations)
* **Caminho**: `/v1/images/generations`
* **Método da Solicitação**: `POST`

#### Principais Parâmetros da Solicitação
| Parâmetro | Tipo | Obrigatório | Descrição |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Sim | Nome do modelo de geração de imagem, ex.: `gpt-image-2.5-flare` (OpenAI), `doubao-seedream-5-0-flash-260915` (Volcengine), `qwen-image-3.0-pro` (Alibaba Qwen) |
| `prompt` | `string` | Sim | Prompt de texto que descreve a imagem desejada |
| `n` | `integer` | Não | Número de imagens a gerar (padrão `1`. Nota: Volcengine Seedream 5.0 Flash / Pro suportam apenas imagem única `n=1`; para conjuntos de imagens use `seedream-5.0-lite` ou 4.5) |
| `size` | `string` | Não | Dimensão em pixels (ex.: `1024x1024`, `1536x1024`, `1024x1536`, `auto`), alternativa a `resolution` |
| `resolution` | `string` | Não | Nível de resolução: `1k` / `2k` / `4k` (conforme modelo), alternativa a `size` |
| `response_format` | `string` | Não | `url` (padrão) ou `b64_json`. O gateway adapta automaticamente ao upstream e retorna URL ou dados Base64 conforme solicitado |
| `output_format` | `string` | Não | Formato da imagem: `png` / `jpeg` / `webp` |
| `watermark` | `boolean` | Não | `true` com marca d'água / `false` sem marca d'água (padrão do modelo se omitido) |
| `web_search` | `boolean` | Não | `true` ativar / `false` desativar busca na web (padrão `false`; efetivo em Volcengine/Gemini) |
| `ratio` | `string` | Não | Proporção: `1:1` / `16:9` / `9:16` / `4:3` / `3:4` / `3:2` / `2:3` / `21:9` (efetivo em Gemini/Kling etc.) |
| `image` | `string / array` | Não | URL ou array de URLs de imagem de referência para imagem-para-imagem (extensão do protocolo OpenAI que aceita links web diretos, únicos ou múltiplos) |
| `image_urls` | `array` | Não | Array de URLs de imagens de referência para imagem-para-imagem. Use ao especificar múltiplas referências; deve ser um array |

> Para Alibaba Qwen Image (`qwen-image-3.0-pro`), consulte **[Geração de Imagem Qwen]({{doc:wan-image}})**.

#### Exemplo de Chamada Curl (Texto para Imagem)
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Um gato astronauta flutuando no espaço, estilo cyberpunk realista",
    "size": "1024x1024",
    "n": 1
  }'
```

#### Exemplo de Resposta (URL Direta da Imagem)
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_abc123.png"
    }
  ]
}
```

### 2. Edição e Repintura de Imagem (Image Edits)
* **Caminho**: `/v1/images/edits`
* **Método da Solicitação**: `POST`

Suporta o envio de imagem base (`Image`) e máscara (`Mask`), junto com um prompt para apagamento e repintura local. Compatível com os dois formatos de parâmetros a seguir:

#### A. Formato JSON Mínimo (Envio Direto de URL de Imagem da Web)
Esta é uma extensão extra do gateway para simplificar o desenvolvimento. Em vez de lidar com uploads multipart de fluxo de arquivos, você pode passar diretamente URLs da web no payload JSON.
*Exemplo de chamada:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/base_image.png",
    "mask": "https://example.com/assets/mask_image.png",
    "prompt": "Adicione um gorro de tricô vermelho na área mascarada mantendo a iluminação e as sombras consistentes com o fundo",
    "size": "1024x1024",
    "n": 1
  }'
```

#### B. Formato Padrão Form-Data OpenAI (Upload de Arquivo Binário Local)
100% compatível com a especificação nativa oficial da OpenAI, ideal para clientes que enviam imagens locais diretamente.
*Exemplo de chamada:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/base_image.png" \
  -F "mask=@/path/to/mask_image.png" \
  -F "prompt=Adicione um gorro de tricô vermelho na área mascarada mantendo a iluminação e as sombras consistentes com o fundo" \
  -F "size=1024x1024" \
  -F "n=1"
```

### 3. Imagem para Imagem (Image-to-Image) e Geração por Referência Multi-Imagem
É possível passar imagens de referência via `image` ou `image_urls` para imagem-para-imagem / referência multi-imagem (`role` e `type` são equivalentes):

* **Imagem para Imagem Única** (passe apenas 1 imagem):
  Usada como referência única para geração imagem-para-imagem.
  *Exemplo de chamada:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Mude a cor da pelagem deste gato para dourado, estilo realista",
    "image": "https://example.com/assets/cat.png"
  }
  ```

* **Referência Multi-Imagem / de Sujeito** (passe múltiplas imagens):
  Usada para referência multi-imagem / de sujeito.
  *Exemplo de chamada:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Integre o personagem da imagem 1 na cena de rua cyberpunk da imagem 2",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/background.png"
    ]
  }
  ```

* **Declaração Explícita de Papel da Imagem (Opcional)**:
  Se desejar especificar com precisão a finalidade de cada imagem, passe os elementos como objetos com o campo `role` ou o equivalente `type`:
  *Exemplo de chamada:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Redesenhe a cena usando o personagem da imagem 1 como referência",
    "image_urls": [
      {
        "url": "https://example.com/character.png",
        "type": "reference_image"
      }
    ]
  }
  ```
