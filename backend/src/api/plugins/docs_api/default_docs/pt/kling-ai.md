# Guia do Protocolo Nativo Kling AI

Caminhos do protocolo nativo oficial do Kling. Chame usando sua chave de API desta plataforma. [API de Geração de Imagem](https://klingai.com/document-api/apiReference/model/OmniImage) | [API de Geração de Vídeo](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. Endpoints de Modelos de Vídeo (Nativo Oficial)
* **Texto para Vídeo**: `/text-to-video/{model_id}` (`POST`)
* **Imagem para Vídeo**: `/image-to-video/{model_id}` (`POST`)
* **Vídeo Omni por Referência**: `/omni-video/{model_id}` (`POST`)
* **Rascunho para Vídeo Final**: `/draft-to-video/{model_id}` (`POST`)
* **Consulta de Status de Tarefa**: `/tasks?task_ids={task_id}` (`GET`)

*Nota: O endpoint de consulta suporta consultar o status de uma única tarefa ou em lote através do parâmetro de consulta na URL `task_ids`.*

### 2. Exemplos nativos Kling 4.5 (`kling-4.5`)
Suporta texto para vídeo, quadro inicial/final e conversão de rascunho (`1080p` final, rascunho `480p` sem parâmetro `draft`, `4`–`45`s, proporções `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`; sem imagens/vídeos/áudio de referência). Veja OpenAI em [Geração de Vídeo Kling]({{doc:kling-video}}).

* **Texto para Vídeo** (`POST /text-to-video/kling-4.5`; `resolution: "480p"` gera rascunho):
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **Imagem para Vídeo / Quadros Inicial e Final** (`POST /image-to-video/kling-4.5`; `prompt` em `contents`, sem `aspect_ratio`):
```bash
curl -X POST https://{{domain}}/image-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      { "type": "prompt", "text": "A person walks naturally into a garden with soft light" },
      { "type": "first_frame", "url": "https://example.com/first.png" },
      { "type": "last_frame", "url": "https://example.com/last.png" }
    ],
    "settings": { "duration": 5, "resolution": "1080p" }
  }'
```

* **Rascunho para Vídeo Final (`1080p`)** (`POST /draft-to-video/kling-4.5`; `draft_id` obtido de `/tasks` `data[0].outputs[0].id` ou `id` da tarefa):
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **Consulta de Status** (`GET /tasks?task_ids={task_id}`, retorna formato Kling `code: 0`, `data[0].outputs[]`, `usage.output_duration`):
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. Endpoints de Modelos de Imagem
* **Texto/Imagem para Imagem Padrão**: `/v1/images/generations` (`POST`)
* **Múltiplas Imagens para Imagem**: `/v1/images/multi-image2image` (`POST`)
* **Geração de Imagem Omni**: `/v1/images/omni-image` (`POST`)
* **Consulta de Status de Tarefa**: `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. Referências da Documentação Oficial do Kling
Para esquemas detalhados do payload de solicitação (como controle de câmera `camera_control`, controle de proporção `aspect_ratio`, imagens de quadro inicial/final, etc.), consulte as especificações oficiais. Acesse os documentos oficiais aqui:
* [Especificação Kling 4.5 Texto para Vídeo](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [Especificação Kling 4.5 Imagem para Vídeo](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [Especificação Kling 4.5 Rascunho para Vídeo](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [Especificação Oficial Kling OmniVideo](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [Especificação Oficial Kling OmniImage](https://klingai.com/document-api/apiReference/model/OmniImage)