# Geração de Imagens Seedream

Compatível com OpenAI: `POST /v1/images/generations`. Caminho nativo: `/api/v3/images/generations`. [Documentação oficial Seedream 5.5](https://docs.volcengine.com/docs/ark/seedream-5-5?lang=zh) · [Image Generation API](https://www.volcengine.com/docs/82379/1541523)

> [!IMPORTANT]
> **Principais diferenças entre modelos**:
> * **Seedream 5.5 (`doubao-seedream-5-5-261028`)** [Novo topo de linha]: Aprimora **consistência em edições multi-turnos**, **RGBA transparente nativo** em texto-para-imagem e imagem-para-imagem (até 10 referências comuns, sem canal alfa exigido), **decomposição fina em camadas** (1 base + até **99** camadas via `layer_decomposition_options.max_images`) e **OCR enriquecido** (`text_recognition: true`). Padrões: `output_format: "png"`, `background: "auto"`. **Não suporta grupo (`n > 1`), busca web nem streaming**.
> * **Seedream 5.0 Flash (`doubao-seedream-5-0-flash-260915`)** [Rápido] / **5.0 Pro (`doubao-seedream-5-0-pro-260628`)**: Imagem única, edição interativa, camadas (1 base + até 16) e fundo transparente (apenas 1 PNG RGBA). Padrões: `output_format: "jpeg"`, `background: "opaque"`. **Sem grupo, OCR, busca web ou streaming**.
> * **Seedream 5.0 Lite (`doubao-seedream-5-0-260128`) / 4.5 (`doubao-seedream-4-5-251128`)** [Grupo]: Suporta **geração em grupo (`n: 2~15`)**, busca web (5.0 Lite) e streaming; sem camadas, RGBA ou OCR.

---

## 1. Exemplos de requisição (POST)

* **Caminho**: `https://{{domain}}/v1/images/generations`
* **Auth**: `Authorization: Bearer sk-your_token`

### A. Imagem única (Seedream 5.5 / 5.0 Flash recomendado)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Um Shiba Inu em traje festivo vermelho sob lanternas vermelhas celebrando o Ano Novo, ilustração acolhedora",
    "size": "2K",
    "watermark": false
  }'
```

### B. Geração em grupo (apenas 5.0 Lite / 4.5)

Passando `n` (2–15), o gateway converte automaticamente para `sequential_image_generation: "auto"` e `sequential_image_generation_options: {"max_images": n}`. **Não suportado em 5.5 / 5.0 Flash / 5.0 Pro**.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-0-260128",
    "prompt": "Quadrinho de 4 quadros de um gatinho explorando uma floresta mágica, ilustração suave",
    "size": "2K",
    "n": 4,
    "watermark": false
  }'
```

### C. Imagem-para-imagem / Edição consistente multi-turnos

5.5 / 5.0 Flash / 5.0 Pro aceitam 1–10 referências (incluindo `<bbox>x1 y1 x2 y2</bbox>`); 5.0 Lite / 4.5 aceitam 1–14. No **Seedream 5.5**, prefira entradas RGB com `background: "opaque"` para manter consistência entre rodadas.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Adicione óculos escuros redondos vintage mantendo rosto, cabelo, roupas, fundo e composição inalterados",
    "image": [
      "https://example.com/assets/portrait_round1.png"
    ],
    "size": "2K",
    "output_format": "png",
    "background": "opaque",
    "watermark": false
  }'
```

### D. Imagem RGBA transparente nativa (`background: "transparent"`)

* **Seedream 5.5**: Suporta **texto-para-RGBA** e **imagem-para-RGBA** (até 10 referências sem transparência prévia).
* **Seedream 5.0 Flash / Pro**: Apenas 1 PNG transparente na entrada.
* Com `background: "transparent"`, `output_format` deve ser **`png`** (`jpeg` gera erro).

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Display de acrílico transparente com tema natalino e borda branca fina, fundo transparente",
    "size": "2K",
    "output_format": "png",
    "background": "transparent",
    "watermark": false
  }'
```

### E. Decomposição fina em camadas e OCR enriquecido (`layer_decomposition`)

* **Seedream 5.5**: 1 imagem → **1 base (`z_index=0`) + até 99 camadas PNG transparentes**. Ajuste `layer_decomposition_options.max_images` (`2–100`, padrão `30`) e `text_recognition: true` para OCR enriquecido em camadas de texto regular.
* **Seedream 5.0 Flash / Pro**: Até 1 base + 16 camadas; sem `layer_decomposition_options` ou OCR.
* Nota: Não envie `background` na decomposição (causa erro). `output_format` aplica-se somente à base; camadas são sempre PNG transparentes e `size` padrão é `auto`.

```json
{
  "model": "doubao-seedream-5-5-261028",
  "prompt": "Separe o título, a ilustração principal e os adornos em camadas independentes reconstruindo a base",
  "image": "https://example.com/poster.png",
  "layer_decomposition": true,
  "layer_decomposition_options": {
    "max_images": 30,
    "text_recognition": true
  },
  "size": "auto",
  "output_format": "png",
  "watermark": false
}
```

---

## 2. Dicionário de parâmetros

| Parâmetro | Tipo | Obrigatório | Padrão | Descrição |
| :--- | :--- | :--- | :--- | :--- |
| `model` | string | **Sim** | - | `doubao-seedream-5-5-261028`, `doubao-seedream-5-0-flash-260915`, `doubao-seedream-5-0-pro-260628`, `doubao-seedream-5-0-260128` |
| `prompt` | string | Condicional | - | Descrição ou instrução (opcional em decomposição automática) |
| `image` / `image_urls` | string / array | Não | - | URL ou Base64 minúsculo (`data:image/png;base64,...`). 5.5/5.0: 1–10 imagens (≤30 MB, `[196, 6000×6000]`); camadas: 1 `png/jpeg` (`[512×512, 6000×6000]`); Lite/4.5: 1–14 |
| `size` / `resolution` | string | Não | `"2K"` (`"auto"` camadas) | Modo 1: `1K`/`1.5K`/`2K` (camadas + `auto`; Lite `2K`/`3K`/`4K`). Modo 2 (só geração): `LxA` em pixels (`[921600, 4624220]`, proporção `[1/16, 16]`) |
| `n` | integer | Não | `1` | Quantidade (1–15). `n > 1` apenas em 5.0 Lite / 4.5 |
| `sequential_image_generation` | string | Não | `"disabled"` | `"auto"` / `"disabled"` (apenas Lite / 4.5) |
| `sequential_image_generation_options` | object | Não | - | Ex. `{"max_images": 4}` (apenas Lite / 4.5) |
| `layer_decomposition` | boolean | Não | `false` | `true` ativar decomposição em camadas / `false` geração normal (5.5: 1 base+≤99; 5.0 Flash/Pro: ≤16) |
| `layer_decomposition_options` | object | Não | - | **Apenas Seedream 5.5**: `max_images` (integer, `[2, 100]`, padrão `30`, base+camadas); `text_recognition` (boolean: `true` ativar / `false` desativar OCR rico, padrão `false`) |
| `background` | string | Não | 5.5:`"auto"`<br>5.0:`"opaque"` | `auto` / `transparent` / `opaque`. **Apenas geração** (erro em camadas); `transparent` exige `output_format: "png"` |
| `output_format` | string | Não | 5.5:`"png"`<br>5.0:`"jpeg"` | `png` / `jpeg` (em camadas afeta só a base) |
| `response_format` | string | Não | `"url"` | `url` (válida por 24h) ou `b64_json` |
| `watermark` | boolean | Não | `true` | `true` marca d'água "IA" no canto inferior direito / `false` sem marca d'água |
| `web_search` | boolean | Não | `false` | `true` ativar / `false` desativar busca web (**apenas 5.0 Lite**; não suportado em 5.5 / 5.0 Flash / Pro) |
| `stream` | boolean | Não | `false` | `true` streaming / `false` resposta única (apenas 5.0 Lite / 4.5; não suportado em 5.5 / 5.0 Flash / Pro) |
| `seed` | integer | Não | - | Semente aleatória inteira (aleatório se omitido; mesmo valor reproduz resultado) |

---

## 3. Resposta e OCR enriquecido

* **Padrão**: `data[].url` (válida 24h) ou `data[].b64_json`.
* **Camadas**: Array ordenado por `z_index` (`0` = base; demais = PNGs transparentes com `bounding_box.absolute` e `normalized` `[0, 1000]`).
* **OCR enriquecido (apenas Seedream 5.5)**: Camadas de texto regular retornam `data[].text_recognition` com `text`, `lines[].bounding_box` e `lines[].runs[]` (`text` + `style`: `similar_font_family`, `foreground_color`, `bold`, `italic`, `underline`, `strikethrough`, `shadow`, `translucent`).

---

## 4. Matriz comparativa

| Recurso | Seedream 5.5 (Novo) | Seedream 5.0 Flash | Seedream 5.0 Pro | Seedream 5.0 Lite | Seedream 4.5 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Model ID** | `doubao-seedream-5-5-261028` | `doubao-seedream-5-0-flash-260915` | `doubao-seedream-5-0-pro-260628` | `doubao-seedream-5-0-260128` | `doubao-seedream-4-5-251128` |
| **Imagem única** | ✅ | ✅ | ✅ | ✅ | ✅ |
| **Grupo (`n > 1`)** | ❌ (n=1) | ❌ (n=1) | ❌ (n=1) | ✅ (≤15) | ✅ (≤15) |
| **Referências** | 1–10 | 1–10 | 1–10 | 1–14 | 1–14 |
| **RGBA (Texto)** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **RGBA (Imagem)** | ✅ (≤10 comuns) | ⚠️ 1 PNG RGBA | ⚠️ 1 PNG RGBA | ❌ | ❌ |
| **Camadas** | ✅ (1 + ≤99) | ✅ (1 + ≤16) | ✅ (1 + ≤16) | ❌ | ❌ |
| **Máx. camadas (`max_images`)** | ✅ (2–100, pad. 30) | ❌ | ❌ | ❌ | ❌ |
| **OCR enriquecido** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **Busca / Streaming** | ❌ / ❌ | ❌ / ❌ | ❌ / ❌ | ✅ / ✅ | ❌ / ✅ |
| **Formato / Fundo padrão** | `png` / `auto` | `jpeg` / `opaque` | `jpeg` / `opaque` | `jpeg` / — | `jpeg` / — |
