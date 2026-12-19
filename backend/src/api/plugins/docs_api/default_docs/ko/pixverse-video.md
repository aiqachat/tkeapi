# PixVerse V7 비디오 생성

PixVerse V7 비디오 모델(`pixverse-v7-jm`)은 텍스트 투 비디오, 첫 프레임 이미지 투 비디오, 이미지/비디오/오디오 멀티모달 참조 생성을 지원하며 OpenAI 호환 비동기 프로토콜로 호출할 수 있습니다.

- **OpenAI 호환 프로토콜**: 제출 `POST /v1/video/generations`, 폴링 `GET /v1/video/generations/{task_id}` (또는 `GET /v1/tasks/{task_id}`)

> [!NOTE]
> - **기본 규격 및 지원 범위**: 기본값 `resolution: "720p"`(`480p`, `720p`, `1080p`, `2k` 지원, **`4k` 미지원**), `ratio: "16:9"`(`16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3` 지원, **`adaptive` 미지원**), `duration: 5`(`4`–`60`초 정수).
> - **모드 및 소재 제한**: **끝 프레임(`last_frame`)은 지원하지 않습니다**. 첫 프레임은 1장만 가능하며 참조 소재와 혼용할 수 없습니다. `images`에 순수 URL 1개만 전달하면 기본 `first_frame`, 2개 이상이거나 `videos`/`audios`를 함께 전달하면 자동으로 `reference_image`로 처리됩니다(비디오/오디오 없이 이미지 1장만 참조용으로 쓸 때는 `{ "url": "...", "role": "reference_image" }`를 명시하세요). 세 종류의 참조 소재 총합은 최대 40개(이미지 ≤ 30, 비디오 ≤ 5·각 3–30초·합계 ≤ 30초, 오디오 ≤ 5·각 3–30초·합계 30초 미만 및 단독 사용 불가)이며, 공개 URL은 인증 없이 직접 다운로드할 수 있어야 합니다.
> - **과금 및 보관 기한**: `(출력 길이 + 참조 비디오 총 길이) × 해상도 단가`로 과금됩니다(첫 프레임·참조 이미지·참조 오디오는 과금 제외). `videos` 전달 시 완료 응답 `usage`에 `input_video_duration`, `output_video_duration`, 총 과금 길이 `duration`이 반환됩니다. 결과 URL은 최대 72시간 유지되므로 완료 후 즉시 다운로드하여 저장하세요.

---

## 1. 비디오 생성 작업 제출 (POST)

### A. 텍스트 투 비디오
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "바닷가 일몰, 암초에 부딪히는 파도, 천천히 횡이동하는 카메라, 시네마틱 조명",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. 첫 프레임 이미지 투 비디오
> 첫 프레임 이미지 1장만 지원하며 참조 이미지·비디오·오디오와 혼용할 수 없습니다(`last_frame` 미지원).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "인물이 돌아서서 카메라를 향해 걸어오는 장면, 자연광",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. 멀티모달 참조 생성 (이미지 + 비디오 + 오디오)
> 오디오는 단독 전달이 불가하며 반드시 `images` 또는 `videos`와 함께 사용해야 합니다.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "참조 이미지의 캐릭터를 유지하고 참조 비디오의 카메라 워킹과 참조 오디오 리듬을 따라 비 내리는 밤거리를 달리는 장면",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. 작업 결과 폴링 (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 파라미터 사전

| 파라미터 | 타입 | 필수 | 기본값 | 설명 |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **예** | - | 모델 ID (예: `pixverse-v7-jm`) |
| `prompt` | `string` | **예** | - | 프롬프트 텍스트 (최대 20,000자) |
| `images` / `image_urls` | `array` | 아니오 | - | 첫 프레임(1장) 또는 참조 이미지(≤ 30장, URL/Base64); 1개 URL 기본 `first_frame`, 2+개 또는 비디오/오디오 동반 시 `reference_image`; 단일 참조 이미지는 `role: "reference_image"` 명시; `last_frame` 미지원 |
| `videos` | `array` | 아니오 | - | 참조 비디오 공개 HTTP/HTTPS URL 배열 (≤ 5개, 개당 3–30초, 합계 ≤ 30초) |
| `audios` | `array` | 아니오 | - | 참조 오디오 공개 HTTP/HTTPS URL 배열 (≤ 5개, 개당 3–30초, 합계 30초 미만; 이미지/비디오와 함께 사용 필수, 비과금) |
| `resolution` | `string` | 아니오 | `"720p"` | 해상도: `480p`, `720p`, `1080p`, `2k` (`4k` 미지원) |
| `ratio` | `string` | 아니오 | `"16:9"` | 화면 비율: `16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3` (`adaptive` 미지원) |
| `duration` | `integer` | 아니오 | `5` | 출력 비디오 길이 (`4`–`60`초 정수) |
| `callback_url` | `string` | 아니오 | - | 비동기 완료 콜백 URL (공개 접근 가능한 HTTPS) |

---

## 4. 반환 예시

**제출**: `{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**완료** (8초 생성 + 6초 참조 비디오 기준):
```json
{
  "id": "vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b",
  "object": "video.generation",
  "status": "completed",
  "created": 1783819200,
  "data": [{ "url": "https://example.com/output/pixverse_v7.mp4" }],
  "usage": {
    "SR": 720,
    "ratio": "9:16",
    "input_video_duration": 6,
    "output_video_duration": 8,
    "duration": 14
  }
}
```

비동기 폴링 시 HTTP 200에서도 `"status": "failed"`가 반환될 수 있습니다. 자세한 내용은 [게이트웨이 주요 오류 코드 및 문제 해결]({{error_codes_href}})을 참조하세요.