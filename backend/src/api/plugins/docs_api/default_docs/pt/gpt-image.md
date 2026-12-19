# Geração de Imagem GPT

Os exemplos de código deste guia seguem a **especificação oficial OpenAI Images**. Os endpoints e parâmetros são **100% compatíveis** com a especificação oficial da OpenAI. Você pode chamá-los diretamente usando os SDKs oficiais da OpenAI (ex.: bibliotecas `openai` de Python / Node.js) ou parâmetros nativos, ou aproveitar as extensões da plataforma (como envio direto de URLs de imagem da web ou arrays de referência multi-imagem) para integração rápida sem alterar a lógica de negócio existente.

Referências oficiais: [API de Geração de Imagem (Generate)](https://developers.openai.com/api/reference/resources/images/methods/generate?site_locale=en), [API de Edição de Imagem (Edit)](https://developers.openai.com/api/reference/resources/images/methods/edit?site_locale=en).

---

## 1. Endereços Base de Chamada (Endpoint)

* **Texto para Imagem (Generations)**: `POST https://{{domain}}/v1/images/generations`
* **Edição e Repintura de Imagem (Edits)**: `POST https://{{domain}}/v1/images/edits`
* **Autenticação**: `Authorization: Bearer sk-your_token`
* **Formato da Solicitação**: `application/json` (recomendado, suporta envio direto de URL de imagem da web) ou `multipart/form-data` (envio oficial de arquivo binário)

---

## 2. Modelos Recomendados (Models)

| ID do Modelo | Recursos e Pontos Fortes | Cenários Recomendados |
| :--- | :--- | :--- |
| `gpt-image-2.5-flare` | **Modelo principal recomendado**. Maior velocidade, menor custo, detalhes refinados e excelente fidelidade ao prompt | Escolha padrão para produção, geração em alta concorrência, imagens cotidianas e apps interativos |
| `gpt-image-2.5-sunburst` | **Modelo flagship de alta fidelidade**. Capacidade máxima de computação, microtexturas requintadas e composição complexa de cenas no ápice | Design visual comercial, impressão em pôsteres, cenas complexas e exigência rigorosa de microdetalhes |
| `gpt-image-2` | Modelo base clássico da geração anterior com sólida compatibilidade retroativa | Fluxos de trabalho legados e compatibilidade com sistemas existentes |

---

## 3. Guia Rápido de Resolução e Tamanho (Size & Aspect Ratio)

Os endpoints suportam proporções predefinidas oficiais e dimensões personalizadas. Você pode enviar diretamente as resoluções padrão abaixo sem calcular múltiplos manualmente:

| Tipo de Proporção | Proporção | 1K Padrão (Recomendado) | 2K Alta Definição | 4K Ultra-HD (Qualidade Máxima) | Casos de Uso Típicos |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Quadrada** | `1:1` | `1024x1024` | `2048x2048` | `2880x2880` | Avatares, imagens principais de produtos, arte quadrada |
| **Paisagem Widescreen / Vídeo** | `16:9` | `1280x720` | `2048x1152` | `3840x2160` | Papéis de parede de desktop, miniaturas de vídeo horizontal, apresentações |
| **Retrato Mobile / Pôster** | `9:16` | `720x1280` | `1152x2048` | `2160x3840` | Papéis de parede de celular, capas de vídeos curtos, pôsteres verticais |
| **Paisagem Tradicional** | `4:3` | `1024x768` | `2048x1536` | `3264x2448` | Exibição em tablets, telas paisagem tradicionais |
| **Retrato Tradicional** | `3:4` | `768x1024` | `1536x2048` | `2448x3264` | Páginas de detalhes de e-commerce, cards de redes sociais |
| **Paisagem Fotográfica DSLR** | `3:2` | `1536x1024` | `2048x1360` | `3504x2336` | Fotografia profissional, páginas duplas de álbuns e editoriais |
| **Retrato Fotográfico DSLR** | `2:3` | `1024x1536` | `1360x2048` | `2336x3504` | Fotografia de retrato, capas de livros |
| **Ultrawide Cinematográfico** | `21:9` | `1344x576` | `2016x864` | `3840x1648` | Banners cinematográficos, papéis de parede ultrawide |
| **Adaptativo** | `auto` | Inferido automaticamente pelo modelo com base na semântica do prompt | - | Criação livre de uso geral |

> [!TIP]
> **Regras para Resoluções Personalizadas**: É possível enviar qualquer `WIDTHxHEIGHT` arbitrário (ex.: `1536x864`), desde que atenda a:
> 1. **Múltiplos de 16**: Tanto a largura quanto a altura devem ser estritamente múltiplas inteiras de 16;
> 2. **Limites de Proporção**: A proporção entre lados deve estar entre `1:3` e `3:1` (ou seja, `0.33 <= W/H <= 3.0`);
> 3. **Intervalo Total de Pixels**: O total de pixels deve estar em `[655,360, 8,294,400]`, com dimensão máxima única de `3840` (dimensões nível 4K acima de `2560x1440` exigem maior tempo de processamento).

---

## 4. Parâmetros Principais da Solicitação

| Parâmetro | Tipo | Obrigatório | Padrão | Descrição e Sugestões de Uso |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Sim** | - | Nome do modelo; recomendados `gpt-image-2.5-flare`, `gpt-image-2.5-sunburst` (legado: `gpt-image-2`) |
| `prompt` | `string` | **Sim** | - | Descrição textual do conteúdo da cena, estilo artístico visual, iluminação e composição (máx. ~32.000 caracteres) |
| `size` | `string` | Não | `auto` | Resolução de saída; pode enviar predefinições da tabela acima (ex.: `1024x1024`, `3840x2160`) ou dimensões personalizadas compatíveis |
| `quality` | `string` | Não | `auto` | **Nível de Qualidade de Renderização**:<br>• `auto`: Seleção adaptativa inteligente (padrão);<br>• `low`: Baixo consumo e ultrarrápido, ideal para rascunhos conceituais e prototipagem rápida;<br>• `medium`: Equilibrado para interações diárias;<br>• `high`: Recomendado para produção, texturas ricas e naturais;<br>• `xhigh` / `max`: **Exclusivo do GPT-Image-2.5**, fotorrealismo supremo e microdetalhes para impressão comercial. |
| `background` | `string` | Não | `auto` | **Transparência de Fundo**:<br>• `auto`: Identificação automática (padrão);<br>• `transparent`: **Gera imagem com fundo transparente** (sujeito isolado), **deve ser usado com `output_format="png"` ou `"webp"`**;<br>• `opaque`: Impõe fundo com cena opaca. |
| `output_format` | `string` | Não | `png` | **Formato de Codificação da Imagem**: `png` (sem perdas/suporta transparência), `webp` (alta compressão/suporta transparência), `jpeg` (com perdas/sem transparência) |
| `output_compression` | `integer` | Não | `100` | **Taxa de Compressão da Imagem**: `0` ~ `100`, efetivo apenas para `webp` ou `jpeg`; valores menores geram arquivos mais leves |
| `moderation` | `string` | Não | `auto` | **Política de Moderação de Conteúdo**: `auto` (filtro de segurança padrão) ou `low` (filtro relaxado para reduzir falsos bloqueios em criação artística ou anatomia médica) |
| `n` | `integer` | Não | `1` | Número de imagens geradas por solicitação (`1` ~ `10`) |
| `response_format` | `string` | Não | `url` | **Formato de Retorno**: `url` (link hospedado pelo gateway) ou `b64_json` (dados em Base64). O gateway adapta automaticamente ao upstream e retorna URL ou Base64 conforme este parâmetro |
| `image` | `file / string / array` | Não | - | **Apenas para `/v1/images/edits`**: Imagem(ns) base e de referência. **Suporta imagem única ou múltiplas** (até 16 imagens):<br>• **Imagem única**: Passe uma única string de URL ou um arquivo Form-Data;<br>• **Múltiplas imagens**: Passe um array de URLs de imagem (ex.: `["https://...", "https://..."]`) ou especifique múltiplas vezes `-F "image=@file1" -F "image=@file2"`;<br>• Aliases compatíveis: Também aceita arrays `images` ou `image_urls`. |
| `mask` | `file / string` | Não | - | **Apenas para `/v1/images/edits`**: Máscara de edição. Deve ser um PNG com canal Alpha, onde as áreas transparentes (Alpha=0) indicam a região alvo de repintura |

---

## 5. Cenários Práticos de Texto para Imagem (Text-to-Image)

### A. Início Rápido Básico (Chamada Mínima)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Um astronauta em estilo minimalista em pé na superfície vermelha de Marte, com um fundo deslumbrante de galáxia cósmica",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. Papel de Parede 4K Ultra-HD (16:9 + Qualidade Máxima max)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-sunburst",
    "prompt": "Megacidade cyberpunk futurista em uma noite chuvosa, reflexos de luzes neon vibrantes no asfalto molhado, dirigíveis entre arranha-céus, textura 8k ultradetalhada",
    "size": "3840x2160",
    "quality": "max",
    "output_format": "png",
    "n": 1
  }'
```

### C. Sujeito Isolado com Fundo Transparente (Transparent Background)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Um ícone 3D de pasta em vidro fosco translúcido, design minimalista moderno, bordas limpas, fundo totalmente transparente, isolado sem sombras",
    "size": "1024x1024",
    "background": "transparent",
    "output_format": "png"
  }'
```

---

## 6. Edição de Imagem e Repintura Local (Image Edits)

Suporta envio direto de URL de imagem da web via JSON (sem baixar arquivos) e envio padrão de arquivos via Form-Data.

### A. Edição JSON com Imagem Única / Múltiplas Imagens (Envio Direto de URLs, Até 16 Imagens)

Passe uma única string de URL para uma imagem ou um array de URLs para mesclagem multi-imagem e transferência de estilo:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": [
      "https://example.com/assets/character.png",
      "https://example.com/assets/cyberpunk_style.png"
    ],
    "prompt": "Mantenha as características faciais e o sujeito idênticos, integrando a pessoa ao estilo cyberpunk futurista e às roupas da segunda imagem",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. Repintura Local com Máscara (Mask Inpainting)

Especifique uma máscara de transparência com `mask`. Os pixels transparentes (Alpha=0) serão repintados e substituídos:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/my_avatar.png",
    "mask": "https://example.com/assets/mask_face.png",
    "prompt": "Adicione óculos de sol aviador espelhados estilosos na área mascarada do rosto com iluminação realista",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### C. Form-Data Oficial (Envio Direto de Arquivo Binário Local)

Suporta envio direto único `-F "image=@file.png"` ou múltiplo `-F "image=@file1.png" -F "image=@file2.png"`:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/my_avatar.png" \
  -F "mask=@/path/to/mask_face.png" \
  -F "prompt=Adicione óculos de sol futuristas estilosos na área mascarada mantendo iluminação realista" \
  -F "size=1024x1024" \
  -F "quality=high" \
  -F "n=1"
```

---

## 7. Exemplos de Resposta (200 OK)

### Formato de Saída Padrão por URL:
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_astronaut_gptimage25.png"
    }
  ]
}
```

### Formato de Saída em Base64 (Quando `"response_format": "b64_json"` é solicitado):
```json
{
  "created": 1719441600,
  "data": [
    {
      "b64_json": "iVBORw0KGgoAAAANSUhEUgAABAAAAAQACAIAAAD..."
    }
  ]
}
```
