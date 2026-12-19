# HappyWan 동영상 생성

Alibaba Bailian 올인원 동영상 모델 `happywan`(표준) 및 `happywan-prime`(고속)은 `480P`–`1080P`, 최대 `45s` 오디오 포함 생성, 텍스트/첫·끝 프레임/멀티모달 참조/편집/연장을 지원합니다. 공식 문서: [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference).

- **OpenAI 호환(권장)**: 제출 `POST /v1/video/generations`, 조회 `GET /v1/video/generations/{task_id}`(또는 `/v1/tasks/{task_id}`)
- **Bailian 네이티브**: 제출 `POST /api/v1/services/aigc/video-generation/video-synthesis`(`X-DashScope-Async: enable` 필수), 조회 `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **기본 규격 및 한도**: 기본 `1080P`, `duration: -1`(스마트, 또는 `2`–`45`), `ratio: "adaptive"`, `audio: true`(오디오 유무 동일 가격), `output_format: "mp4"`; 최대 이미지 ≤ 50, 동영상 ≤ 10, 오디오 ≤ 10.
> - **상호 배타 및 단일 이미지 매핑**: 시작/끝 프레임(`first_frame` / `last_frame`)과 참조 에셋(`reference_*`)은 혼합 불가. 참조 동영상·오디오 또는 `reference_task_type`(`reference` / `edit` / `extend`) 포함 시 단일 이미지는 자동으로 `reference_image`로 매핑됩니다.

---

## 1. OpenAI 호환 연동 (POST)

### A. 텍스트-투-비디오
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "달빛 아래 지붕 위를 달리는 아기 고양이, 멀리 반짝이는 네온, 시네마틱 카메라 워킹",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. 시작·끝 프레임 생성(마지막 프레임 반환 지원)
> 단순 URL 1개는 `first_frame`, 2개+는 `reference_image`; 시작/끝 프레임은 `role`을 명시하세요.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "아침 꽃밭에서 산 정상 노을 운해로 부드럽게 전진하는 카메라 전환",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. 멀티모달 참조 (이미지 + 동영상 + 오디오)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "동영상 1 동작과 이미지 1 캐릭터, 이미지 2 배경을 오디오 1에 맞춰 자연스럽게 합성",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. 동영상 편집 및 연장
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "동영상 1을 클레이 애니메이션 스타일로 변환하고 동작과 원음 유지",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **동영상 연장**: `reference_task_type`을 `"extend"`로 바꾸고 `ratio: "adaptive"` 및 `videos`만 전달하세요.

---

## 2. 결과 조회 (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 파라미터 사전

| 파라미터 | 타입 | 필수 | 기본값 | 설명 |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **예** | - | `happywan`(표준) 또는 `happywan-prime`(고속) |
| `prompt` | `string` | 아니오 | - | 텍스트 프롬프트(`media` 생략 시 필수) |
| `images` / `image_urls` | `array` | 아니오 | - | URL 또는 `{url, role}` 배열(≤ 50; 1개 `first_frame`, 2개+ `reference_image`) |
| `videos` / `audios` | `array` | 아니오 | - | 참조 동영상 / 오디오 URL(각 ≤ 10, `reference_video` / `reference_audio`) |
| `reference_task_type` | `string` | 아니오 | `"auto"` | `auto`, `reference`, `edit`(`duration=-1`, `ratio="adaptive"`), `extend`(`ratio="adaptive"`, `videos`만) |
| `resolution` / `size` | `string` | 아니오 | `"1080P"` | `480P`, `720P`, `1080P` |
| `ratio` | `string` | 아니오 | `"adaptive"` | `adaptive`, `16:9`, `9:16`, `4:3`, `3:4`, `1:1`, `21:9` |
| `duration` | `integer` | 아니오 | `-1` | `-1`(스마트) 또는 정수 `2`–`45`초 |
| `audio` / `generate_audio` | `boolean` | 아니오 | `true` | `true` 오디오 생성 / `false` 무음(가격 동일) |
| `output_format` | `string` | 아니오 | `"mp4"` | `mp4` 또는 `mov` |
| `return_last_frame` | `boolean` | 아니오 | `false` | `true` 마지막 프레임 JPEG 직링크 반환 / `false` 미반환 |
| `watermark` / `seed` | `bool/int` | 아니오 | `false/-` | `watermark`: `true` 워터마크 추가 / `false` 미추가; `seed`: 랜덤 시드 정수 |

---

## 4. Bailian 네이티브 패스스루 (SDK 전환)

DashScope SDK 사용자는 **Base URL만 `https://{{domain}}`으로 변경하고 토큰을 적용**하면 그대로 호출됩니다(조회: `GET /api/v1/tasks/{task_id}`):

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "이미지 1 캐릭터와 동영상 1 동작으로 스트리트 댄스 영상 생성",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. 응답 예시

**제출**: `{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**완료**:
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

비동기 폴링 시 HTTP 200에서도 `"status": "failed"`가 반환될 수 있습니다. 자세한 내용은 [게이트웨이 주요 오류 코드 및 문제 해결]({{error_codes_href}})을 참조하세요.
