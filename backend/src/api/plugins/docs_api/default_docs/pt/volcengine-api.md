# Guia da API Nativa Volcengine Ark

Se o seu cliente já utiliza os caminhos de requisição do Volcengine Ark, basta apontar a Base URL para esta plataforma e usar sua Chave de API da plataforma — não é necessário reescrever os payloads para o formato OpenAI.

### 1. Chat Nativo e Responses (Chat & Responses)
* **Endpoint de Chat**: `/api/v3/chat/completions`
* **Endpoint Nativo Responses**: `/api/v3/responses`
* **Método da Solicitação**: `POST`

Suporta o Request Payload do Volcengine Ark. Para especificações de parâmetros, consulte a [Documentação Oficial do Volcengine Ark](https://www.volcengine.com/docs/82379/1298454). [API de Chat e Responses](https://www.volcengine.com/docs/82379/1298454)

### 2. Geração de Imagens Nativa (Image Generations)
* **Endpoint**: `/api/v3/images/generations`
* **Método da Solicitação**: `POST`

Dê preferência à edição rápida `doubao-seedream-5-0-flash-260915` ou à edição de precisão `doubao-seedream-5-0-pro-260628` (ambas suportam imagem única de alta precisão, decomposição em camadas `layer_decomposition` e canal alfa `background`). **Atenção: tanto Flash quanto Pro suportam apenas imagem única, não suportando geração em grupo nem `sequential_image_generation` (proibido configurar, pois gera erro)**; para geração em grupo, utilize `doubao-seedream-5-0-260128`. Os corpos de cenário estão no guia "Geração de Imagens Seedream". [API de Geração de Imagens](https://www.volcengine.com/docs/82379/1541523)

### 3. Tarefas Nativas de Geração de Vídeo (Video Studio)
* **Enviar Tarefa**: `/api/v3/contents/generations/tasks` (`POST`)
* **Consultar Status da Tarefa**: `/api/v3/contents/generations/tasks/{task_id}` (`GET`)
* **Cancelar/Excluir Tarefa**: `/api/v3/contents/generations/tasks/{task_id}` (`DELETE`)
* **Listar Histórico de Tarefas**: `/api/v3/contents/generations/tasks` (`GET`)

Dê preferência a `doubao-seedance-2-5`. `role` de `content`: `first_frame` / `last_frame` / `reference_image` / `reference_video` / `reference_audio`. [API de Geração de Vídeo](https://www.volcengine.com/docs/82379/1520757)

2.5: duração `4`–`30` ou `-1`; defina `omni_reference_task_type` (`auto`/`edit`/`extend`); `output_format` é `mp4`/`mov`. Edição exige `ratio=adaptive` e `duration=-1`; primeiro quadro/extensão exigem `ratio=adaptive`. Os corpos por cenário estão no artigo "Geração de Vídeo Seedance". Modelos 2.0 e anteriores estão ao final daquela página.

```json
{
  "model": "doubao-seedance-2-5",
  "content": [
    {"type": "text", "text": "O personagem da imagem de referência caminha por uma rua após a chuva"},
    {"type": "image_url", "image_url": {"url": "https://example.com/ref.png"}, "role": "reference_image"}
  ],
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```

### 4. Síntese de Voz e Geração de Áudio (TTS e Áudio)
* **Áudio Gen 1.5 (Síncrono)**: `/api/v3/contents/generations` (`POST`) — `doubao-seed-audio-1-5-261128` (Bearer); texto, ref. áudio/imagem/vídeo, separação de faixas (`separate_audio`), dublagem 30 idiomas (`dubbing_video`); cobrança/min por `usage.duration_ms` em 4 faixas (0 em falha).
* **TTS 3.0 (Fluxo JSONL)**: `/api/v3/text-to-speech/{voice_id}/streaming` (`POST`) — `doubao-seed-tts-3.0` (`X-Api-Key` / Bearer); voz 3.0 na rota, `instructions` e timestamps; cobrança por caracteres (Han=2, demais=1).
* **TTS 2.0 (SSE / Chunked)**: `/api/v3/tts/unidirectional/sse` · `/api/v3/tts/unidirectional` (`POST`) — auth `X-Api-Key`, modelo via `X-Api-Resource-Id` ou `model`; quadros JSON Base64.
* **Áudio Gen 1.0 (Síncrono)**: `/api/v3/tts/create` (`POST`) — `seed-audio-1.0` (`X-Api-Key` / Bearer); citar `references` em ordem como `@音频1`–`@音频3`, imagem excludente com áudio/voz; cobrança por `original_duration` s.

> [!TIP]
> Use `/v1/audio/speech` para áudio binário direto; exemplos `curl`, parâmetros e regras `@音频N` em **[Doubao Áudio e TTS]({{doc:volc-audio}})**.

### 5. API de Embeddings Multimodais (Multimodal Embeddings)
* **Endpoint**: `/api/v3/embeddings/multimodal` (`POST`)

Totalmente compatível com o Request Payload nativo do Volcengine Ark para extração de vetores de características multimodais de texto e imagem, com faturamento independente e de alta precisão para tokens de texto e tokens de imagem.

### 6. Tarefas Nativas de Geração 3D (3D Generation)
* **Enviar / Consultar / Cancelar**: os endpoints nativos `/api/v3/contents/generations/tasks` (`POST`) e `/api/v3/contents/generations/tasks/{task_id}` (`GET`/`DELETE`) roteiam automaticamente conforme o tipo do modelo; os endpoints compatíveis com OpenAI são `/v1/3d/generations` e `/v1/3d/generations/{task_id}`.
* **Modelos Suportados**: `doubao-seed3d-2-0-260328` (Imagem única para 3D), `hyper3d-gen2-260112` (Texto / Imagem para 3D), `hitem3d-2-0-251223` (Imagem / Multivista para 3D).
* **Parâmetros Principais**: `file_format` (`glb` / `obj` / `usd` / `usdz`), `subdivision_level` (`low` / `medium` / `high`), `seed`, `callback_url`; o arquivo gerado é retornado em `content.file_url` e faturado via `usage.completion_tokens`.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "content": [
    {"type": "image_url", "image_url": {"url": "https://example.com/object.png"}}
  ],
  "subdivision_level": "medium",
  "file_format": "glb"
}
```

> [!TIP]
> Consulte a especificação OpenAI em **[Geração 3D]({{doc:3d}})** e os exemplos e dicionário completo de Seed3D / Hyper3D / Hitem3D em **[3D Volcengine]({{doc:volc-3d}})**.
