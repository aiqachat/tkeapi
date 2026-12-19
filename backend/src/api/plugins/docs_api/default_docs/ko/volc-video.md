# Seedance 비디오 생성

OpenAI 호환: `POST /v1/video/generations`. 네이티브 경로: `/api/v3/contents/generations/tasks`. [비디오 생성 API](https://www.volcengine.com/docs/82379/1520757)

## 기능 개요

| 기능 차원 | 세부 항목 | Seedance 2.5 | Seedance 2.0 | Seedance 2.0 fast | Seedance 2.0 mini |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Model ID** | — | `doubao-seedance-2-5-260628` | `doubao-seedance-2-0-260128` | `doubao-seedance-2-0-fast-260128` | `doubao-seedance-2-0-mini-260615` |
| **텍스트 기반 비디오 생성** | — | ✓ | ✓ | ✓ | ✓ |
| **첫 프레임 기반 비디오 생성** | — | ✓ | ✓ | ✓ | ✓ |
| **시작·종료 프레임 기반 비디오 생성** | — | ✓ | ✓ | ✓ | ✓ |
| **전 모달리티 참조** | 이미지 참조 | ✓ | ✓ | ✓ | ✓ |
| **전 모달리티 참조** | 비디오 참조 | ✓ | ✓ | ✓ | ✓ |
| **전 모달리티 참조** | 오디오 참조 | ✓ | ✗ (이미지/비디오와 함께 사용 필요) | ✗ (이미지/비디오와 함께 사용 필요) | ✗ (이미지/비디오와 함께 사용 필요) |
| **전 모달리티 참조** | 조합 참조 (이미지+오디오 / 이미지+비디오 / 비디오+오디오 / 이미지+비디오+오디오) | ✓ | ✓ | ✓ | ✓ |
| **비디오 편집** | — | ✓ | ✓ | ✓ | ✓ |
| **비디오 연장** | — | ✓ | ✓ | ✓ | ✓ |
| **오디오 포함 비디오 생성** | — | ✓ | ✓ | ✓ | ✓ |
| **참조 에셋 수량 상한** | — | 50 (이미지 30장+비디오 10개+오디오 10개) | 15 (이미지 9장+비디오 3개+오디오 3개) | 15 (이미지 9장+비디오 3개+오디오 3개) | 15 (이미지 9장+비디오 3개+오디오 3개) |
| **웹 검색 도구** | — | ✓ | ✓ | ✓ | ✓ |
| **드래프트 모드** | — | ✓ | ✗ | ✗ | ✗ |
| **마지막 프레임 반환** | — | ✓ | ✓ | ✓ | ✓ |
| **출력 비디오 사양** | 출력 해상도 | 480p(8bit 심도), 720p(8bit 심도), 1080p(10bit 심도) | 480p(8bit 심도), 720p(8bit 심도), 1080p(8bit 심도), 4k(10bit 심도) | 480p(8bit 심도), 720p(8bit 심도) | 480p(8bit 심도), 720p(8bit 심도) |
| **출력 비디오 사양** | 출력 화면비 | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive |
| **출력 비디오 사양** | 출력 길이 | 4~30초; -1 (유효 범위 내에서 모델이 최적 길이 자동 선택) | 4~15초; -1 (유효 범위 내에서 모델이 최적 길이 자동 선택) | 4~15초; -1 (유효 범위 내에서 모델이 최적 길이 자동 선택) | 4~15초; -1 (유효 범위 내에서 모델이 최적 길이 자동 선택) |
| **출력 비디오 사양** | 출력 비디오 형식 | mp4, mov | mp4 | mp4 | mp4 |
| **오프라인 추론** | — | ✗ | ✗ | ✗ | ✗ |

## 호출 시나리오 및 요청 예시

길이 `4`–`30` 또는 `-1`, 해상도 `480p`/`720p`/`1080p`, 참조 최대 50개(이미지 30 + 비디오 10 + 오디오 10).

| 시나리오 | Body | 2.5 제약 사항 |
| :--- | :--- | :--- |
| 텍스트 기반 | `prompt`만 전달 | 없음 |
| 첫 프레임 / 시작·종료 프레임 | `images`: `first_frame` / `last_frame` | `ratio=adaptive` |
| 참조 기반 | `reference_*` + `omni_reference_task_type=auto` | 참조 비디오는 4–30초 권장 |
| 편집 | `reference_video` + `omni_reference_task_type=edit` | `ratio=adaptive`, `duration=-1` |
| 연장 | `reference_video` + `omni_reference_task_type=extend` | `ratio=adaptive`, 길이 4–30 또는 `-1` |
| 드래프트 미리보기 (Draft) | `draft=true` | `480p`만 지원(생략 시 자동 폴백), 일반 480p와 동일 과금, 7일간 유효 |
| 드래프트 정식 변환 | `draft_task_id` + `resolution` | 드래프트 Prompt와 에셋 자동 상속, 목표 해상도 지정하여 정식 비디오 생성 |

```http
POST https://{{domain}}/v1/video/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### 텍스트 기반
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "빨간 코트를 입은 아기 고양이가 눈밭에서 눈송이를 잡는 모습, 시네마틱 매크로 샷",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```
`duration`은 `30` 또는 `-1`(모델 자동 선택)로 변경할 수 있습니다.

### 이미지 기반 (첫 프레임 / 시작·종료 프레임)
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "화면이 일출에서 뇌우로 전환되며 소녀가 카메라를 향해 치즈라고 말한다, 오비팅 카메라 무빙",
  "images": [
    {"url": "https://example.com/first.png", "role": "first_frame"},
    {"url": "https://example.com/last.png", "role": "last_frame"}
  ],
  "ratio": "adaptive",
  "duration": 5,
  "generate_audio": true
}
```
첫 프레임만 사용할 때는 `last_frame` 항목을 제외하세요. 순수 URL 2장만 전달해도 시작/종료 프레임으로 추론됩니다.

### 참조 기반
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "캐릭터는 참조 이미지와 일치시키고, 동작은 참조 비디오를 따르며, 리듬은 참조 오디오에 맞춘다",
  "images": [{"url": "https://example.com/char.png", "role": "reference_image"}],
  "videos": [{"url": "https://example.com/motion.mp4", "role": "reference_video"}],
  "audios": [{"url": "https://example.com/bgm.mp3", "role": "reference_audio"}],
  "ratio": "16:9",
  "duration": 12,
  "generate_audio": true,
  "omni_reference_task_type": "auto"
}
```
이미지만, 비디오만 또는 오디오만 전달할 수 있습니다(2.5). `role`과 `type`은 동일합니다.

### 비디오 편집
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "코트를 빨간색으로 변경하고 구도와 카메라 움직임은 그대로 유지",
  "videos": [{"url": "https://example.com/edit.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": -1,
  "generate_audio": true,
  "omni_reference_task_type": "edit",
  "output_format": "mov"
}
```

### 비디오 연장
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "이야기를 이어가며 인물이 거리 안쪽으로 계속 걸어 들어간다",
  "videos": [{"url": "https://example.com/clip.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": 11,
  "generate_audio": true,
  "omni_reference_task_type": "extend",
  "output_format": "mov"
}
```

### 드래프트 미리보기 및 정식 비디오 변환 (Draft Mode)

Seedance 2.5는 2단계 드래프트 모드를 지원합니다: 먼저 저비용으로 480p 미리보기 드래프트를 생성한 뒤, 만족하면 고화질 정식 비디오로 변환할 수 있습니다.

#### 1단계: 480p 미리보기 드래프트 생성
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "빨간 코트를 입은 아기 고양이가 눈밭에서 눈송이를 잡는 모습, 시네마틱 매크로 샷",
  "draft": true
}
```
> **팁**: `"draft": true`를 설정하면 해상도를 전달할 필요가 없으며, 시스템이 기본 `480p`로 제출하고 일반 480p 비디오와 동일한 요금으로 과금합니다. 제출 성공 후 작업 ID를 반환받으며, 이 드래프트 작업 ID는 **7일간** 유효합니다.

#### 2단계: 드래프트를 기반으로 고화질 정식 비디오 생성
```json
{
  "model": "doubao-seedance-2-5",
  "draft_task_id": "cgt-xxxxxxxx",
  "resolution": "1080p"
}
```
> **팁**: `draft_task_id`(7일 이내의 드래프트 작업 ID 입력)와 목표 `resolution`(예: `720p` / `1080p`)을 전달하면, 모델이 기존 드래프트의 Prompt, 참조 에셋, 화면비 및 시드를 자동으로 상속하므로 입력 매개변수를 다시 전달할 필요가 없습니다.

`omni_reference_task_type`: `auto`(프롬프트로 판단, 제한 불일치 시 비동기 오류 발생) / `edit` / `extend`(제출 시 사전 검증). 프롬프트는 유형과 일치해야 합니다(편집: 수정/교체/추가/제거, 연장: 연장/계속/이어가기).

`output_format`: `mp4`(기본값, 호환성 우수) / `mov`(편집·연장 시 권장, 후반 색보정용).

자주 쓰는 선택 사항: `web_search`, `watermark`, `return_last_frame`, `seed`. 공식 `content`가 이미 있는 경우 전체 페이로드가 그대로 전달되므로 `prompt`/`images`를 중복 추가하지 마세요.

### 응답 (OpenAI 호환)

`POST /v1/video/generations`는 즉시 작업 ID를 반환합니다:

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "pending",
  "created": 1719441600
}
```

`GET /v1/video/generations/{id}` 완료 시:

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "completed",
  "created": 1719441600,
  "data": [{ "url": "https://example.com/output/seedance.mp4" }],
  "usage": {
    "prompt_tokens": 128,
    "completion_tokens": 256,
    "total_tokens": 384
  }
}
```

완성된 비디오는 `data[0].url`에서 가져옵니다. `usage`는 OpenAI 토큰 소비량이며, 업스트림이 반환하지 않으면 0입니다. 실패 시 `status`는 `failed`이며 `error`가 함께 반환됩니다.

## 전체 매개변수 사전

| 매개변수 | 타입 | 필수 | 설명 |
| :--- | :--- | :--- | :--- |
| `model` | string | 예 | 권장 `doubao-seedance-2-5` |
| `prompt` | string | 예 | 화면 / 편집 / 연장 의도 |
| `images` / `image_urls` | array | 아니오 | URL 또는 `{url, role}`: `first_frame` / `last_frame` / `reference_image` |
| `videos` | array | 아니오 | `{url, role: "reference_video"}` |
| `audios` | array | 아니오 | `{url, role: "reference_audio"}`; 2.5는 오디오 단독 가능 |
| `resolution` | string | 아니오 | 2.5: `480p` / `720p` / `1080p` |
| `ratio` | string | 아니오 | `21:9` `16:9` `4:3` `1:1` `3:4` `9:16` `adaptive` |
| `duration` | integer | 아니오 | 2.5: `4`–`30` 또는 `-1` (모델 자동 선택) |
| `omni_reference_task_type` | string | 아니오 | 전 모달리티 작업 유형: `auto` / `edit` / `extend`. `edit`/`extend`는 제출 시 검증, `auto`는 제한 위반 시 비동기 오류 반환 |
| `output_format` | string | 아니오 | `mp4` (기본값) / `mov` (편집·연장 시 권장) |
| `generate_audio` | boolean | 아니오 | `true` 오디오 트랙 생성(기본) / `false` 무음 |
| `watermark` | boolean | 아니오 | `true` 워터마크 추가 / `false` 미추가(기본) |
| `return_last_frame` | boolean | 아니오 | `true` 마지막 프레임 이미지 URL 반환 / `false` 미반환(기본) |
| `web_search` | boolean | 아니오 | `true` 활성화 / `false` 비활성화(웹 검색, 기본) |
| `seed` | integer | 아니오 | 랜덤 시드 정수(`-1` 또는 미전달 시 랜덤) |
| `camera_fixed` | boolean | 아니오 | `true` 카메라 고정 / `false` 자유 무빙(기본) |
| `content` | array | 아니오 | 공식 멀티모달 배열, 포함 시 그대로 통과 |
| `draft` | boolean | 아니오 | `true` 480p 드래프트 미리보기 / `false` 일반 생성(기본) |
| `draft_task_id` | string | 아니오 | 드래프트에서 정식 비디오로 변환 시 참조하는 드래프트 작업 ID (7일간 유효) |

`role`과 `type`은 동일합니다.

---

## 2.0 및 이전 버전

`doubao-seedance-2-0`(및 fast/mini): 위 예시의 `model`을 해당 ID로 교체하세요. 길이는 `4`–`15` 또는 `-1`, 해상도는 최대 `4k`(fast/mini 제외), 첫 프레임 시 `adaptive`를 강제하지 않으며, 참조 상한은 15개(이미지 9 + 비디오 3 + 오디오 3)이고 오디오만 단독 전달할 수 없습니다.

```json
{
  "model": "doubao-seedance-2-0",
  "prompt": "빨간 코트를 입은 아기 고양이가 눈밭에서 눈송이를 잡는 모습, 시네마틱 매크로 샷",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 5,
  "generate_audio": true
}
```
