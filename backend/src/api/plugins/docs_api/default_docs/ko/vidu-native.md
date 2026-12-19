# Vidu 공식 네이티브 프로토콜 안내

클라이언트에서 이미 Vidu 공식 SDK나 네이티브 요청 페이로드를 사용하고 있다면 Base URL을 본 플랫폼으로 직접 지정하고 Vidu 공식 네이티브 경로와 필드를 원활하게 사용할 수 있습니다. [Vidu 개발자 문서 센터](https://platform.vidu.cn/docs)

### 1. 동영상 모델 인터페이스 (공식 네이티브)
* **텍스트 기반 비디오 생성 (Text-to-Video)**: `POST /ent/v2/text2video` (텍스트 기반 생성을 지원하는 모델 선택 필요, 예: `viduq2`)
* **이미지 기반 비디오 생성 (Image-to-Video)**: `POST /ent/v2/img2video` (`viduq4-preview`, `viduq2` 등 지원)
* **시작·종료 프레임 기반 비디오 생성 (Start-End-to-Video)**: `POST /ent/v2/start-end2video` (시작·종료 프레임을 지원하는 모델 선택 필요, 예: `viduq2`)
* **참조 기반 비디오 생성 (Reference-to-Video)**: `POST /ent/v2/reference2video` (`viduq4-preview` 등 다중 피사체/오디오 참조 모델 지원)
* **작업 상태 조회 및 결과 폴링**: `GET /ent/v2/tasks/{id}/creations`

### 2. 인증 및 공통 안내
* **인증 방식**: 요청 헤더에 Bearer 토큰을 일괄 포함:
  ```http
  Authorization: Bearer sk-your_token_here
  ```
* **작업 생성 응답**: 작업 ID `task_id`, 작업 유형 `type`, 상태 `state: "created"`, 모델명 `model` 및 제출 매개변수가 포함됩니다.
* **조회 폴링 응답**: 작업 기본 키 `id`, 작업 유형 `type`, 작업 상태 `state`(`"success"` / `"failed"` / `"processing"` / `"queueing"`), 오류 코드 `err_code` 및 생성 목록 `creations`(각 생성 비디오의 `id`, `url`, `cover_url` 포함)가 포함됩니다.

### 3. 네이티브 호출 예시 (Curl)

#### A. 이미지 기반 비디오 생성 작업 제출 (viduq4-preview 예시)
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "이미지 속 소녀가 고개를 돌려 미소 짓고 바람이 머리카락을 스치며 움직임이 사실적이고 생생하다",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### B. 텍스트 기반 비디오 생성 작업 제출 (텍스트 기반 지원 모델 사용 필요)
```bash
curl -X POST https://{{domain}}/ent/v2/text2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq2",
    "prompt": "산들바람이 부는 푸른 초원 위에서 귀여운 아기 시바견이 즐겁게 달리고 있다, 화창한 햇살, 초고화질",
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### C. 작업 상태 폴링
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

### 4. 호환성 안내
* 범용 표준 애플리케이션이나 OpenAI SDK를 사용하는 경우 계속 `/v1/video/generations`를 사용할 수 있습니다.
* 이미 Vidu 공식 SDK 또는 공식 형식 스크립트를 연동한 경우 `/ent/v2/*`를 직접 호출하세요.
* 두 프로토콜 진입점 모두 동일한 키 권한, 부하 분산 채널 및 과금 정산 체계를 공유합니다.
