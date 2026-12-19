# Geração de Vídeo Kling

Compatível com OpenAI: `POST /v1/video/generations`. Caminhos nativos (3.0 / 4.0 / 4.5 / Omni): `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}` (ver [Guia do Protocolo Nativo Kling AI]({{doc:kling-ai}})).

* **Envio**: `POST /v1/video/generations` ou rotas nativas `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}`
* **Consulta**: Rotas compatíveis `GET /v1/video/generations/{task_id}` ou `/v1/tasks/{task_id}`; rota nativa `GET /tasks?task_ids=${task_id}`

---

## 1. Exemplos de Código para Envio de Tarefa de Vídeo (POST)

* **HTTP Method**: `POST`
* **Caminho da Solicitação**: `https://{{domain}}/v1/video/generations`
* **Cabeçalho de Autenticação**: `Authorization: Bearer sk-your_token`

### A. Texto para Vídeo Clássico
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Noite chuvosa sob luzes neon de uma metrópole movimentada, um pedestre segurando um guarda-chuva caminhando lentamente pela rua molhada, estilo cinematográfico realista, luz e sombra salpicadas",
    "negative_prompt": "quadro desfocado, baixa qualidade, membros distorcidos, marca d’água",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Imagem para Vídeo Clássico (Controle de Quadro Inicial e Final)
Passe 2 URLs de imagem: a primeira como quadro inicial e a segunda como quadro final, gerando uma transição suave entre elas.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Transição suave da pessoa sorrindo na primeira imagem para a expressão de surpresa na segunda imagem, movimento realista e natural",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### C. Referência Mesclada Multi-Imagem (Exclusivo do Kling-v3-omni)
`kling-v3-omni` suporta referência multi-imagem. Use objetos para especificar um `role` para cada imagem (como `first_frame`, `reference_image`).
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Usando a protagonista da imagem 1 e o cenário de café vintage da imagem 2, gere uma tomada suave com movimento de grua",
    "images": [
      {
        "url": "https://example.com/character.png",
        "role": "first_frame"
      },
      {
        "url": "https://example.com/coffee_shop.png",
        "role": "reference_image"
      }
    ],
    "duration": 5
  }'
```

### D. Geração Multimodal com Referência de Imagem + Referência de Vídeo (Exclusivo do Kling-v3-omni)
Passe imagens e vídeos como referências simultaneamente. Use `role` (ou o equivalente `type`) para especificar com precisão a função de cada imagem.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Use a pessoa da imagem 1 como protagonista, replicando com precisão os movimentos de Tai Chi do vídeo 2, movimento fluido, estilo realista em HD",
    "images": [
      {
        "url": "https://example.com/my_character.png",
        "role": "reference_image"
      }
    ],
    "videos": [
      "https://example.com/taichi_motion.mp4"
    ],
    "duration": 5
  }'
```

### E. Kling 4.5 (`kling-4.5`)
Suporta texto para vídeo, quadro inicial/final, rascunho `480p` e conversão `1080p` (`4`–`45`s; não suporta imagens/vídeos/áudio de referência):

* **Texto / Quadro inicial-final (`1080p`; omita `images` no texto; 1 imagem = inicial, 2 = inicial e final)**:
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "images": ["https://example.com/first.png", "https://example.com/last.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

* **Rascunho `480p` e conversão `1080p`** (`resolution: "480p"` ativa `draft: true` automaticamente, `draft: true` explícito continua compatível; ao converter, envie `draft_id` ou `draft_task_id` com `id` da tarefa ou `/tasks` `outputs[0].id`):
```bash
# 1) Gerar rascunho 480p (basta resolution: "480p")
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in",
    "resolution": "480p",
    "ratio": "16:9",
    "duration": 5
  }'

# 2) Converter rascunho draft_id para 1080p (também aceita draft_task_id)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "draft_id": "video_task_xyz789",
    "resolution": "1080p"
  }'
```

---

## 2. Polling de Resultados da Tarefa (GET)

* **Caminho da Solicitação**: `/v1/video/generations/{task_id}` ou `/v1/tasks/{task_id}`
* **Exemplo de Chamada**:
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Dicionário Completo de Parâmetros

| Parâmetro Compatível com OpenAI | Tipo | Obrigatório | Padrão | Descrição e Restrições |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Sim** | - | Nome do modelo de vídeo, ex.: `kling-v3-omni`, `kling-4.5`. |
| `prompt` | `string` | **Sim** | - | Descrição do movimento da cena, até 2.000 caracteres. |
| `negative_prompt` | `string` | Não | - | Prompt negativo para evitar elementos visuais indesejados ou defeitos de qualidade. |
| `images` / `image_urls` | `array` | Não | - | Array de URLs ou objetos `{url, role/type}` (1 = inicial, 2 = inicial e final). v3 suporta `first_frame` / `middle_frame` / `last_frame` / `refer_image`; `kling-4.5` apenas inicial/final (sem imagens de referência). |
| `videos` | `array` | Não | - | **(Exclusivo do v3-omni)** Array de URLs ou objetos de referência de vídeo. |
| `resolution` | `string` | Não | `"720p"` | Resolução: v3 `"720p"`, `"1080p"`, `"4k"`; `kling-4.5` final `"1080p"`, `"480p"` ativa automaticamente o rascunho. |
| `ratio` | `string` | Não | `"16:9"` | Proporção do vídeo: `"16:9"`, `"9:16"`, `"1:1"` (`kling-4.5` também aceita `"21:9"`, `"4:3"`, `"3:4"`). |
| `duration` | `integer` | Não | `5` | Duração (segundos inteiros: v3 `3`–`15`, `kling-4.5` `4`–`45`). |
| `draft` | `boolean` | Não | `false` | **(kling-4.5 opcional)** Ativado automaticamente em `"480p"`, `true` explícito continua compatível; omitir ao converter. |
| `draft_id` / `draft_task_id` | `string` | Não | - | **(kling-4.5)** ID do rascunho para converter em `1080p` (`draft_id` oficial, compatível `draft_task_id`; aceita `id` ou `/tasks` `outputs[0].id`; omitir `duration`, `ratio`, `draft`, `generate_audio`). |
| `generate_audio` | `boolean` | Não | `false` | `true` gerar efeitos sonoros / `false` mudo. |
| `camera_control` | `object` | Não | - | Controle de câmera. Pode incluir `pan`, `tilt`, `zoom`, `roll`, etc. |

---

## 4. Exemplos de Resposta (200 OK)

* **Resposta do Envio da Tarefa**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Resposta da Consulta de Resultado (Concluída)**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```
