# API de Aprimoramento e Processamento de Mídia Volcengine MediaKit

Esta plataforma integra profundamente o serviço de processamento Volcengine AI MediaKit, oferecendo algoritmos avançados de edição de mídia, como aprimoramento de qualidade de vídeo, interpolação inteligente de quadros, restauração de detalhes e remoção inteligente de legendas. Como o processamento de aprimoramento de vídeo demanda bastante tempo, todas as tarefas utilizam um mecanismo de computação assíncrona.

### Documentação Oficial
Consulte a documentação oficial da Volcengine para detalhes de parâmetros e capacidades:
* [Documentação Oficial AI MediaKit](https://docs.volcengine.com/docs/6448/2279230?lang=en)

### 1. Visão Geral dos Endpoints de Mídia Disponíveis
* **Aprimoramento de Qualidade de Vídeo (Edição Padrão/Profissional)**: `/api/v1/tools/enhance-video` (`POST`)
* **Aprimoramento de Qualidade de Vídeo (Edição Rápida)**: `/api/v1/tools/enhance-video-fast` (`POST`)
* **Aprimoramento de Qualidade de Vídeo (Edição Modelo Generativo Grande)**: `/api/v1/tools/enhance-video-generative` (`POST`)
* **Remoção de Legendas em Vídeo**: `/api/v1/tools/erase-video-subtitle` (`POST`)
* **Consulta de Status de Tarefa (Geral)**: `/api/v1/tasks/{task_id}` (`GET`)

### 2. Exemplo de Envio de Tarefa de Aprimoramento de Vídeo
* **Caminho**: `/api/v1/tools/enhance-video`
* **Método da Solicitação**: `POST`

#### Formato do Payload da Requisição
```json
{
  "model": "vve-sd",
  "video_url": "https://example.com/assets/input_video.mp4",
  "mode": "standard",
  "scene": "aigc",
  "resolution": "1080p",
  "fps": 60
}
```
* `model`: Nome do modelo predefinido para aprimoramento de mídia. Por exemplo: `vve-sd` (Aprimoramento de Vídeo Edição Padrão), `vve-pf` (Edição Profissional), `vve-ft` (Edição Rápida), `vve-gt` (Aprimoramento por Modelo Grande), `vvs-er` (Remoção de Legendas), `vvs-ep` (Remoção Fina de Legendas)
* `video_url`: Endereço de rede do vídeo original a ser processado (deve ser um link direto acessível publicamente)
* `resolution`: Super-resolução de destino; opções: `720p`, `1080p`, `2k`, `4k`
* `fps`: Taxa de quadros de destino (suporta interpolação de quadros até 60 fps)

#### Resposta do Envio
```json
{
  "task_id": "vve_task_1729495831000",
  "status": "pending"
}
```

### 3. Consultar (Polling) Resultados da Tarefa de Vídeo
* **Caminho**: `/api/v1/tasks/vve_task_1729495831000`
* **Método**: `GET`

#### Exemplo de Resposta
```json
{
  "task_id": "vve_task_1729495831000",
  "status": "success",
  "result": {
    "video_url": "https://example.com/output/enhanced_video.mp4",
    "duration": 15.5,
    "resolution": "1920x1080",
    "fps": 60
  }
}
```

### 4. Mecanismo de Faturamento e Dedução de Mídia
As tarefas de mídia do Volcengine MediaKit pertencem à categoria "Vídeo" e adotam o modelo de "cobrança por duração (CNY/segundo)". As regras de dedução são determinadas pela regra de cobrança "Volcengine MediaKit Official Video Super-Resolution Billing" configurada no sistema, com precificação escalonada conforme a **resolução de destino** e a **taxa de quadros de destino**. Somente quando a tarefa assíncrona for executada com sucesso (`status = "success"`), o gateway concluirá a liquidação e a dedução exata da cota com base na duração real do vídeo processado (`duration`).