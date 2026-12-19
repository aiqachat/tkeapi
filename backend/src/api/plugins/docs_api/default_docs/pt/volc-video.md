# Geração de Vídeo Seedance

Compatível com OpenAI: `POST /v1/video/generations`. Caminho nativo: `/api/v3/contents/generations/tasks`. [API de Geração de Vídeo](https://www.volcengine.com/docs/82379/1520757)

## Visão Geral de Capacidades

| Dimensão de Capacidade | Subitem | Seedance 2.5 | Seedance 2.0 | Seedance 2.0 fast | Seedance 2.0 mini |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Model ID** | — | `doubao-seedance-2-5-260628` | `doubao-seedance-2-0-260128` | `doubao-seedance-2-0-fast-260128` | `doubao-seedance-2-0-mini-260615` |
| **Texto para Vídeo** | — | ✓ | ✓ | ✓ | ✓ |
| **Quadro Inicial para Vídeo** | — | ✓ | ✓ | ✓ | ✓ |
| **Quadros Inicial e Final para Vídeo** | — | ✓ | ✓ | ✓ | ✓ |
| **Referência Multimodal Completa** | Referência de imagem | ✓ | ✓ | ✓ | ✓ |
| **Referência Multimodal Completa** | Referência de vídeo | ✓ | ✓ | ✓ | ✓ |
| **Referência Multimodal Completa** | Referência de áudio | ✓ | ✗ (deve combinar com imagem/vídeo) | ✗ (deve combinar com imagem/vídeo) | ✗ (deve combinar com imagem/vídeo) |
| **Referência Multimodal Completa** | Referência combinada (imagem+áudio / imagem+vídeo / vídeo+áudio / imagem+vídeo+áudio) | ✓ | ✓ | ✓ | ✓ |
| **Edição de Vídeo** | — | ✓ | ✓ | ✓ | ✓ |
| **Extensão de Vídeo** | — | ✓ | ✓ | ✓ | ✓ |
| **Geração de Vídeo com Áudio** | — | ✓ | ✓ | ✓ | ✓ |
| **Limite de Ativos de Referência** | — | 50 (30 imagens + 10 vídeos + 10 áudios) | 15 (9 imagens + 3 vídeos + 3 áudios) | 15 (9 imagens + 3 vídeos + 3 áudios) | 15 (9 imagens + 3 vídeos + 3 áudios) |
| **Ferramenta de Busca Web** | — | ✓ | ✓ | ✓ | ✓ |
| **Modo Rascunho (Draft)** | — | ✓ | ✗ | ✗ | ✗ |
| **Retornar Último Quadro** | — | ✓ | ✓ | ✓ | ✓ |
| **Especificações do Vídeo de Saída** | Resolução de saída | 480p (8 bits), 720p (8 bits), 1080p (10 bits) | 480p (8 bits), 720p (8 bits), 1080p (8 bits), 4k (10 bits) | 480p (8 bits), 720p (8 bits) | 480p (8 bits), 720p (8 bits) |
| **Especificações do Vídeo de Saída** | Proporção de saída | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive |
| **Especificações do Vídeo de Saída** | Duração de saída | 4~30s; -1 (o modelo escolhe automaticamente a duração ideal dentro da faixa válida) | 4~15s; -1 (o modelo escolhe automaticamente a duração ideal dentro da faixa válida) | 4~15s; -1 (o modelo escolhe automaticamente a duração ideal dentro da faixa válida) | 4~15s; -1 (o modelo escolhe automaticamente a duração ideal dentro da faixa válida) |
| **Especificações do Vídeo de Saída** | Formato do vídeo de saída | mp4, mov | mp4 | mp4 | mp4 |
| **Inferência Offline** | — | ✗ | ✗ | ✗ | ✗ |

## Cenários e Exemplos de Requisição

Duração `4`–`30` ou `-1`, resolução `480p`/`720p`/`1080p`, até 50 referências (30 imagens + 10 vídeos + 10 áudios).

| Cenário | Body | Restrições 2.5 |
| :--- | :--- | :--- |
| Texto para Vídeo | Apenas `prompt` | Nenhuma |
| Quadro Inicial / Inicial e Final | `images`: `first_frame` / `last_frame` | `ratio=adaptive` |
| Referência para Vídeo | `reference_*` + `omni_reference_task_type=auto` | Vídeos de referência recomendados de 4–30s |
| Edição | `reference_video` + `omni_reference_task_type=edit` | `ratio=adaptive`, `duration=-1` |
| Extensão | `reference_video` + `omni_reference_task_type=extend` | `ratio=adaptive`; duração 4–30 ou `-1` |
| Prévia em Rascunho (Draft) | `draft=true` | Suporta apenas `480p` (fallback automático se omitido), cobrado na tarifa padrão de 480p, válido por 7 dias |
| Converter Rascunho em Final | `draft_task_id` + `resolution` | Herda automaticamente prompt e ativos do rascunho; especifique a resolução alvo para gerar o vídeo final |

```http
POST https://{{domain}}/v1/video/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### Texto para Vídeo
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Um gatinho de casaco vermelho pegando flocos de neve na neve, tomada macro cinematográfica",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```
`duration` pode ser definido como `30` ou `-1` (seleção automática pelo modelo).

### Imagem para Vídeo (Quadro Inicial / Quadros Inicial e Final)
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "A cena faz transição do nascer do sol para uma tempestade enquanto uma garota diz xis para a câmera, movimento orbital de câmera",
  "images": [
    {"url": "https://example.com/first.png", "role": "first_frame"},
    {"url": "https://example.com/last.png", "role": "last_frame"}
  ],
  "ratio": "adaptive",
  "duration": 5,
  "generate_audio": true
}
```
Se precisar apenas do quadro inicial, omita o item `last_frame`. Duas URLs simples também são inferidas como quadros inicial e final.

### Referência para Vídeo
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Mantenha o personagem consistente com a imagem de referência, siga os movimentos do vídeo de referência e acompanhe o ritmo do áudio de referência",
  "images": [{"url": "https://example.com/char.png", "role": "reference_image"}],
  "videos": [{"url": "https://example.com/motion.mp4", "role": "reference_video"}],
  "audios": [{"url": "https://example.com/bgm.mp3", "role": "reference_audio"}],
  "ratio": "16:9",
  "duration": 12,
  "generate_audio": true,
  "omni_reference_task_type": "auto"
}
```
Você pode passar apenas imagens, apenas vídeos ou apenas áudio (2.5). `role` e `type` são equivalentes.

### Edição de Vídeo
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Mude o casaco para vermelho mantendo inalterados a composição e o movimento de câmera",
  "videos": [{"url": "https://example.com/edit.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": -1,
  "generate_audio": true,
  "omni_reference_task_type": "edit",
  "output_format": "mov"
}
```

### Extensão de Vídeo
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Continue a história enquanto o personagem segue caminhando pela rua",
  "videos": [{"url": "https://example.com/clip.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": 11,
  "generate_audio": true,
  "omni_reference_task_type": "extend",
  "output_format": "mov"
}
```

### Prévia em Rascunho e Renderização Final (Draft Mode)

O Seedance 2.5 suporta um modo rascunho em duas etapas: primeiro gere uma prévia em 480p com baixo custo e, depois de satisfeito, converta para o vídeo final em alta definição.

#### Etapa 1: Gerar Prévia de Rascunho em 480p
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "Um gatinho de casaco vermelho pegando flocos de neve na neve, tomada macro cinematográfica",
  "draft": true
}
```
> **Dica**: Ao definir `"draft": true`, não é necessário informar resolução — o sistema envia em `480p` por padrão e cobra exatamente como um vídeo 480p comum. Após o envio bem-sucedido, você recebe um ID de tarefa de rascunho válido por **7 dias**.

#### Etapa 2: Gerar Vídeo Final em HD a partir do Rascunho
```json
{
  "model": "doubao-seedance-2-5",
  "draft_task_id": "cgt-xxxxxxxx",
  "resolution": "1080p"
}
```
> **Dica**: Informe `draft_task_id` (um ID de tarefa de rascunho gerado nos últimos 7 dias) e a `resolution` desejada (como `720p` / `1080p`). O modelo herda automaticamente o prompt, os materiais de referência, a proporção e a semente do rascunho original, sem necessidade de reenviar parâmetros.

`omni_reference_task_type`: `auto` (inferido a partir do prompt; falha assincronamente se restrições forem violadas) / `edit` / `extend` (validados no envio). Os prompts devem corresponder ao tipo (edição: modificar/substituir/adicionar/remover; extensão: estender/continuar/prosseguir).

`output_format`: `mp4` (padrão, ampla compatibilidade) / `mov` (recomendado para edição, extensão e correção de cor em pós-produção).

Parâmetros opcionais comuns: `web_search`, `watermark`, `return_last_frame`, `seed`. Se um array oficial `content` for fornecido, todo o payload será repassado diretamente — não adicione `prompt`/`images` por cima.

### Resposta (Compatível com OpenAI)

`POST /v1/video/generations` retorna imediatamente um ID de tarefa:

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "pending",
  "created": 1719441600
}
```

`GET /v1/video/generations/{id}` quando concluído:

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "completed",
  "created": 1719441600,
  "data": [{ "url": "https://example.com/output/seedance.mp4" }],
  "usage": {
    "prompt_tokens": 128,
    "completion_tokens": 256,
    "total_tokens": 384
  }
}
```

Obtenha o vídeo gerado em `data[0].url`. `usage` informa o consumo de tokens OpenAI, ou 0 se não retornado pelo upstream. Em caso de falha, `status` será `failed` acompanhado de `error`.

## Dicionário Completo de Parâmetros

| Parâmetro | Tipo | Obrigatório | Descrição |
| :--- | :--- | :--- | :--- |
| `model` | string | Sim | Recomendado: `doubao-seedance-2-5` |
| `prompt` | string | Sim | Intenção da cena / edição / extensão |
| `images` / `image_urls` | array | Não | URL ou `{url, role}`: `first_frame` / `last_frame` / `reference_image` |
| `videos` | array | Não | `{url, role: "reference_video"}` |
| `audios` | array | Não | `{url, role: "reference_audio"}`; 2.5 suporta apenas áudio |
| `resolution` | string | Não | 2.5: `480p` / `720p` / `1080p` |
| `ratio` | string | Não | `21:9` `16:9` `4:3` `1:1` `3:4` `9:16` `adaptive` |
| `duration` | integer | Não | 2.5: `4`–`30` ou `-1` (seleção automática do modelo) |
| `omni_reference_task_type` | string | Não | Tipo de tarefa multimodal: `auto` / `edit` / `extend`. `edit`/`extend` validados no envio; `auto` falha assincronamente se os limites forem violados |
| `output_format` | string | Não | `mp4` (padrão) / `mov` (recomendado para edição e extensão) |
| `generate_audio` | boolean | Não | `true` gerar áudio (padrão) / `false` mudo |
| `watermark` | boolean | Não | `true` com marca d'água / `false` sem marca d'água (padrão) |
| `return_last_frame` | boolean | Não | `true` retornar link do último quadro / `false` não retornar (padrão) |
| `web_search` | boolean | Não | `true` ativar / `false` desativar busca na web (padrão) |
| `seed` | integer | Não | Semente aleatória inteira (`-1` ou omitido para aleatório) |
| `camera_fixed` | boolean | Não | `true` câmera fixa / `false` câmera livre (padrão) |
| `content` | array | Não | Array multimodal oficial; repassado diretamente se fornecido |
| `draft` | boolean | Não | `true` ativar prévia em rascunho `480p` / `false` vídeo final normal (padrão) |
| `draft_task_id` | string | Não | ID da tarefa de rascunho referenciado ao converter rascunho em vídeo final (válido por 7 dias) |

`role` e `type` são equivalentes.

---

## 2.0 e Anteriores

`doubao-seedance-2-0` (e fast/mini): substitua `model` nos exemplos acima pelo ID correspondente. A duração é `4`–`15` ou `-1`; a resolução chega a `4k` (exceto fast/mini); o modo de primeiro quadro não exige `adaptive`; máximo de 15 referências (9 imagens + 3 vídeos + 3 áudios), sem suporte a apenas áudio.

```json
{
  "model": "doubao-seedance-2-0",
  "prompt": "Um gatinho de casaco vermelho pegando flocos de neve na neve, tomada macro cinematográfica",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 5,
  "generate_audio": true
}
```
