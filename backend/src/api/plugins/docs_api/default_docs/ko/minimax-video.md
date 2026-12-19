# MiniMax 비디오 생성

OpenAI 호환: `POST /v1/video/generations`. 네이티브 경로: `/v2/video_generation`. [비디오 생성 API](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

MiniMax H3는 텍스트 기반 비디오 생성(T2V), 시작·종료 프레임 이미지 기반 비디오 생성(I2V), 그리고 이미지/비디오/오디오 멀티모달 참조 기반 비디오 생성을 지원합니다. 현재 두 가지 호출 방식을 지원합니다:

- OpenAI 호환: `POST /v1/video/generations`로 제출, `GET /v1/video/generations/{task_id}`로 폴링
- MiniMax 공식 네이티브: `POST /v2/video_generation`으로 제출, `GET /v2/query/video_generation/{task_id}`로 폴링

> **모드 상호 배타성**: 시작·종료 프레임 생성(`first_frame`/`last_frame`)과 참조 생성(`reference_image`/`reference_video`/`reference_audio`)은 함께 사용할 수 없습니다.

---

## 1. OpenAI 호환 연동 (POST)

* **HTTP Method**: `POST`
* **요청 경로**: `https://{{domain}}/v1/video/generations`
* **인증 헤더**: `Authorization: Bearer sk-your_token`

### A. 텍스트 기반 비디오 생성

텍스트 기반 생성 시 `ratio`는 필수이며 `adaptive`를 사용할 수 없습니다.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "장대한 스페이스 오페라 예고편: 여함장이 관측창 앞에 홀로 서 있고, 함대가 워프해 떠나며 함교가 흔들리는 가운데 그녀만 남겨진다",
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. 이미지 기반 비디오 생성 (첫 프레임 / 시작·종료 프레임)

이미지 1장은 기본 첫 프레임, 2장은 기본 첫 프레임+마지막 프레임으로 처리됩니다. `role`을 명시적으로 지정할 수도 있습니다.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "카메라가 배경 인물 쪽으로 다가가고, 라멘 그릇의 김이 더 진하게 피어오르며 움직임이 자연스럽고 매끄럽다",
    "images": [
      "https://example.com/first_frame.png",
      "https://example.com/last_frame.png"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

명시적 역할 지정 예시:

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "인물이 천천히 뒤돌아 미소 짓고, 카메라가 부드럽게 줌인된다",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "resolution": "768P",
    "duration": 6
  }'
```

### C. 다중 이미지 참조 비디오 생성

`role: "reference_image"`를 사용합니다(`type` 필드도 동일하게 사용 가능). 참조 생성 모드에서는 시작·종료 프레임을 함께 전달할 수 없습니다.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "이미지 1의 캐릭터 외형과 이미지 2의 카페 배경을 참조하여 부드러운 지브 크레인 샷으로 캐릭터가 커피를 들고 자리에 앉는다",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/cafe.png", "role": "reference_image" }
    ],
    "resolution": "2K",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. 이미지 + 비디오 + 오디오 멀티모달 참조 생성

최소 1장의 참조 이미지 또는 1개의 참조 비디오가 필요하며, 오디오만 단독으로 전달할 수는 없습니다.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "prompt": "캐릭터가 말한다: 바람을 따라 흐르며 현재를 살아가라. 음색은 참조 오디오를 따르고 동작은 참조 비디오를 따른다",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": [
      "https://example.com/motion_ref.mp4"
    ],
    "audios": [
      "https://example.com/voice_ref.mp3"
    ],
    "resolution": "2K",
    "duration": 5
  }'
```

---

## 2. OpenAI 호환 폴링 결과 (GET)

* **요청 경로**: `/v1/video/generations/{task_id}` 또는 `/v1/tasks/{task_id}`

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. MiniMax 공식 네이티브 라우트 예시

네이티브 라우트는 이미 MiniMax 공식 SDK / 요청 페이로드로 연동된 클라이언트에 적합하며, OpenAI 호환 형식으로 다시 작성할 필요 없이 Base URL과 인증 정보만 교체하면 됩니다.

### A. 네이티브 작업 제출

* **요청 경로**: `/v2/video_generation`

```bash
curl -X POST https://{{domain}}/v2/video_generation \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MiniMax-H3",
    "content": [
      { "type": "text", "text": "네온사인이 빛나는 비 오는 밤 도시, 카메라가 천천히 줌인하며 인물이 돌아서서 카메라를 바라본다" },
      { "type": "image_url", "image_url": { "url": "https://example.com/first_frame.png" }, "role": "first_frame" }
    ],
    "resolution": "2K",
    "duration": 5,
    "aigc_watermark": true
  }'
```

### B. 네이티브 작업 조회

* **요청 경로**: `/v2/query/video_generation/{task_id}`

```bash
curl -X GET https://{{domain}}/v2/query/video_generation/video_task_minimax_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 4. 전체 매개변수 사전

| 매개변수명 | 타입 | 필수 | 기본값 | 설명 및 제한 사항 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **예** | - | 비디오 모델명. V2 채널은 현재 `MiniMax-H3`입니다(플랫폼에 실제 등록된 모델명 기준). |
| `prompt` | `string` | OpenAI 호환 시 필수 | - | 텍스트 설명. OpenAI 호환 경로로 호출할 때 사용합니다. |
| `images` / `image_urls` | `array` | 아니오 | - | 이미지 URL 또는 `{url, role}`. 기본값: 1장→`first_frame`, 2장→시작·종료 프레임, 3장 이상→`reference_image`. 역할은 `first_frame`/`last_frame`/`reference_image` 사용 가능(`type`과 동일). 참조 이미지는 최대 9장입니다. |
| `videos` | `array` | 아니오 | - | 참조 비디오 URL 또는 객체. 기본값 `role=reference_video`, 최대 3개 클립, 클립당 약 2–15초, 총 길이 ≤15초입니다. |
| `audios` | `array` | 아니오 | - | 참조 오디오. 기본값 `role=reference_audio`, 최대 3개 클립. 단독으로 유일한 참조로 사용할 수 없습니다. |
| `content` | `array` | 네이티브 라우트 권장 | - | 멀티모달 배열. 플랫 필드와 함께 전달 시 `content`가 우선 적용됩니다. MiniMax 공식 네이티브 라우트에 적합합니다. |
| `resolution` | `string` | **예*** | - | `768P` 또는 `2K`. |
| `duration` | `integer` | **예*** | - | 생성 길이(초). `4`–`15` 선택 가능. |
| `ratio` | `string` | 조건부 | - | 텍스트 기반 생성 시 필수이며 `adaptive` 불가: `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`. 이미지 기반 생성 시 입력 이미지에 의해 결정(`adaptive`). 참조 기반 생성 시 선택 사항이며 기본값 `adaptive`. |
| `watermark` / `aigc_watermark` | `boolean` | 아니오 | `false` | `true` 워터마크 추가 / `false` 미추가(두 필드 동일). |
| `callback_url` | `string` | 아니오 | - | 작업 상태 콜백 URL. |

\* `resolution` / `duration`은 명시적으로 전달해 주세요.

---

## 5. 응답 결과 예시

* **작업 제출 응답**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **조회 결과 응답 (완료됨)**:
```json
{
  "id": "video_task_minimax_001",
  "task_id": "video_task_minimax_001",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/minimax_h3.mp4"
    }
  ]
}
```
