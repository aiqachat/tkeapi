# Kling AI 네이티브 프로토콜 안내

Kling 공식 네이티브 프로토콜 경로입니다. 본 플랫폼 API 키를 사용하여 호출하면 됩니다. [이미지 생성 API](https://klingai.com/document-api/apiReference/model/OmniImage) | [동영상 생성 API](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. 동영상 모델 인터페이스 (공식 네이티브)
* **텍스트 투 비디오**: `/text-to-video/{model_id}` (`POST`)
* **이미지 투 비디오**: `/image-to-video/{model_id}` (`POST`)
* **Omni 동영상 참조 생성**: `/omni-video/{model_id}` (`POST`)
* **시안에서 본편 변환**: `/draft-to-video/{model_id}` (`POST`)
* **작업 상태 조회**: `/tasks?task_ids={task_id}` (`GET`)

*참고: 조회 엔드포인트는 URL query 매개변수 `task_ids`를 통해 단일 또는 일괄 작업 상태 조회를 지원합니다.*

### 2. Kling 4.5 (`kling-4.5`) 네이티브 예시
텍스트, 시작/시작·종료 프레임 및 시안→본편 변환을 지원합니다(본편 `1080p`, `480p`는 별도 `draft` 없이 시안 출력, `4`–`45`초, 비율 `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`; 참조 이미지·동영상·오디오 미지원). OpenAI 사용법은 [Kling 동영상 생성]({{doc:kling-video}}) 참조.

* **텍스트 투 비디오** (`POST /text-to-video/kling-4.5`, `resolution: "480p"` 설정 시 시안 출력):
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "해변의 일몰, 카메라가 천천히 다가가는 시네마틱 영상",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **이미지 투 비디오 / 시작·종료 프레임** (`POST /image-to-video/kling-4.5`, `prompt`는 `contents` 내부에 배치, `aspect_ratio` 미지원):
```bash
curl -X POST https://{{domain}}/image-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      { "type": "prompt", "text": "부드러운 빛 속에서 인물이 정원으로 자연스럽게 걸어 들어감" },
      { "type": "first_frame", "url": "https://example.com/first.png" },
      { "type": "last_frame", "url": "https://example.com/last.png" }
    ],
    "settings": { "duration": 5, "resolution": "1080p" }
  }'
```

* **시안에서 본편 변환** (`POST /draft-to-video/kling-4.5`, `draft_id`는 480p `/tasks`의 `data[0].outputs[0].id` 또는 작업 `id` 전달):
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **작업 상태 조회** (`GET /tasks?task_ids={task_id}`, Kling 공식 형식 `code: 0`, `data[0].outputs[]`, `usage.output_duration` 반환):
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. 이미지 모델 인터페이스
* **표준 텍스트/이미지 투 이미지**: `/v1/images/generations` (`POST`)
* **다중 이미지 투 이미지**: `/v1/images/multi-image2image` (`POST`)
* **Omni 이미지 생성**: `/v1/images/omni-image` (`POST`)
* **작업 상태 조회**: `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. Kling 공식 문서 참고
자세한 요청 페이로드 구조(예: `camera_control` 카메라 제어, `aspect_ratio` 비율 제어, 시작/종료 프레임 이미지 등)는 공식 표준을 대조해 주세요. 여기에서 공식 문서 안내로 바로 이동할 수 있습니다:
* [Kling 4.5 텍스트 투 비디오 공식 사양](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [Kling 4.5 이미지 투 비디오 공식 사양](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [Kling 4.5 시안 투 비디오 공식 사양](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [Kling OmniVideo 공식 사양](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [Kling OmniImage 공식 사양](https://klingai.com/document-api/apiReference/model/OmniImage)