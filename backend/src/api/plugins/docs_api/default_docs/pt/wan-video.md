# Geração de Vídeo WAN

Compatível com OpenAI: `POST /v1/video/generations`. Caminho nativo: `/api/v1/services/aigc/video-generation/video-synthesis`. [API de Geração de Vídeo](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_3_1_0.204b56c3vDOeBa&scm=20140722.H_3049634._.OR_help-T_cn~zh-V_1)

- Envio: `POST /v1/video/generations`
- Polling: `GET /v1/video/generations/{task_id}` ou `GET /v1/tasks/{task_id}`

> **Modos Mutuamente Exclusivos**: Quadros inicial/final (`first_frame` / `last_frame`) e ativos de referência (`reference_*`, `file`, `link`) não podem ser combinados.

---

## 1. Integração Compatível com OpenAI (POST)

* **Caminho**: `https://{{domain}}/v1/video/generations`
* **Autenticação**: `Authorization: Bearer sk-your_token`

### A. Texto para Vídeo

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Um golden retriever correndo entre folhas douradas de outono, câmera lenta cinematográfica, luz do sol filtrando pela floresta",
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Imagem para Vídeo (Quadro Inicial / Quadros Inicial e Final)

1 imagem → quadro inicial; 2 imagens → quadros inicial e final. Você também pode especificar explicitamente `{ "url", "role" }` (`role` pode ser escrito como `type`).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "A câmera avança lentamente enquanto a pessoa se vira naturalmente, iluminação e sombras consistentes",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "720P",
    "duration": 5
  }'
```

### C. Geração de Vídeo com Múltiplas Imagens de Referência

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Use a aparência do personagem da imagem 1 e o cenário de rua da imagem 2, tomada de acompanhamento suave, personagem caminhando naturalmente",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/street.png", "role": "reference_image" }
    ],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Referência Multimodal (Imagem + Vídeo + Áudio)

Exige pelo menos uma imagem de referência ou um vídeo de referência; **apenas áudio não é suportado**.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Os movimentos do personagem acompanham o vídeo de referência com sincronia labial correspondente ao áudio de referência",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/voice_ref.mp3"],
    "resolution": "1080P",
    "duration": 5
  }'
```

### E. Referência por Arquivo / Link de Página Web

`files` e `links` são campos planos de extensão OpenAI; mapeados por padrão para as funções `file` e `link`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Gere um vídeo explicativo com base no documento de referência e no conteúdo da página do produto",
    "files": ["https://example.com/brief.pdf"],
    "links": ["https://example.com/product-page"],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

---

## 2. Resultado de Polling (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Dicionário de Parâmetros Compatíveis com OpenAI

| Parâmetro | Tipo | Obrigatório | Descrição |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Sim | Ex.: `wan3.0-video` |
| `prompt` | `string` | Sim | Descrição em texto |
| `images` / `image_urls` | `array` | Não | Consulte "Formatos de Mídia" e a tabela de `role` abaixo |
| `videos` | `array` | Não | Vídeos de referência; `role` padrão `reference_video` |
| `audios` | `array` | Não | Áudio de referência; `role` padrão `reference_audio`; não pode ser usado como referência única |
| `files` | `array` | Não | URLs de arquivos de referência; `role` padrão `file` |
| `links` | `array` | Não | URLs de páginas web de referência; `role` padrão `link` |
| `resolution` / `size` | `string` | Não | Nível de resolução: `480P` / `720P` / `1080P` (`size` convertido para maiúsculas) |
| `ratio` | `string` | Não | Proporção: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` |
| `duration` | `integer` | Não | Duração (segundos inteiros, ex.: `5`, `10`, padrão `5`) |

**Formatos de Mídia** (aplica-se a `images` / `videos` / `audios` / `files` / `links`):

- String de URL simples: `"https://..."`
- Objeto com `role`: `{ "url": "https://...", "role": "reference_image" }` (`role` pode ser escrito como `type`)

**`role` Padrão de `images` por Quantidade** (quando não especificado explicitamente):

| Quantidade | `role` padrão |
| :--- | :--- |
| 1 | `first_frame` |
| 2 | `first_frame` + `last_frame` |
| 3+ | Todos `reference_image` |

**Todos os Valores de `role`**:

| role | Campo de Origem | Descrição |
| :--- | :--- | :--- |
| `first_frame` | `images` / `image_urls` | Quadro inicial |
| `last_frame` | `images` / `image_urls` | Quadro final |
| `reference_image` | `images` / `image_urls` | Imagem de referência |
| `reference_video` | `videos` | Vídeo de referência (padrão Wan) |
| `reference_audio` | `audios` | Áudio de referência |
| `file` | `files` | Arquivo de referência |
| `link` | `links` | Página web de referência |

---

## 4. Rotas Nativas Alibaba Bailian (Resumo)

| Capacidade | Caminho |
| :--- | :--- |
| Envio de vídeo | `POST /api/v1/services/aigc/video-generation/video-synthesis` |
| Consulta de tarefa | `GET /api/v1/tasks/{task_id}` |

Payloads que já contenham a estrutura oficial `input` / `parameters` são repassados integralmente sem alterações; tarefas assíncronas exigem `X-DashScope-Async: enable`.

---

## 5. Exemplos de Resposta

**Envio**:

```json
{
  "id": "video_task_001",
  "task_id": "video_task_001",
  "status": "pending"
}
```

**Concluído**:

```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/wan_video.mp4" }]
}
```

O polling assíncrono pode retornar `"status": "failed"` mesmo com HTTP 200; consulte [Códigos de Erro e Solução de Problemas do Gateway]({{error_codes_href}}).
