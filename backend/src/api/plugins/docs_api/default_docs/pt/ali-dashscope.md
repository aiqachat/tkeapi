# Guia da API Nativa do Alibaba Bailian (DashScope)

Caminhos compatíveis com Alibaba Bailian. Para exemplos **compatíveis com OpenAI**, consulte os artigos **`wan-image` (geração de imagem Qwen)**, **`wan-video` (geração de vídeo Wan)** e **`happywan-video` (vídeo HappyWan)**; esta página lista apenas caminhos nativos e outros recursos. [API de Geração de Imagem](https://help.aliyun.com/zh/model-studio/developer-reference/text-to-image-api-reference) | [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference) | [Wan 3.0 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference)

### 1. Caminhos Nativos de Imagem / Vídeo
| Capacidade | Caminho |
| :--- | :--- |
| Envio de imagem | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Envio de vídeo | `POST /api/v1/services/aigc/video-generation/video-synthesis` (`happywan` / `happywan-prime` / `wan3.0-video`) |
| Consulta de tarefa | `GET /api/v1/tasks/{task_id}` |
| TTS / Áudio Gen | `POST /api/v1/services/audio/tts/SpeechSynthesizer` (`qwen-audio-3.1-tts-flash` / `plus` / `next`) |

> Exemplos `curl` completos, tabela de parâmetros e catálogo de vozes Qwen em **[Áudio e TTS Qwen]({{doc:qwen-audio}})**.

Tarefas assíncronas exigem o cabeçalho `X-DashScope-Async: enable`. Corpos com `input`/`parameters` são encaminhados integralmente pelo gateway.

### 2. Embeddings de Texto e Rerank
* **Embeddings**: `/compatible-mode/v1/embeddings` (`POST`), por exemplo `text-embedding-v4`
* **Rerank**:
  * Caminho compatível: `/compatible-api/v1/reranks` (ex.: qwen3-rerank)
  * Caminho nativo: `/api/v1/services/rerank/text-rerank/text-rerank` (ex.: gte-rerank-v2)
