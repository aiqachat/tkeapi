# Geração de Vídeo MiniMax

Compatível com OpenAI: `POST /v1/video/generations`. Caminho nativo: `/v2/video_generation`. [API de Geração de Vídeo](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

O MiniMax H3 oferece suporte a texto para vídeo, imagem para vídeo com quadros inicial e final e referência multimodal (imagem/vídeo/áudio) para vídeo. Atualmente, dois modos de chamada são suportados:

- Compatível com OpenAI: envie via `POST /v1/video/generations` e faça polling via `GET /v1/video/generations/{task_id}`
- Nativo oficial MiniMax: envie via `POST /v2/video_generation` e faça polling via `GET /v2/query/video_generation/{task_id}`

> **Modos Mutuamente Exclusivos**: A geração por quadros inicial/final (`first_frame`/`last_frame`) e a geração por referência (`reference_image`/`reference_video`/`reference_audio`) não podem ser combinadas.

---

## 1. Integração Compatível com OpenAI (POST)

* **HTTP Method**: `POST`
* **Caminho da Solicitação**: `https://{{domain}}/v1/video/generations`
* **Cabeçalho de Autenticação**: `Authorization: Bearer sk-your_token`

### A. Texto para Vídeo

Para texto para vídeo, `ratio` é obrigatório e não pode ser `adaptive`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Trailer épico de ópera espacial: uma capitã permanece sozinha diante da janela de observação enquanto a frota entra em dobra, a ponte treme e ela é deixada para trás",
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Imagem para Vídeo (Quadro Inicial / Quadros Inicial e Final)

1 imagem assume como padrão o quadro inicial; 2 imagens assumem como padrão quadro inicial + quadro final. Você também pode especificar `role` explicitamente.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "A câmera avança em direção ao personagem ao fundo enquanto o vapor sobe mais denso da tigela de lámen, movimento suave e natural",
    "images": [
      "https://example.com/first_frame.png",
      "https://example.com/last_frame.png"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

Exemplo de função (role) explícita:

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "A pessoa se vira lentamente e sorri enquanto a câmera se aproxima suavemente",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "resolution": "768P",
    "duration": 6
  }'
```

### C. Geração de Vídeo com Múltiplas Imagens de Referência

Use `role: "reference_image"` (ou o campo equivalente `type`). Quadros inicial/final não podem ser enviados junto com o modo de referência.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "Usando a aparência do personagem da imagem 1 e o ambiente de cafeteria da imagem 2, movimento suave de grua enquanto o personagem leva o café e se senta",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/cafe.png", "role": "reference_image" }
    ],
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Geração por Referência Multimodal (Imagem + Vídeo + Áudio)

Exige pelo menos uma imagem de referência ou um vídeo de referência; apenas áudio não é suportado.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "O personagem diz: Siga o vento, viva o momento. O timbre acompanha o áudio de referência e os movimentos acompanham o vídeo de referência",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": [
      "https://example.com/motion_ref.mp4"
    ],
    "audios": [
      "https://example.com/voice_ref.mp3"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

---

## 2. Resultado de Polling Compatível com OpenAI (GET)

* **Caminho da Solicitação**: `/v1/video/generations/{task_id}` ou `/v1/tasks/{task_id}`

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Exemplos de Rota Nativa Oficial MiniMax

As rotas nativas são ideais para clientes já integrados com o SDK ou payloads oficiais da MiniMax — basta substituir a Base URL e a autenticação, sem precisar reescrever para o formato compatível com OpenAI.

### A. Envio Nativo de Tarefa

* **Caminho da Requisição**: `/v2/video_generation`

```bash
curl -X POST https://{{domain}}/v2/video_generation \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "content": [
      { "type": "text", "text": "Noite chuvosa com neon na cidade, câmera avança lentamente enquanto a pessoa se vira para olhar para a lente" },
      { "type": "image_url", "image_url": { "url": "https://example.com/first_frame.png" }, "role": "first_frame" }
    ],
    "resolution": "2K",
    "duration": 5,
    "aigc_watermark": true
  }'
```

### B. Consulta Nativa de Tarefa

* **Caminho da Requisição**: `/v2/query/video_generation/{task_id}`

```bash
curl -X GET https://{{domain}}/v2/query/video_generation/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 4. Dicionário Completo de Parâmetros

| Parâmetro | Tipo | Obrigatório | Padrão | Descrição e Restrições |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Sim** | - | Modelo de vídeo; atualmente `MiniMax-H3` no canal V2 (consulte o nome real listado na plataforma). |
| `prompt` | `string` | Obrigatório (OpenAI) | - | Descrição em texto. Utilizado ao chamar pela rota compatível com OpenAI. |
| `images` / `image_urls` | `array` | Não | - | URLs de imagem ou `{url, role}`. Padrão: 1 → `first_frame`, 2 → quadros inicial/final, 3+ → `reference_image`. Funções: `first_frame`/`last_frame`/`reference_image` (`type` é equivalente). Até 9 imagens de referência. |
| `videos` | `array` | Não | - | URLs ou objetos de vídeo de referência; padrão `role=reference_video`, até 3 clipes, ~2–15s por clipe, duração total ≤15s. |
| `audios` | `array` | Não | - | Áudio de referência; padrão `role=reference_audio`, até 3 clipes; não pode ser usado como referência única. |
| `content` | `array` | Recomendado (Nativo) | - | Array multimodal; prevalece sobre campos planos se ambos estiverem presentes. Ideal para a rota nativa oficial da MiniMax. |
| `resolution` | `string` | **Sim*** | - | `768P` ou `2K`. |
| `duration` | `integer` | **Sim*** | - | Duração do vídeo em segundos; opções de `4` a `15`. |
| `ratio` | `string` | Condicional | - | Obrigatório e diferente de `adaptive` para texto para vídeo: `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`. Determinado pela imagem de entrada para imagem para vídeo (`adaptive`). Opcional para referência para vídeo, padrão `adaptive`. |
| `watermark` / `aigc_watermark` | `boolean` | Não | `false` | `true` com marca d'água / `false` sem marca d'água (ambos equivalentes). |
| `callback_url` | `string` | Não | - | URL de callback para status da tarefa. |

\* Passe `resolution` / `duration` explicitamente.

---

## 5. Exemplo de Resposta

* **Resposta do Envio da Tarefa**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Resposta da Consulta de Resultado (Concluída)**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/minimax_h3.mp4"
    }
  ]
}
```
