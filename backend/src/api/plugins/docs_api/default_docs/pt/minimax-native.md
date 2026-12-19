# Guia da API Nativa de Vídeo MiniMax

Se o seu cliente já utiliza os payloads oficiais de requisição de vídeo da MiniMax, basta apontar a Base URL para esta plataforma e continuar usando os endpoints e campos nativos da MiniMax. [API de Geração de Vídeo](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

### 1. Enviar Tarefa de Vídeo
* **Caminho**: `/v2/video_generation`
* **Método da Solicitação**: `POST`

Suporta o array multimodal oficial `content`, bem como `resolution`, `ratio`, `duration`, `callback_url`, `aigc_watermark` e outros campos nativos.

### 2. Consultar Status da Tarefa
* **Caminho**: `/v2/query/video_generation/{task_id}`
* **Método**: `GET`

### 3. Notas de Compatibilidade
* Se você utiliza o OpenAI SDK, continue usando `/v1/video/generations`
* Se você já integrou o SDK oficial ou o corpo de requisição da MiniMax, utilize `/v2/video_generation` diretamente
* Ambos os pontos de entrada compartilham as mesmas permissões de modelo, roteamento de canais, faturamento e logs