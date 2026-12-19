# Geração de Imagens Midjourney

Compatível com OpenAI: `POST /v1/images/generations`. [Parâmetros Oficiais do Midjourney](https://docs.midjourney.com/hc/en-us/articles/32859204029709-Parameter-List)

> [!IMPORTANT]
> **Leitura Obrigatória Antes da Integração**:
> * **Substituição do Nome do Modelo**: `MJ-v7`, `MJ-v8.1` e `MJ-v8.2` neste guia são **apenas nomes de exemplo** — substitua-os pelos IDs reais dos modelos em "Marketplace de Modelos / Lista de Modelos Disponíveis" na plataforma ao realizar a chamada.
> * **Geração Fixa de 4 Imagens**: Cada requisição gera e retorna sempre **4** URLs de imagens candidatas em grade 2×2 (no array `data`); não há suporte para personalizar a quantidade de imagens por requisição.
> * **Parâmetros Definidos no Prompt**: Não é possível especificar resoluções arbitrárias em pixels diretamente; proporção (`--ar`), qualidade (`--q`), referências de estilo/sujeito (`--sref` / `--oref`) e demais opções são controladas por flags de sufixo no final do texto do `prompt`.

---

## 1. Exemplos de Chamada de Geração de Imagens (POST)

* **Caminho da Solicitação**: `https://{{domain}}/v1/images/generations`
* **Cabeçalhos**: `Authorization: Bearer sk-your_token`, `Content-Type: application/json`

### ① Texto para Imagem
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MJ-v7",
    "prompt": "Futuristic cyberpunk city at night, neon lights, flying drones, rainy street --ar 16:9 --q 2"
  }'
```

### ② Imagem para Imagem (Referência Única)
Suporta 1 imagem de referência base por requisição (JPEG/PNG/WEBP, ≤10MB), enviada pelo campo `image`, com `--iw 0-3` (padrão `1`) ajustando o peso da imagem de referência:
```json
{
  "model": "MJ-v7",
  "image": "https://example.com/reference.png",
  "prompt": "Prompt de exemplo --ar 16:9 --iw 1.5"
}
```

### ③ Referência com Múltiplas Imagens (Assunto / Composição / Cor)
Coloque múltiplas URLs de imagem diretamente no início do `prompt` (separadas por espaços), combinadas com `--iw` para controlar o quanto as imagens de referência influenciam o resultado:
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/1.png https://example.com/2.png Duas pessoas dançando --ar 16:9 --q 2 --iw 1.5"
}
```

### ④ Múltiplas Imagens de Referência de Estilo (`--sref`)
Indicado para herdar o estilo geral (paleta de cores, traço, estética de câmera, texturas etc.) de múltiplas imagens. Separe múltiplas URLs por espaços e use `--sw` (`0`–`1000`, padrão `100`) para controlar o peso do estilo:
```json
{
  "model": "MJ-v8.1",
  "prompt": "A luxury electric SUV driving through a futuristic smart city, cinematic advertising photography --ar 16:9 --q 2 --sref https://example.com/style_car_ad_01.jpg https://example.com/style_neon_city_02.jpg https://example.com/style_lighting_03.jpg --sw 300"
}
```

### ⑤ Referência Universal: Consistência de Personagem / Objeto (`--oref`, apenas `MJ-v7`)
Indicado para manter consistência de pessoas, personagens de IP, objetos, veículos, etc. `--oref` aceita apenas **uma** URL de imagem de referência, combinada com `--ow` (`1`–`1000`, padrão `100`) para controlar a força. Suportado apenas no `MJ-v7`; `MJ-v8.1` e `MJ-v8.2` não suportam `--cref` nem `--oref` (e `--oref` é incompatível com `--q 4` no `MJ-v7`):
```json
{
  "model": "MJ-v7",
  "prompt": "A young female sci-fi explorer standing in a desert alien planet, wearing a white futuristic spacesuit, cinematic lighting, ultra detailed --ar 9:16 --q 2 --oref https://example.com/character_front.jpg --ow 100"
}
```

### ⑥ Combinação de Imagem de Referência de Conteúdo + Estilo
As URLs de imagem no início do `prompt` atuam como **referência de conteúdo/assunto** (peso controlado por `--iw`), enquanto as URLs após `--sref` atuam como **referência de estilo** (peso controlado por `--sw`):
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/product_reference_01.jpg https://example.com/product_reference_02.jpg A premium wireless headphone floating above a reflective black surface, commercial product photography, dramatic studio lighting --ar 1:1 --q 2 --iw 1.3 --sref https://example.com/style_luxury_ad_01.jpg https://example.com/style_black_gold_02.jpg --sw 250"
}
```

### ⑦ Combinação de Referência Universal + Estilo (`--oref` + `--sref`, apenas `MJ-v7`)
Ideal para geração consistente de personagens de dramas curtos, humanos virtuais, personagens de anime e porta-vozes de marca; combine `--oref` (uma imagem de referência de sujeito/personagem + `--ow`) com `--sref` (múltiplas imagens de estilo + `--sw`) (apenas `MJ-v7`):
```json
{
  "model": "MJ-v7",
  "prompt": "A handsome young male fantasy warrior walking through a burning battlefield, heroic pose, detailed armor, cinematic composition --ar 16:9 --q 2 --oref https://example.com/hero_face_01.jpg --ow 100 --sref https://example.com/style_epic_fantasy_01.jpg https://example.com/style_movie_color_02.jpg --sw 200"
}
```

---

## 2. Parâmetros e Recursos

### 2.1 Campos do Corpo da Requisição
| Parâmetro | Tipo | Obrigatório | Descrição |
| :--- | :--- | :---: | :--- |
| `model` | `string` | **Sim** | ID do modelo na plataforma (ex.: `MJ-v7`, `MJ-v8.1`, `MJ-v8.2`; consulte a lista real de modelos da plataforma) |
| `prompt` | `string` | **Sim** | Texto do prompt e sufixos de parâmetros oficiais (ex.: `--ar 16:9 --q 2`) |
| `image` | `string / array` | Não | URL ou Base64 da imagem de referência única (para referência multi-imagem, `--sref` e `--oref` (apenas `MJ-v7`), coloque as URLs diretamente no `prompt`) |

### 2.2 Proporções Padrão (`--ar`) e Regras de Resolução
Controle a proporção da imagem via `--ar W:H` (razão inteira irredutível; proporções decimais fora do padrão não são suportadas e serão aproximadas automaticamente; resolução nativa máxima de ~1,04 milhão de pixels):
* `1:1` (quadrado padrão, avatares/ícones): `1024×1024` (`2048×2048` após upscale)
* `16:9` (papéis de parede/vídeos em paisagem): `1456×816` / `1024×576` (`2048×1152` após upscale)
* `9:16` (retrato móvel/feeds verticais): `816×1456` / `576×1024` (`1152×2048` após upscale)
* `3:2` (fotografia em paisagem): `1344×896` / `1024×682` (`2048×1364` após upscale)
* `2:3` (pôsteres verticais): `682×1024` (`1364×2048` após upscale)
* `4:3`: `1232×928`; `4:5` (retrato padrão): `819×1024` (`1638×2048` após upscale); `21:9` (ultrawide): `1024×432` (`2048×864` após upscale)

### 2.3 Matriz de Compatibilidade de Versões dos Parâmetros de Prompt
| Parâmetro | Descrição | `MJ-v7` | `MJ-v8.1` | `MJ-v8.2` |
| :--- | :--- | :---: | :---: | :---: |
| `--ar` | Proporção da imagem (ex.: `--ar 16:9`) | ✅ | ✅ | ✅ |
| `--q` / `--quality` | Nível de qualidade de renderização | ✅ (`1,2,4`) | ✅ (`1,4`) | ✅ (`1,2,3,4`) |
| `--raw` / `--style raw` | Modo bruto, reduz o embelezamento padrão do MJ | ✅ | ✅ | ✅ |
| `--hd` | Renderização HD nativa em 2K | ❌ | ✅ | ✅ |
| `--chaos` / `--c` | Aleatoriedade e variedade dos resultados (`0`–`100`) | ✅ | ✅ | ✅ |
| `--seed` | Semente aleatória para reproduzir imagens | ✅ | ✅ | ✅ |
| `--stylize` / `--s` | Intensidade de estilização (`0`–`1000`, padrão `250`) | ✅ | ✅ | ✅ |
| `--iw` | Peso da imagem de referência (padrão `1`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) |
| `--no` | Excluir elementos | ✅ | ✅ | ✅ |
| `--sref` | Imagens de referência de estilo (com `--sw 0-1000`, padrão `100`) | ✅ | ✅ | ✅ |
| `--oref` | Referência universal (consistência de objeto / personagem; com `--ow 1-1000`, padrão `100`, imagem única, apenas `MJ-v7`) | ✅ | ❌ | ❌ |
| `--cref` | Referência de personagem (descontinuado, legado V6/Niji 6; use `--oref` no V7, substituído pelo Edit Model no V8.1/V8.2) | ❌ | ❌ | ❌ |
| `--stop` | Interromper renderização no meio do processo | ✅ | ❌ | ❌ |
| `--tile` | Padrões contínuos sem emendas (seamless) | ✅ | ✅ | ✅ |
| `--exp` | Aprimoramento dinâmico de tonalidade | ✅ | ✅ | ✅ |
| `--weird` | Estranheza surreal (`0`–`3000`) | ✅ | ✅ | ✅ |
| `--draft` | Modo rascunho | ✅ | ✅ (regras diferentes) | ✅ |
| `::` | Ponderação por segmentos em multiprompts | ✅ | ❌ | ❌ |

---

## 3. Exemplo de Resposta (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/mj_1.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_2.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_3.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_4.png", "size": "1456x816" }
  ]
}
```
