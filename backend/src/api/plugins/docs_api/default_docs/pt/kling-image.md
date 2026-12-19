# Geração de Imagem Kling

Compatível com OpenAI: `POST /v1/images/generations`. Caminhos nativos: `/v1/images/generations`, `/v1/images/omni-image`.

---

## 1. Exemplos de Código para Envio de Tarefa de Imagem (POST)

* **HTTP Method**: `POST`
* **Caminho da Solicitação**: `https://{{domain}}/v1/images/generations`
* **Cabeçalho de Autenticação**: `Authorization: Bearer sk-your_token`

### A. Texto para Imagem Clássico (com Controle de Proporção e Prompt Negativo)

Você pode controlar os resultados gerados especificando proporção, resolução e prompts negativos.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Rua movimentada da cidade em uma noite chuvosa com luzes neon refletindo no pavimento molhado, estilo sci-fi realista, iluminação cinematográfica em baixa luz, resolução 4k",
    "negative_prompt": "baixa qualidade, desfocado, anatomia quebrada, distorcido, feio",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Imagem para Imagem e Referência Multi-Sujeito (Image-to-Image / Subject Image)

Passe `image` / `image_urls` para geração imagem-para-imagem ou referência de sujeito (1 imagem para imagem-para-imagem, várias para referência de sujeito).
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Redesenhe o personagem de desenho animado da imagem 1 e integre-o ao fundo mantendo a pose consistente",
    "image_urls": [
      "https://example.com/assets/cartoon_char.png",
      "https://example.com/assets/background_scene.png"
    ],
    "ratio": "3:4",
    "n": 1
  }'
```

---

## 2. Dicionário Completo de Parâmetros

| Parâmetro | Tipo | Obrigatório | Padrão | Descrição e Restrições |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Sim** | - | Modelo de geração de imagem, ex.: `kling-v3-omni`. |
| `prompt` | `string` | **Sim** | - | Prompt de descrição da imagem, até 2.000 caracteres. |
| `negative_prompt` | `string` | Não | - | Prompt negativo. |
| `ratio` / `aspect_ratio` | `string` | Não | `"1:1"` | Proporção. Opções: `"1:1"`, `"16:9"`, `"9:16"`, `"4:3"`, `"3:4"`. |
| `resolution` / `size` | `string` | Não | `"1k"` | Nível de resolução: `"1k"` / `"2k"`. |
| `image` | `string / array` | Não | - | URL da imagem de referência (string ou array). |
| `image_urls` | `array` | Não | - | Array de URLs de imagens de referência. |
| `n` | `integer` | Não | `1` | Número de imagens a gerar, normalmente `1`–`4`. |
| `watermark` | `boolean` | Não | `false` | `true` com marca d'água / `false` sem marca d'água. |
| `response_format` | `string` | Não | `"url"` | `"url"` ou `"b64_json"`. |

---

## 3. Exemplo de Resposta (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_kling_city.png"
    }
  ]
}
```
