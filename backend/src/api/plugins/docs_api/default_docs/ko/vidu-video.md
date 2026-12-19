# Vidu 비디오 생성

Vidu 플래그십 비디오 모델 `viduq4-preview`는 고화질 **이미지 기반 비디오 생성(첫 프레임 기반) 및 다중 피사체/오디오 참조 비디오 생성(reference2video)**에 특화되어 있습니다.

플랫폼은 두 가지 연동 경로를 모두 완벽하게 지원합니다:
* **OpenAI 호환 프로토콜**: 제출 `POST /v1/video/generations`, 조회 `GET /v1/video/generations/{task_id}`;
* **Vidu 공식 네이티브 프로토콜**: 제출 `POST /ent/v2/img2video`, `POST /ent/v2/reference2video`, 조회 `GET /ent/v2/tasks/{id}/creations`.

> [!NOTE]
> **모델 기능 범위 안내**:
> `viduq4-preview`는 고품질 이미지 기반 및 피사체 참조 비디오 생성에 특화되어 있으며, **순수 텍스트 기반 비디오 생성(text2video)과 시작·종료 프레임 생성(start-end2video)은 지원하지 않습니다**.
> * 요청 제출 시 반드시 `images`에 최소 1개의 참조 이미지를 제공해야 합니다;
> * 순수 텍스트 기반 비디오 생성이나 시작·종료 프레임 제어 생성을 사용하려면 해당 기능을 지원하는 Vidu 모델(예: `viduq2` 등)을 선택하고 대응하는 엔드포인트(`POST /ent/v2/text2video` 또는 `POST /ent/v2/start-end2video`)를 호출하세요.

---

## 1. 동영상 생성 작업 제출 코드 예시 (POST)

* **HTTP Method**: `POST`
* **인증 헤더**: `Authorization: Bearer sk-your_token_here`
* **Content-Type**: `application/json`

### A. 클래식 이미지 기반 비디오 생성 (첫 프레임 이미지 구동)
1장의 이미지를 비디오 첫 프레임으로 전달하면 모델이 프롬프트에 따라 자연스럽고 사실적인 움직임과 카메라 워킹을 생성합니다.

**OpenAI 호환 인터페이스 호출:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "이미지 속 소녀가 고개를 돌려 미소 짓고 바람이 머리카락을 스치며 나무 그림자가 흔들린다, 시네마틱한 조명 질감, 사실적이고 자연스러운 움직임",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5,
    "generate_audio": true
  }'
```

**Vidu 공식 네이티브 엔드포인트 호출:**
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "이미지 속 소녀가 고개를 돌려 미소 짓고 바람이 머리카락을 스치며 나무 그림자가 흔들린다, 시네마틱한 조명 질감, 사실적이고 자연스러운 움직임",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "duration": 5,
    "audio": true
  }'
```

### B. 다중 피사체 참조 비디오 생성 및 오디오 입력 (reference2video)
1장 이상의 피사체/캐릭터 참조 이미지를 전달하고, `audios`(OpenAI 호환) 또는 `sounds`(Vidu 네이티브) 참조 오디오 링크를 함께 전달하여 비디오 동작과 사운드 분위기를 유도할 수 있습니다.

**OpenAI 호환 인터페이스 호출:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "참조 이미지 1의 주인공 외형을 유지하며 고풍스러운 대나무 숲에서 검무를 춘다, 정교하고 우아한 동작, 배경 음악 리듬에 맞춤",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "audios": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p"
  }'
```

**Vidu 공식 네이티브 엔드포인트 호출:**
```bash
curl -X POST https://{{domain}}/ent/v2/reference2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "참조 이미지 1의 주인공 외형을 유지하며 고풍스러운 대나무 숲에서 검무를 춘다, 정교하고 우아한 동작, 배경 음악 리듬에 맞춤",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "sounds": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p",
    "off_peak": true
  }'
```

---

## 2. 폴링으로 작업 결과 조회 (GET)

* **공식 네이티브 조회 엔드포인트**: `/ent/v2/tasks/{id}/creations`
* **OpenAI 호환 조회 엔드포인트**: `/v1/video/generations/{task_id}` 또는 `/v1/tasks/{task_id}`

### 호출 예시
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 전체 매개변수 사전 설명

| OpenAI 호환 매개변수명 | Vidu 공식 네이티브 매개변수명 | 타입 | 필수 | 기본값 | 설명 및 제한 사항 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `string` | **예** | - | 비디오 생성 모델명 (`viduq4-preview` 등 전달). |
| `images` / `image_urls` | `images` | `array` | **예** | - | 참조 이미지 URL 배열. 첫 프레임 이미지 제공(`img2video` 시 1장) 또는 피사체 참조 이미지(`reference2video` 시 1~다수)에 사용. (참고: `viduq4-preview`는 시작·종료 프레임 미지원) |
| `prompt` | `prompt` | `string` | 아니오 | - | 화면 동작 및 카메라 움직임 설명 텍스트. |
| `audios` | `sounds` | `array` | 아니오 | - | 참조 오디오 URL 배열 (`reference2video` 전용 기능). |
| `resolution` | `resolution` | `string` | 아니오 | `"540p"` | 비디오 해상도. `"540p"`, `"720p"`, `"1080p"` 선택 가능. |
| `ratio` | `aspect_ratio` | `string` | 아니오 | `"16:9"` | 비디오 비율. `"16:9"`, `"9:16"`, `"1:1"` 선택 가능. |
| `duration` | `duration` | `integer` | 아니오 | `5` | 생성 길이(초). 3, 5, 8 등 지원. |
| `generate_audio` | `audio` | `boolean` | 아니오 | `false` | `true` 효과음·배경음악 생성 / `false` 무음. |
| - | `off_peak` | `boolean` | 아니오 | `false` | `true` 유휴 시간대 생성(저비용) / `false` 일반 우선 생성. |
| `seed` | `seed` | `integer` | 아니오 | - | 랜덤 시드 정수(`0` 또는 미전달 시 랜덤, 동일 값 시 재현 가능). |

---

## 4. 반환 결과 예시 (200 OK)

* **공식 네이티브 작업 제출 응답 (POST)**:
```json
{
  "task_id": "1250000000-vidu999",
  "type": "img2video",
  "state": "created",
  "model": "viduq4-preview",
  "prompt": "이미지 속 소녀가 고개를 돌려 미소 짓고...",
  "duration": 5,
  "created_at": "2026-10-12T11:24:00.000Z"
}
```

* **공식 네이티브 조회 응답 (생성 완료) (GET)**:
```json
{
  "id": "1250000000-vidu999",
  "type": "img2video",
  "state": "success",
  "err_code": "",
  "err_msg": "",
  "creations": [
    {
      "id": "1250000000-vidu999_0",
      "url": "https://example.com/output/vidu_video.mp4",
      "cover_url": "https://example.com/output/vidu_cover.jpg"
    }
  ]
}
```
