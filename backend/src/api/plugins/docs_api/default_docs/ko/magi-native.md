# MAGI-2 공식 네이티브 및 Ark 호환 프로토콜

Sand.ai 공식 API 또는 Ark SDK 클라이언트는 Base URL과 API 키만 교체하여 그대로 호출할 수 있습니다. [Sand.ai 공식 문서](https://platform.sand.ai/docs/get-started)

### 1. 공식 엔드포인트
* **Sand.ai 네이티브 제출**: `POST /v2/generations`
* **Sand.ai 네이티브 조회**: `GET /v2/generations/{id}`
* **Sand.ai Ark 호환 제출**: `POST /compatible/ark/api/v3/contents/generations/tasks`
* **Sand.ai Ark 호환 조회**: `GET /compatible/ark/api/v3/contents/generations/tasks/{id}`
* **인증 헤더**: `Authorization: Bearer sk-your_token_here`

### 2. 상태 값 및 제약
* **네이티브 (`/v2/generations/{id}`)**: `queued`, `processing`, `succeeded` (`output.videoUrl`), `failed`, `canceled`.
* **Ark 호환 (`/compatible/ark/.../{id}`)**: `queued`, `running`, `succeeded` (`content.video_url`), `failed`, `cancelled`, `expired`.
* **주요 제약**: `1080p` 고정(등가 픽셀 면적 ≈ `1920×1080` 기준 환산), `4`–`30`초 정수 또는 `-1` 자동 선택, `adaptive` 비율 지원, 오디오 기본 활성화, `safetyIdentifier` / `safety_identifier` 조회 시 원문 반환, 공개 `https://` URL 필수, `watermark` 등 비호환 필드 전송 불가.

### 3. 호출 예시

#### A. Sand.ai 네이티브 멀티모달 참조 (`POST /v2/generations`)
```bash
curl -X POST https://{{domain}}/v2/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "parts": [
      { "type": "text", "text": "붉은 비단옷을 입은 무용수가 등불이 켜진 돌골목에서 고금 선율에 맞춰 춤을 춘다" },
      { "type": "reference_image", "image": { "url": "https://example.com/dancer.png" } },
      { "type": "reference_audio", "audio": { "url": "https://example.com/guqin.mp3" } }
    ],
    "duration": 6,
    "aspectRatio": "16:9",
    "resolution": "1080p",
    "generateAudio": true
  }'
```

#### B. Sand.ai Ark 호환 첫·마지막 프레임 (`POST /compatible/ark/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/compatible/ark/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "content": [
      { "type": "text", "text": "아침 안개가 걷히며 카메라가 햇살 가득한 호수로 부드럽게 이동한다" },
      { "type": "image_url", "image_url": { "url": "https://example.com/start.png" }, "role": "first_frame" },
      { "type": "image_url", "image_url": { "url": "https://example.com/end.png" }, "role": "last_frame" }
    ],
    "duration": 5,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

> [!TIP]
> Ark 공식 SDK 사용 시 `base_url`을 `https://{{domain}}/compatible/ark/api/v3`로 설정하고, `GET /v2/generations/{id}` 또는 `/compatible/ark/api/v3/contents/generations/tasks/{id}`로 폴링하세요. 전체 파라미터는 **[MAGI-2 비디오 생성]({{doc:magi-video}})** 을 참고하세요.
