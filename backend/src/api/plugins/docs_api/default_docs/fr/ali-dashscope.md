# Guide de l’API native Alibaba Bailian (DashScope)

Chemins compatibles Alibaba Bailian. Pour des exemples compatibles OpenAI, consultez **`wan-image` (Génération d’images Qwen)**, **`wan-video` (Génération de vidéos Wan)** et **`happywan-video` (Vidéo HappyWan)** ; cette page ne liste que les chemins natifs et d’autres capacités. [API de génération d’images](https://help.aliyun.com/zh/model-studio/developer-reference/text-to-image-api-reference) | [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference) | [Wan 3.0 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference)

### 1. Chemins natifs Image / Vidéo
| Capacité | Chemin |
| :--- | :--- |
| Soumission d’image | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Soumission de vidéo | `POST /api/v1/services/aigc/video-generation/video-synthesis` (`happywan` / `happywan-prime` / `wan3.0-video`) |
| Consultation de tâche | `GET /api/v1/tasks/{task_id}` |
| TTS / Audio Gen | `POST /api/v1/services/audio/tts/SpeechSynthesizer` (`qwen-audio-3.1-tts-flash` / `plus` / `next`) |

> Exemples `curl` complets, paramètres et catalogue de voix Qwen : voir **[Audio & TTS Qwen]({{doc:qwen-audio}})**.

Les tâches asynchrones nécessitent l’en-tête `X-DashScope-Async: enable`. Lorsque le corps de requête contient `input`/`parameters`, la passerelle le transmet tel quel.

### 2. Vectorisation de texte (Embeddings) et Rerank
* **Embeddings** : `/compatible-mode/v1/embeddings` (`POST`), par ex. `text-embedding-v4`
* **Réordonnancement (Rerank)** :
  * Chemin compatible : `/compatible-api/v1/reranks` (par ex. qwen3-rerank)
  * Chemin natif : `/api/v1/services/rerank/text-rerank/text-rerank` (par ex. gte-rerank-v2)
