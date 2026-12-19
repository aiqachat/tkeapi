# Alibaba Bailian (DashScope) 네이티브 API 안내

Alibaba Bailian 호환 경로입니다. OpenAI 호환 예시는 **`wan-image`(Qwen 이미지 생성)**, **`wan-video`(WAN 동영상 생성)**, **`happywan-video`(HappyWan 동영상 생성)** 문서를 참고하세요. 여기서는 네이티브 경로와 기타 기능만 나열합니다. [이미지 생성 API](https://help.aliyun.com/zh/model-studio/developer-reference/text-to-image-api-reference) | [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference) | [Wan 3.0 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference)

### 1. 이미지 / 동영상 네이티브 경로
| 기능 | 경로 |
| :--- | :--- |
| 이미지 제출 | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| 동영상 제출 | `POST /api/v1/services/aigc/video-generation/video-synthesis` (`happywan` / `happywan-prime` / `wan3.0-video`) |
| 작업 조회 | `GET /api/v1/tasks/{task_id}` |
| 음성 합성 / 오디오 생성 | `POST /api/v1/services/audio/tts/SpeechSynthesizer` (`qwen-audio-3.1-tts-flash` / `plus` / `next`) |

> 음성 합성 및 오디오 생성의 전체 `curl` 예제, 파라미터 표, 음색 카탈로그는 **[Qwen 음성 합성 및 오디오]({{doc:qwen-audio}})** 참고.

비동기 작업에는 요청 헤더 `X-DashScope-Async: enable`이 필요합니다. 요청 본문에 `input`/`parameters`가 포함된 경우 게이트웨이가 원본 그대로 전달합니다.

### 2. 텍스트 임베딩 (Embeddings) 및 Rerank
* **임베딩**: `/compatible-mode/v1/embeddings` (`POST`), 예: `text-embedding-v4`
* **재정렬 (Rerank)**:
  * 호환 경로: `/compatible-api/v1/reranks` (예: qwen3-rerank)
  * 네이티브 경로: `/api/v1/services/rerank/text-rerank/text-rerank` (예: gte-rerank-v2)
