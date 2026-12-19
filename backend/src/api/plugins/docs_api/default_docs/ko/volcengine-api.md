# Volcengine Ark 네이티브 API 안내

클라이언트가 이미 Volcengine Ark 요청 경로를 사용하고 있다면, Base URL을 본 플랫폼으로 지정하고 본 플랫폼의 API 키를 사용하기만 하면 되며 OpenAI 형식으로 재작성할 필요가 없습니다.

### 1. 네이티브 채팅 및 응답 (Chat & Responses)
* **채팅 엔드포인트**: `/api/v3/chat/completions`
* **네이티브 응답 엔드포인트**: `/api/v3/responses`
* **요청 메서드**: `POST`

Volcengine Ark Request Payload를 지원합니다. 매개변수 사양은 [Volcengine Ark 공식 문서](https://www.volcengine.com/docs/82379/1298454)를 참조하세요. [채팅 및 응답 API](https://www.volcengine.com/docs/82379/1298454)

### 2. 네이티브 이미지 생성 API (Image Generations)
* **엔드포인트**: `/api/v3/images/generations`
* **요청 메서드**: `POST`

초고속 버전 `doubao-seedream-5-0-flash-260915` 또는 고정밀 버전 `doubao-seedream-5-0-pro-260628` 사용을 권장합니다(모두 단일 이미지 고정밀 생성, 레이어 분해 `layer_decomposition`, 투명 채널 `background` 지원). **주의: Flash와 Pro 모두 단일 이미지만 지원하며, 그룹 이미지 및 `sequential_image_generation`은 지원하지 않습니다(설정 엄격 금지, 설정 시 오류 발생)**. 그룹 이미지가 필요한 경우 `doubao-seedream-5-0-260128`을 사용하세요. 시나리오별 Body는 「doubao-seedream 이미지 생성」 문서를 참조하세요. [이미지 생성 API](https://www.volcengine.com/docs/82379/1541523)

### 3. 네이티브 비디오 생성 작업 (Video Studio)
* **작업 제출**: `/api/v3/contents/generations/tasks` (`POST`)
* **작업 상태 조회**: `/api/v3/contents/generations/tasks/{task_id}` (`GET`)
* **작업 취소/삭제**: `/api/v3/contents/generations/tasks/{task_id}` (`DELETE`)
* **작업 이력 목록 조회**: `/api/v3/contents/generations/tasks` (`GET`)

`doubao-seedance-2-5` 사용을 권장합니다. `content`의 `role`: `first_frame` / `last_frame` / `reference_image` / `reference_video` / `reference_audio`. [비디오 생성 API](https://www.volcengine.com/docs/82379/1520757)

2.5: 길이 `4`–`30` 또는 `-1`, 전 모달리티는 `omni_reference_task_type`(`auto`/`edit`/`extend`) 사용, `output_format`은 `mp4`/`mov`입니다. 편집은 `ratio=adaptive` 및 `duration=-1`이 필수이며, 첫 프레임/연장은 `ratio=adaptive`가 필수입니다. 각 시나리오별 Body는 「Seedance 비디오 생성」을 참조하세요. 2.0 등 구형 모델은 해당 문서 말미를 확인하세요.

```json
{
  "model": "doubao-seedance-2-5",
  "content": [
    {"type": "text", "text": "참조 이미지의 캐릭터가 비 온 뒤의 거리를 걷는다"},
    {"type": "image_url", "image_url": {"url": "https://example.com/ref.png"}, "role": "reference_image"}
  ],
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```

### 4. 음성 합성 및 오디오 생성 (TTS & Audio)
* **오디오 생성 1.5 (동기)**: `/api/v3/contents/generations` (`POST`) — `doubao-seed-audio-1-5-261128` (Bearer); 텍스트 생성, 오디오/이미지/비디오 참조, 트랙 분리(`separate_audio`), 30개 언어 더빙(`dubbing_video`); `usage.duration_ms` 기준 4단계/분 과금(실패 무료).
* **TTS 3.0 (JSONL 스트림)**: `/api/v3/text-to-speech/{voice_id}/streaming` (`POST`) — `doubao-seed-tts-3.0` (`X-Api-Key` / Bearer); 경로에 3.0 음색 지정, `instructions`·타임스탬프 지원, 문자 과금(한자=2, 기타=1).
* **TTS 2.0 (SSE / Chunked)**: `/api/v3/tts/unidirectional/sse` · `/api/v3/tts/unidirectional` (`POST`) — `X-Api-Key` 인증, `X-Api-Resource-Id` 또는 `model` 지정, Base64 JSON 프레임 반환.
* **오디오 생성 1.0 (동기)**: `/api/v3/tts/create` (`POST`) — `seed-audio-1.0` (`X-Api-Key` / Bearer); `references` 음색/오디오는 `text_prompt`에 `@音频1`–`@音频3` 순서 참조 필수, 이미지·오디오 배타, `original_duration` 초 과금.

> [!TIP]
> 바이너리 오디오 직접 수신은 `/v1/audio/speech`; 전체 `curl` 예제, 파라미터표 및 `@音频N` 규칙은 **[Doubao 음성 및 오디오]({{doc:volc-audio}})** 참고.

### 5. 멀티모달 임베딩 API (Multimodal Embeddings)
* **엔드포인트**: `/api/v3/embeddings/multimodal` (`POST`)

Volcengine Ark 네이티브 Request Payload와 호환되며 이미지·텍스트 멀티모달 특징 벡터 추출을 지원합니다. 게이트웨이는 멀티모달 토큰 분포(텍스트 토큰과 이미지 토큰)에 대해 고정밀 독립 과금을 수행합니다.

### 6. 네이티브 3D 생성 작업 (3D Generation)
* **제출 / 조회 / 취소**: 네이티브 엔드포인트 `/api/v3/contents/generations/tasks` (`POST`) 및 `/api/v3/contents/generations/tasks/{task_id}` (`GET`/`DELETE`)는 모델 유형에 따라 자동 라우팅되며, OpenAI 호환 경로는 `/v1/3d/generations` 및 `/v1/3d/generations/{task_id}`입니다.
* **지원 모델**: `doubao-seed3d-2-0-260328`(단일 이미지→3D), `hyper3d-gen2-260112`(텍스트/이미지→3D), `hitem3d-2-0-251223`(이미지/멀티뷰→3D).
* **주요 파라미터**: `file_format`(`glb` / `obj` / `usd` / `usdz`), `subdivision_level`(`low` / `medium` / `high`), `seed`, `callback_url`; 결과 파일은 `content.file_url`로 반환되며 `usage.completion_tokens` 기준으로 과금됩니다.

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
> OpenAI 호환 프로토콜 명세는 **[3D 생성]({{doc:3d}})**, Seed3D / Hyper3D / Hitem3D 예제 및 전체 파라미터 사전은 **[Volcengine 3D 생성]({{doc:volc-3d}})** 문서를 참고하세요.
