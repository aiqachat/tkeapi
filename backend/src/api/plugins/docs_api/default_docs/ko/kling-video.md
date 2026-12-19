# Kling 동영상 생성

OpenAI 호환: `POST /v1/video/generations`. 네이티브 4종 경로(3.0 / 4.0 / 4.5 / Omni): `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}` ([Kling 네이티브 프로토콜]({{doc:kling-ai}}) 참조).

* **제출**: `POST /v1/video/generations` 또는 네이티브 라우트 `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}`
* **조회**: 호환 라우트 `GET /v1/video/generations/{task_id}` 또는 `/v1/tasks/{task_id}`; 네이티브 라우트 `GET /tasks?task_ids=${task_id}`

---

## 1. 동영상 생성 작업 제출 코드 예시 (POST)

* **HTTP Method**: `POST`
* **요청 경로**: `https://{{domain}}/v1/video/generations`
* **인증 헤더**: `Authorization: Bearer sk-your_token`

### A. 기본 텍스트 투 비디오
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "번화한 도시의 네온 불빛 아래 비 오는 밤, 우산을 쓴 행인이 물이 고인 도로 위를 천천히 걸어가는 모습, 실사 영화 스타일, 아른거리는 빛과 그림자",
    "negative_prompt": "흐린 화면, 저화질, 기형적인 신체, 워터마크",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. 기본 이미지 투 비디오 (시작/종료 프레임 제어)
2장의 이미지 URL을 전달합니다. 첫 번째는 시작 프레임, 두 번째는 종료 프레임으로 사용되어 두 이미지 사이를 부드럽게 전환하는 영상을 생성합니다.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "첫 번째 이미지 속 인물의 미소에서 두 번째 이미지의 놀란 표정으로 부드럽게 전환, 사실적이고 자연스러운 움직임",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### C. 다중 이미지 융합 참조 (Kling-v3-omni 전용)
`kling-v3-omni`는 다중 이미지 참조를 지원합니다. 객체 형식으로 각 이미지에 `role`을 지정할 수 있습니다(예: `first_frame`, `reference_image`).
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "첫 번째 이미지의 여주인공과 두 번째 이미지의 빈티지 카페 배경을 참고하여 부드러운 크레인 카메라 워킹 장면 생성",
    "images": [
      {
        "url": "https://example.com/character.png",
        "role": "first_frame"
      },
      {
        "url": "https://example.com/coffee_shop.png",
        "role": "reference_image"
      }
    ],
    "duration": 5
  }'
```

### D. 이미지 참조 + 동영상 참조 멀티모달 혼합 생성 (Kling-v3-omni 전용)
이미지와 동영상을 동시에 참조 자료로 전달할 수 있습니다. `role`(또는 동등한 `type`)을 사용하면 이미지 용도를 더욱 정확하게 지정할 수 있습니다.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "첫 번째 이미지의 인물을 주인공으로 하여 두 번째 동영상의 태극권 동작을 완벽하게 재현, 부드러운 움직임, HD 실사 스타일",
    "images": [
      {
        "url": "https://example.com/my_character.png",
        "role": "reference_image"
      }
    ],
    "videos": [
      "https://example.com/taichi_motion.mp4"
    ],
    "duration": 5
  }'
```

### E. Kling 4.5 (`kling-4.5`)
텍스트, 시작/시작·종료 프레임, `480p` 시안 및 `1080p` 변환을 지원합니다(`4`–`45`초; 참조 이미지·동영상·오디오 미지원):

* **텍스트 / 시작·종료 프레임 (`1080p`; 텍스트는 `images` 생략, 1장=시작, 2장=시작·종료)**:
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "해변의 일몰, 카메라가 천천히 다가가는 시네마틱 영상",
    "images": ["https://example.com/first.png", "https://example.com/last.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

* **`480p` 시안 및 `1080p` 변환**(`resolution: "480p"` 설정 시 게이트웨이가 자동으로 `draft: true` 적용, 명시적 `draft: true`도 호환; 변환 시 `draft_id` 또는 `draft_task_id`에 작업 `id`나 `/tasks`의 `outputs[0].id` 전달):
```bash
# 1) 480p 시안 생성 (resolution: "480p"만 전달해도 가능)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "해변의 일몰, 카메라가 천천히 다가감",
    "resolution": "480p",
    "ratio": "16:9",
    "duration": 5
  }'

# 2) 시안 draft_id로 1080p 변환 (draft_task_id도 호환)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "draft_id": "video_task_xyz789",
    "resolution": "1080p"
  }'
```

---

## 2. 폴링으로 작업 결과 조회 (GET)

* **요청 경로**: `/v1/video/generations/{task_id}` 또는 `/v1/tasks/{task_id}`
* **호출 예시**:
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 전체 매개변수 사전 설명

| OpenAI 호환 매개변수명 | 타입 | 필수 | 기본값 | 설명 및 제한 사항 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **예** | - | 동영상 생성 모델명(예: `kling-v3-omni`, `kling-4.5`). |
| `prompt` | `string` | **예** | - | 화면 동작 설명, 글자 수 상한 2,000자. |
| `negative_prompt` | `string` | 아니오 | - | 네거티브 프롬프트, 원치 않는 화면 요소나 품질 결함을 피하기 위해 사용. |
| `images` / `image_urls` | `array` | 아니오 | - | 이미지 URL 또는 `{url, role/type}` 배열(1장=시작, 2장=시작·종료). v3는 `first_frame` / `middle_frame` / `last_frame` / `refer_image` 지원, `kling-4.5`는 시작·종료만 지원(참조 이미지 미지원). |
| `videos` | `array` | 아니오 | - | **(v3-omni 전용)** 동영상 참조 링크/객체 배열. |
| `resolution` | `string` | 아니오 | `"720p"` | 해상도. v3는 `"720p"` / `"1080p"` / `"4k"`, `kling-4.5` 본편은 `"1080p"`, `"480p"`는 자동 시안 모드. |
| `ratio` | `string` | 아니오 | `"16:9"` | 동영상 비율. `"16:9"`, `"9:16"`, `"1:1"` (`kling-4.5`는 `"21:9"`, `"4:3"`, `"3:4"` 추가 지원). |
| `duration` | `integer` | 아니오 | `5` | 생성 길이(정수 초, v3 `3`–`15`, `kling-4.5` `4`–`45`). |
| `draft` | `boolean` | 아니오 | `false` | **(kling-4.5 선택)** `480p` 설정 시 자동 활성화, `true` 명시도 호환; 본편 변환 시 전달 금지. |
| `draft_id` / `draft_task_id` | `string` | 아니오 | - | **(kling-4.5)** `1080p` 변환 시 시안 ID(공식 `draft_id`·`draft_task_id` 호환, 작업 `id` 또는 `/tasks` `outputs[0].id` 지원; `duration`, `ratio`, `draft`, `generate_audio` 전달 금지). |
| `generate_audio` | `boolean` | 아니오 | `false` | `true` 맞춤 효과음 생성 / `false` 무음. |
| `camera_control` | `object` | 아니오 | - | 카메라 움직임 제어. `pan`, `tilt`, `zoom`, `roll` 등 포함 가능. |

---

## 4. 반환 결과 예시 (200 OK)

* **작업 제출 응답**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **조회 결과 응답 (완료됨)**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```
