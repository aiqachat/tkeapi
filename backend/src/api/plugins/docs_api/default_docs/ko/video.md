# 비디오 생성 API

OpenAI 호환 비동기 비디오 엔드포인트 `/v1/video/generations`. 대부분의 비디오 모델은 비동기로 동작합니다: 먼저 **작업을 제출**한 뒤 **결과를 폴링**하세요.

### 1. 비디오 작업 제출
* **경로**: `/v1/video/generations`
* **요청 메서드**: `POST`

#### 핵심 매개변수 설명
| 매개변수명 | 타입 | 필수 여부 | 설명 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 예 | 비디오 생성 모델명 (예: `doubao-seedance-2-5`, `kling-v3-omni`, `happywan-prime`, `pixverse-v7-jm`, `wan3.0-video` (Alibaba Bailian)) |
| `prompt` | `string` | 예 | 비디오의 움직임(motion)과 화면을 묘사하는 프롬프트 텍스트 |
| `negative_prompt` | `string` | 아니오 | 원치 않는 화면 요소를 제외하기 위한 네거티브 프롬프트 |
| `images` / `image_urls` | `array` | 아니오 | 참조 베이스 이미지 객체/URL 배열(`image_urls`는 `images`와 완전히 동일하게 동작). HTTP URL 또는 Base64 지원. 1장은 보통 첫 프레임, 2장은 시작·종료 프레임 지정, 3장 이상은 다중 이미지 참조에 사용됩니다(Kling/Volcengine 등) |
| `videos` | `array` | 아니오 | 비디오-비디오 생성 또는 모션 제어에 사용되는 참조 비디오 URL 배열 (예: Kling Omni 비디오 참조 / Bytefor 비디오 참조) |
| `audios` | `array` | 아니오 | 배경 음악 또는 참조 오디오 제공을 위한 참조 오디오 URL 배열 (예: Volcengine Ark / Bytefor 등) |
| `files` | `array` | 아니오 | 참조 파일 URL (Wan 등, 기본 role `file`) |
| `links` | `array` | 아니오 | 참조 웹페이지 URL (Wan 등, 기본 role `link`) |
| `resolution` | `string` | 아니오 | 해상도 등급: `480p` / `720p` / `1080p` / `2k` / `4k`(공급자 사양에 맞게 자동 변환) |
| `ratio` | `string` | 아니오 | 화면 비율: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` / `21:9` / `adaptive`(자동 적응; Seedance 2.5 첫 프레임/편집/연장은 `adaptive` 필수) |
| `duration` | `integer` | 아니오 | 길이(정수 초, 예: `5`, `10`; Seedance 2.5는 `4`–`30` 또는 `-1` 스마트 길이, 2.0은 `4`–`15` 또는 `-1`) |
| `generate_audio` | `boolean` | 아니오 | `true` 효과음·음성 생성 / `false` 무음(미전달 시 모델 기본값) |
| `watermark` | `boolean` | 아니오 | `true` 워터마크 추가 / `false` 미추가(기본값 `false`; Volcengine/Bailian/Kling/MiniMax 등 적용) |
| `web_search` | `boolean` | 아니오 | `true` 활성화 / `false` 비활성화(웹 검색; 기본값 `false`, Volcengine 등 적용) |
| `seed` | `integer` | 아니오 | 랜덤 시드 정수(예: `12345`, 동일 값 시 유사 화면 재현; `-1` 또는 미전달 시 랜덤) |

> Alibaba Wan 비디오(`wan3.0-video`) 및 `files`/`links`는 **「Wan 비디오 생성」**, 최신 **[HappyWan]({{doc:happywan-video}})**(`happywan` / `happywan-prime`)은 **「HappyWan 비디오 생성」**, **[PixVerse V7]({{doc:pixverse-video}})**(`pixverse-v7-jm`)은 **「PixVerse 비디오 생성」** 문서를 참조하세요.

#### 작업 제출 예시
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedance-2-5-260628",
    "prompt": "유럽풍 고전 대문을 밀어 열자 눈앞에 환상적인 구름 바다 위의 성이 펼쳐진다, 항공 촬영 시점, 4K 수준 디테일",
    "resolution": "1080p",
    "duration": 5
  }'
```

#### 제출 응답 (Task ID 획득)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

### 2. 폴링으로 작업 결과 조회
* **경로**: `/v1/video/generations/{task_id}` 또는 `/v1/tasks/{task_id}`
* **요청 메서드**: `GET`

#### 조회 응답 예시 (생성 성공)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```

### 3. 비디오 작업 취소
* **경로**: `/v1/video/generations/{task_id}` 또는 `/v1/tasks/{task_id}`
* **요청 방식**: `DELETE`
* **설명**: 아직 완료되지 않은 작업을 취소합니다. 본 사이트 ComfyUI의 경우 노드가 중지되었고 아직 영상이 출력되지 않았음이 확인된 경우에만 동결된 선차감 금액을 환불합니다. 이미 생성에 성공한 경우 취소는 실패하며 정상 과금됩니다. Volcengine Ark는 네이티브 `DELETE /api/v3/contents/generations/tasks/{task_id}`를 사용하세요.

```bash
curl -X DELETE https://{{domain}}/v1/video/generations/video_task_abc123xyz789 \
  -H "Authorization: Bearer sk-your_token"
```

### 4. 멀티모달 이미지(`images`) 이미지 타입 지정 안내
「이미지 기반 비디오 생성」 또는 「다중 이미지 참조 비디오」를 수행할 때 게이트웨이는 매우 유연한 OpenAI 호환 멀티모달 인터페이스를 제공합니다. `images`(또는 `image_urls`) 매개변수를 통해 1장 이상의 이미지를 전달할 수 있으며, 다음 두 가지 방식으로 비디오 생성에서의 이미지 역할(첫 프레임, 마지막 프레임, 참조 이미지 등)을 지정할 수 있습니다:

#### ① 스마트 수량 추론 모드 (미니멀 모드)
**순수 이미지 URL 문자열 목록**만 전달하면 게이트웨이가 전달된 이미지 수에 따라 타입을 자동으로 지능형 추론합니다:
* **이미지를 1장만 전달**: 시스템이 자동으로 **비디오 첫 프레임(First Frame / Start Frame)**으로 인식합니다.
* **이미지를 정확히 2장 전달**: 첫 번째 이미지는 **비디오 첫 프레임**으로, 두 번째 이미지는 **비디오 마지막 프레임(Last Frame / End Frame)**으로 자동 인식합니다.
* **이미지를 3장 이상 전달**: 모두 **다중 이미지 참조 이미지(Reference Image)**로 자동 인식합니다.

*호출 예시:*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "화면이 첫 번째 이미지에서 두 번째 이미지의 고풍스러운 장면으로 부드럽게 전환된다",
  "images": [
    "https://example.com/first_frame.png",
    "https://example.com/last_frame.png"
  ]
}
```

#### ② 명시적 역할 선언 모드 (고급 모드)
이미지의 역할을 정밀하게 제어하거나 이미지를 1장만 전달할 때 마지막 프레임 또는 참조 이미지로 지정하려면 배열 요소를 **`role`(또는 `type`) 필드가 포함된 객체**로 작성하세요:
* **첫 프레임 지정**: `"role": "first_frame"` 또는 `"role": "first"`
* **중간 프레임 지정**: `"role": "middle_frame"` (다중 키프레임 생성 모드, 예: Kling 4.0)
* **마지막 프레임 지정**: `"role": "last_frame"`, `"role": "last"` 또는 `"role": "tail"` (`"last_frame"` 권장)
* **참조 이미지 지정**: `"role": "refer_image"` 또는 `"role": "reference_image"`

*호출 예시:*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "달려가는 허스키 한 마리",
  "images": [
    {
      "url": "https://example.com/dog_reference.png",
      "role": "reference_image"
    }
  ]
}
```
위의 역할 규칙에 따라 매개변수를 전달하면 됩니다.