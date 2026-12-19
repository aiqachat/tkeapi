# WAN 비디오 생성

OpenAI 호환: `POST /v1/video/generations`. 네이티브 경로: `/api/v1/services/aigc/video-generation/video-synthesis`. [비디오 생성 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_3_1_0.204b56c3vDOeBa&scm=20140722.H_3049634._.OR_help-T_cn~zh-V_1)

- 제출: `POST /v1/video/generations`
- 폴링: `GET /v1/video/generations/{task_id}` 또는 `GET /v1/tasks/{task_id}`

> **모드 상호 배타성**: 시작·종료 프레임(`first_frame` / `last_frame`)과 참조 에셋(`reference_*`, `file`, `link`)은 함께 사용할 수 없습니다.

---

## 1. OpenAI 호환 연동 (POST)

* **경로**: `https://{{domain}}/v1/video/generations`
* **인증**: `Authorization: Bearer sk-your_token`

### A. 텍스트 기반 비디오 생성

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "황금빛 가을 낙엽 속을 달리는 골든 리트리버, 시네마틱 슬로우 모션, 숲속을 비추는 햇살",
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. 이미지 기반 비디오 생성 (첫 프레임 / 시작·종료 프레임)

이미지 1장 → 첫 프레임, 이미지 2장 → 시작·종료 프레임. `{ "url", "role" }` 형태로 명시할 수도 있습니다(`role`은 `type`으로 작성 가능).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "카메라가 천천히 줌인하며 인물이 자연스럽게 뒤돌아본다, 일관된 빛과 그림자",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "720P",
    "duration": 5
  }'
```

### C. 다중 이미지 참조 비디오 생성

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "이미지 1의 캐릭터 외형과 이미지 2의 거리 풍경을 참조하여 부드러운 트래킹 샷, 캐릭터가 자연스럽게 걷는다",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/street.png", "role": "reference_image" }
    ],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. 이미지 + 비디오 + 오디오 멀티모달 참조

최소 1장의 참조 이미지 또는 1개의 참조 비디오가 필요하며, **오디오만 단독으로 전달할 수 없습니다**.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "캐릭터 동작은 참조 비디오를 따르고, 입 모양은 참조 오디오에 맞춘다",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/voice_ref.mp3"],
    "resolution": "1080P",
    "duration": 5
  }'
```

### E. 파일 / 웹페이지 링크 참조

`files`, `links`는 OpenAI 플랫 확장 필드이며, 기본적으로 `file`, `link` role로 매핑됩니다.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "참조 문서와 제품 페이지 내용을 바탕으로 설명 비디오 생성",
    "files": ["https://example.com/brief.pdf"],
    "links": ["https://example.com/product-page"],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

---

## 2. 폴링 결과 (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. OpenAI 호환 매개변수 사전

| 매개변수 | 타입 | 필수 | 설명 |
| :--- | :--- | :---: | :--- |
| `model` | `string` | 예 | 예: `wan3.0-video` |
| `prompt` | `string` | 예 | 텍스트 설명 |
| `images` / `image_urls` | `array` | 아니오 | 아래 「미디어 형식」 및 role 표 참조 |
| `videos` | `array` | 아니오 | 참조 비디오, 기본 role `reference_video` |
| `audios` | `array` | 아니오 | 참조 오디오, 기본 role `reference_audio`, 단독으로 유일한 참조 사용 불가 |
| `files` | `array` | 아니오 | 참조 파일 URL, 기본 role `file` |
| `links` | `array` | 아니오 | 참조 웹페이지 URL, 기본 role `link` |
| `resolution` / `size` | `string` | 아니오 | 해상도 등급: `480P` / `720P` / `1080P`(`size`는 자동 대문자 변환) |
| `ratio` | `string` | 아니오 | 화면 비율: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` |
| `duration` | `integer` | 아니오 | 길이(정수 초, 예: `5`, `10`, 기본값 `5`) |

**미디어 형식** (`images` / `videos` / `audios` / `files` / `links` 공통):

- 순수 URL 문자열: `"https://..."`
- role이 포함된 객체: `{ "url": "https://...", "role": "reference_image" }` (`role`은 `type`으로 작성 가능)

**`images` 개수별 기본 role** (명시적으로 지정하지 않은 경우):

| 매수 | 기본 role |
| :--- | :--- |
| 1 | `first_frame` |
| 2 | `first_frame` + `last_frame` |
| 3+ | 모두 `reference_image` |

**전체 `role` 값**:

| role | 출처 필드 | 설명 |
| :--- | :--- | :--- |
| `first_frame` | `images` / `image_urls` | 첫 프레임 |
| `last_frame` | `images` / `image_urls` | 마지막 프레임 |
| `reference_image` | `images` / `image_urls` | 참조 이미지 |
| `reference_video` | `videos` | 참조 비디오 (Wan 기본값) |
| `reference_audio` | `audios` | 참조 오디오 |
| `file` | `files` | 참조 파일 |
| `link` | `links` | 참조 웹페이지 |

---

## 4. Alibaba Bailian 네이티브 라우트 (요약)

| 기능 | 경로 |
| :--- | :--- |
| 동영상 제출 | `POST /api/v1/services/aigc/video-generation/video-synthesis` |
| 작업 조회 | `GET /api/v1/tasks/{task_id}` |

이미 공식 `input` / `parameters` 구조가 포함된 경우 원본 그대로 전달됩니다. 비동기 작업에는 `X-DashScope-Async: enable`이 필요합니다.

---

## 5. 반환 예시

**제출**:

```json
{
  "id": "video_task_001",
  "task_id": "video_task_001",
  "status": "pending"
}
```

**완료**:

```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/wan_video.mp4" }]
}
```

비동기 폴링 시 HTTP 200에서도 `"status": "failed"`가 반환될 수 있습니다. 자세한 내용은 [게이트웨이 주요 오류 코드 및 문제 해결]({{error_codes_href}})을 참조하세요.
