# 오픈 엔드포인트 일람

본 기본 API 키를 사용하여 다음 엔드포인트를 호출할 수 있습니다:

### 1. OpenAI 프로토콜 라우트
| 엔드포인트 이름 | 경로 (Path) | 요청 방식 | 프로토콜 유형 |
| :--- | :--- | :--- | :--- |
| OpenAI 채팅 대화 | `/v1/chat/completions` | `POST` | OpenAI 호환 |
| Responses | `/v1/responses` | `POST` | OpenAI 호환 |
| 임베딩 (Embeddings) | `/v1/embeddings` | `POST` | OpenAI 호환 |
| 이미지 생성 (Text2Image) | `/v1/images/generations` | `POST` | OpenAI 호환 |
| 이미지 편집 (Image Edit) | `/v1/images/edits` | `POST` | OpenAI 호환 |
| 비동기 동영상 작업 제출 | `/v1/video/generations` | `POST` | OpenAI 호환 |
| 비동기 동영상 작업 상태 조회 | `/v1/video/generations/{task_id}` | `GET` | OpenAI 호환 |
| 비동기 동영상 작업 취소 | `/v1/video/generations/{task_id}` | `DELETE` | OpenAI 호환 |
| 비동기 3D 작업 제출 | `/v1/3d/generations` | `POST` | OpenAI 호환 |
| 비동기 3D 작업 상태 조회 | `/v1/3d/generations/{task_id}` | `GET` | OpenAI 호환 |
| 비동기 3D 작업 취소 | `/v1/3d/generations/{task_id}` | `DELETE` | OpenAI 호환 |
| 텍스트 음성 합성 (Text-to-Speech) | `/v1/audio/speech` | `POST` | OpenAI 호환 |
| 토큰 사용 가능 한도 조회 | `/v1/balance` | `GET` | 계정 정보 |
| Current Token Logs | `/v1/logs` | `GET` | Basic API |
| 사용 가능한 모델 목록 | `/v1/models` | `GET` | 계정 정보 |

### 2. Volcengine Ark (Volcengine) 라우트
| 엔드포인트 이름 | 경로 (Path) | 요청 방식 | 프로토콜 유형 |
| :--- | :--- | :--- | :--- |
| 채팅 대화 (OpenAI 호환) | `/api/v3/chat/completions` | `POST` | Volcengine Ark |
| 네이티브 응답 (Responses) | `/api/v3/responses` | `POST` | Volcengine Ark |
| 멀티모달 임베딩 (Multimodal Embeddings) | `/api/v3/embeddings/multimodal` | `POST` | Volcengine Ark |
| 이미지 생성 (Generations) | `/api/v3/images/generations` | `POST` | Volcengine Ark |
| 오디오 생성 1.5 (Seed Audio 1.5 동기) | `/api/v3/contents/generations` | `POST` | Volcengine Ark |
| 비동기 동영상 / 3D 작업 제출 | `/api/v3/contents/generations/tasks` | `POST` | Volcengine Ark |
| 비동기 동영상 / 3D 작업 조회 | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | Volcengine Ark |
| 비동기 동영상 / 3D 작업 취소 | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | Volcengine Ark |
| 음성 합성 3.0 (JSONL 스트림) | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | Volcengine Ark |
| 음성 합성 (SSE 텍스트 스트림) | `/api/v3/tts/unidirectional/sse` | `POST` | Volcengine Ark |
| 음성 합성 (Chunked 바이너리) | `/api/v3/tts/unidirectional` | `POST` | Volcengine Ark |
| 오디오 생성 (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | Volcengine Ark |
| 동영상 화질 향상 (표준/프로) | `/api/v1/tools/enhance-video` | `POST` | Volcengine MediaKit |
| 동영상 화질 향상 (고속 버전) | `/api/v1/tools/enhance-video-fast` | `POST` | Volcengine MediaKit |
| 동영상 화질 향상 (대형 모델 버전) | `/api/v1/tools/enhance-video-generative` | `POST` | Volcengine MediaKit |
| 동영상 자막 제거 | `/api/v1/tools/erase-video-subtitle` | `POST` | Volcengine MediaKit |
| 미디어 작업 상태 조회 | `/api/v1/tasks/{task_id}` | `GET` | Volcengine MediaKit |

### 3. 기타 제공업체 네이티브 라우트
| 제공업체 | 엔드포인트 이름 | 경로 (Path) | 요청 방식 |
| :--- | :--- | :--- | :--- |
| Alibaba Bailian | Wan 동영상 생성 (제출) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| Alibaba Bailian | Wan 이미지 생성 (제출) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| Alibaba Bailian | 비동기 작업 조회 (범용) | `/api/v1/tasks/{task_id}` | `GET` |
| Alibaba Bailian | 텍스트 임베딩 | `/compatible-mode/v1/embeddings` | `POST` |
| Alibaba Bailian | 문서 재정렬 (Rerank) | `/compatible-api/v1/reranks` | `POST` |
| Alibaba Bailian | 음성 합성 / 오디오 생성 (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| Kling AI | 텍스트 투 비디오 (공식 네이티브) | `/text-to-video/{model_id}` | `POST` |
| Kling AI | 이미지 투 비디오 (공식 네이티브) | `/image-to-video/{model_id}` | `POST` |
| Kling AI | Omni 동영상 (공식 네이티브) | `/omni-video/{model_id}` | `POST` |
| Kling AI | 시안에서 본편 변환 (공식 네이티브) | `/draft-to-video/{model_id}` | `POST` |
| Kling AI | 작업 상태 조회 (공식 네이티브) | `/tasks` | `GET` |
| Google | Gemini 콘텐츠 생성 (공식 네이티브) | `/v1/models/{model}:generateContent` | `POST` |
| Google | Gemini 스트리밍 생성 (공식 네이티브) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini 콘텐츠 생성 (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | Gemini 스트리밍 생성 (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini Interactions (공식 네이티브) | `/v1/interactions` | `POST` |
| Google | Gemini Interactions (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | Claude 네이티브 메시지 | `/v1/messages` | `POST` |
| MiniMax | Anthropic 호환 Messages | `/anthropic/v1/messages` | `POST` |
| Vidu | 텍스트 투 비디오 (공식 네이티브) | `/ent/v2/text2video` | `POST` |
| Vidu | 이미지 투 비디오 (공식 네이티브) | `/ent/v2/img2video` | `POST` |
| Vidu | 시작/종료 프레임 동영상 (공식 네이티브) | `/ent/v2/start-end2video` | `POST` |
| Vidu | 참조 동영상 생성 (공식 네이티브) | `/ent/v2/reference2video` | `POST` |
| Vidu | 작업 상태 조회 (공식 네이티브) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | 비디오 생성 (공식 네이티브) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | 작업 상태 조회 (공식 네이티브) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | 비디오 생성 (Ark 호환) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | 작업 상태 조회 (Ark 호환) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |