# MAGI-2 비디오 생성

Sand.ai 오디오·비디오 동시 생성 모델 `magi-2`는 **1080p 화질, 4–30초 정수 길이 및 기본 동기 오디오 생성**을 지원하며 텍스트, 시작/끝 프레임, 이미지·비디오·오디오 멀티모달 참조를 지원합니다.

* **OpenAI 호환**: 생성 `POST /v1/video/generations`, 조회 `GET /v1/video/generations/{task_id}` (또는 `/v1/tasks/{task_id}`)
* **Sand.ai 공식 네이티브**: 생성 `POST /v2/generations`, 조회 `GET /v2/generations/{id}`
* **Sand.ai Ark 호환**: 생성 `POST /compatible/ark/api/v3/contents/generations/tasks`, 조회 `GET /compatible/ark/api/v3/contents/generations/tasks/{id}` (예시는 **[MAGI-2 네이티브]({{doc:magi-native}})** 참고)

> [!NOTE]
> * **기본 사양**: 해상도 `1080p` 고정(총 픽셀 면적 ≈ `1920×1080` 기준 환산), 길이 `4`–`30`초 정수 또는 `-1` 자동 선택(기본 `5`), `generate_audio` / `generateAudio` 기본 `true`.
> * **참조 미디어**: 공개 `https://` URL만 허용(이미지 ≤ 10장, 비디오 ≤ 5개·합계 ≤ 30초, 오디오 ≤ 5개·합계 ≤ 30초).
> * **프레임 제어 vs 다중 참조**: `images`에 단일 이미지 또는 `role: "first_frame"` / `"last_frame"`을 지정하면 프레임 제어, 2장 이상의 순수 URL(또는 `role: "reference_image"`)은 다중 참조로 처리됩니다.
> * **`watermark` 전송 금지**: 공식 프로토콜은 `watermark`를 거부하며 완료 시 무인증 직링크를 반환합니다.

---

## 1. 작업 생성 (POST)

* **POST**: `https://{{domain}}/v1/video/generations`
* **인증 헤더**: `Authorization: Bearer sk-your_token_here`

### A. 텍스트 투 비디오
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "비 내리는 밤 사이버펑크 도쿄 거리, 젖은 아스팔트에 네온사인이 반사되고 카메라가 천천히 전진하며 빗소리와 먼 도시 소음이 들림",
    "duration": 5,
    "ratio": "16:9",
    "resolution": "1080p",
    "generate_audio": true
  }'
```

### B. 시작 / 끝 프레임 제어
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "고요한 새벽 설산에서 황금빛 노을 구름바다로 부드럽게 전환되며 카메라가 천천히 상승하고 잔잔한 바람 소리가 퍼짐",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "duration": 8,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

### C. 멀티모달 참조 (이미지 / 비디오 / 오디오)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "참조 이미지의 캐릭터 외형과 참조 비디오의 카메라 움직임을 유지하며 해변 나무 데크를 걷고 참조 오디오의 멜로디를 결합",
    "images": ["https://example.com/character_1.png", "https://example.com/scene_ref.png"],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/bgm_ref.mp3"],
    "duration": 10,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

---

## 2. 결과 조회 (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/task_01jxyz... \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 파라미터 설명

| OpenAI 호환 | Sand.ai 네이티브 (`/v2/generations`) | Ark 호환 (`/compatible/ark/...`) | 타입 | 필수 | 기본값 | 설명 및 제한 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `model` | `string` | **필수** | - | 모델 ID(예: `magi-2`). |
| `prompt` | `parts[type="text"].text` | `content[type="text"].text` | `string` | 조건부 | - | 장면 및 동작 프롬프트(최대 15,000자; 텍스트 생성 시 필수, 이미지/참조 포함 공식 Ark는 선택이나 일부 릴레이는 필수). |
| `images` / `image_urls` | `parts[type="reference_image"].image.url` | `content[type="image_url"]` (`role: "first_frame" \| "last_frame" \| "reference_image"`) | `array` | 선택 | - | 참조 이미지 URL 또는 `{url, role}` 객체 배열(최대 10장; 1장=첫 프레임, `first_frame` / `last_frame` / `reference_image` 지정 가능, 2장 이상 URL=다중 참조). |
| `videos` | `parts[type="reference_video"].video.url` | `content[type="video_url"].video_url.url` | `array` | 선택 | - | 참조 비디오 URL(최대 5개; 개당 2~30초, 총 ≤ 30초). |
| `audios` | `parts[type="reference_audio"].audio.url` | `content[type="audio_url"].audio_url.url` | `array` | 선택 | - | 참조 오디오 URL(최대 5개; 총 ≤ 30초). |
| `duration` | `duration` | `duration` | `integer` | 선택 | `5` | 영상 길이(초, `4`~`30` 정수 또는 `-1` 자동 선택). |
| `ratio` | `aspectRatio` | `ratio` | `string` | 선택 | `"16:9"` | 화면 비율: `"21:9"`, `"16:9"`, `"4:3"`, `"1:1"`, `"3:4"`, `"9:16"`, `"adaptive"`(네이티브는 `w:h` 지원). |
| `resolution` | `resolution` | `resolution` | `string` | 선택 | `"1080p"` | 출력 해상도(`"1080p"` 전용; 등가 픽셀 면적으로 환산, 예: `21:9` 약 `2206×946`). |
| `generate_audio` | `generateAudio` | `generate_audio` | `boolean` | 선택 | `true` | `true` 오디오 생성 / `false` 무음. |
| `enhance_prompt` | `enhancePrompt` | `enhance_prompt` | `boolean` | 선택 | `false` | `true` 활성화 / `false` 비활성화 (프롬프트 자동 향상). |
| `seed` | `seed` | `seed` | `integer` | 선택 | `-1` | 난수 시드(`-1` 랜덤 또는 `0`~`4294967295`). |
| - | - | `omni_reference_task_type` | `string` | 선택 | - | 멀티모달 참조 작업 모드(Ark 선택 사항, 예: `"auto"`). |
| `safety_identifier` | `safetyIdentifier` | `safety_identifier` | `string` | 선택 | - | 최종 사용자 안전 식별자(공백 없는 인쇄 가능 ASCII 1–64자, 조회 시 그대로 반환). |

---

## 4. 응답 예시

```json
{
  "id": "task_01jxyz1234567890",
  "object": "video.generation",
  "status": "completed",
  "created": 1796378400,
  "data": [{ "url": "https://cdn.example.com/videos/magi2_output.mp4" }]
}
```
