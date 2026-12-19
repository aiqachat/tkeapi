# GPT 이미지 생성

이 가이드의 호출 예시는 **OpenAI Images 공식 사양**을 따릅니다. 엔드포인트와 매개변수는 OpenAI 공식 사양과 **100% 완벽하게 호환**되므로, OpenAI 공식 SDK(Python / Node.js `openai` 라이브러리 등)나 네이티브 매개변수로 직접 호출할 수 있으며, 플랫폼이 제공하는 확장 기능(웹 이미지 URL 직접 전달, 다중 이미지 참조 배열 등)을 통해 기존 비즈니스 로직을 변경하지 않고도 빠르게 연동할 수 있습니다.

공식 문서 참고: [이미지 생성 API (Generate)](https://developers.openai.com/api/reference/resources/images/methods/generate?site_locale=en), [이미지 편집 API (Edit)](https://developers.openai.com/api/reference/resources/images/methods/edit?site_locale=en).

---

## 1. 기본 호출 주소 (Endpoint)

* **텍스트 투 이미지 (Generations)**: `POST https://{{domain}}/v1/images/generations`
* **이미지 편집 및 인페인팅 (Edits)**: `POST https://{{domain}}/v1/images/edits`
* **인증 방식**: `Authorization: Bearer sk-your_token`
* **요청 형식**: `application/json` (권장, 웹 이미지 URL 직접 전달 지원) 또는 `multipart/form-data` (공식 바이너리 파일 직접 업로드)

---

## 2. 추천 주요 모델 (Models)

| 모델 ID | 특징 및 포지셔닝 | 추천 사용 시나리오 |
| :--- | :--- | :--- |
| `gpt-image-2.5-flare` | **주력 추천 모델**. 가장 빠른 속도, 최적의 비용, 섬세한 화질 및 뛰어난 프롬프트 준수 능력 | 프로덕션 환경의 기본 우선 선택, 고동시성 생성, 일상 이미지 제작 및 인터랙티브 앱에 적합 |
| `gpt-image-2.5-sunburst` | **플래그십 고정밀 모델**. 초대형 연산 성능, 극한의 디테일 및 정점에 달한 복잡한 장면 구도 표현력 | 상업용 시각 디자인, 포스터 인쇄, 복잡한 장면 및 미세 질감에 대한 요구가 엄격한 시나리오 |
| `gpt-image-2` | 뛰어난 하위 호환성을 갖춘 이전 세대 클래식 기반 모델 | 기존 레거시 워크플로 및 구형 비즈니스 시스템과의 호환 |

---

## 3. 해상도 표준 빠른 참조표 (Size & Aspect Ratio)

이 엔드포인트는 공식 표준 비율과 사용자 지정 크기를 지원하므로 개발자는 아래 표준 해상도를 직접 사용할 수 있습니다(배수를 수동으로 계산할 필요 없음):

| 비율 유형 | 가로세로 비율 | 1K 표준 화질 (기본 권장) | 2K 고화질 | 4K 초고화질 (최상급 화질) | 주요 활용 시나리오 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **정사각형** | `1:1` | `1024x1024` | `2048x2048` | `2880x2880` | 프로필 사진, 제품 대표 이미지, 정방형 디자인 |
| **가로 와이드/동영상** | `16:9` | `1280x720` | `2048x1152` | `3840x2160` | PC 배경화면, 가로 동영상 썸네일, 프레젠테이션 |
| **세로 모바일/포스터** | `9:16` | `720x1280` | `1152x2048` | `2160x3840` | 모바일 배경화면, 숏폼 커버, 세로 포스터 |
| **표준 가로 비율** | `4:3` | `1024x768` | `2048x1536` | `3264x2448` | 태블릿 화면, 전통적인 가로형 디스플레이 |
| **표준 세로 비율** | `3:4` | `768x1024` | `1536x2048` | `2448x3264` | 이커머스 상세 페이지, SNS 카드 뉴스 이미지 |
| **DSLR 가로 사진 비율** | `3:2` | `1536x1024` | `2048x1360` | `3504x2336` | 전문 사진 일러스트, 화보 양면 레이아웃 |
| **DSLR 세로 사진 비율** | `2:3` | `1024x1536` | `1360x2048` | `2336x3504` | 인물 화보 사진, 도서 표지 |
| **시네마틱 울트라와이드** | `21:9` | `1344x576` | `2016x864` | `3840x1648` | 시네마 스코프 와이드 배너, 울트라와이드 배경화면 |
| **적응형 구도** | `auto` | 프롬프트 의미에 따라 모델이 최적의 크기를 지능적으로 추론 | - | 범용 자유 창작 |

> [!TIP]
> **사용자 지정 해상도 규칙**: 다음 조건을 충족하는 임의의 `WIDTHxHEIGHT`(예: `1536x864`) 전달을 지원합니다:
> 1. **16의 배수**: 너비와 높이 모두 반드시 16의 정수배여야 합니다;
> 2. **가로세로 비율 제한**: 긴 변과 짧은 변의 비율이 `1:3`에서 `3:1` 사이여야 합니다(즉 `0.33 <= W/H <= 3.0`);
> 3. **총 픽셀 수 범위**: 총 픽셀 수는 `[655,360, 8,294,400]` 범위 내여야 하며, 한 변 최대 지원 크기는 `3840`입니다(`2560x1440`을 초과하는 4K급 연산은 소요 시간이 다소 길어집니다).

---

## 4. 핵심 요청 매개변수 설명

| 매개변수명 | 타입 | 필수 | 기본값 | 상세 기능 설명 및 권장 값 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **예** | - | 모델 이름, `gpt-image-2.5-flare`, `gpt-image-2.5-sunburst` 권장 (이전 버전은 `gpt-image-2`) |
| `prompt` | `string` | **예** | - | 화면 내용, 시각 예술 스타일, 구도 및 환경 디테일 설명 (최대 약 32,000자) |
| `size` | `string` | 아니오 | `auto` | 출력 해상도, 위 표의 프리셋(예: `1024x1024`, `3840x2160`) 또는 규격에 맞는 사용자 지정 크기 전달 가능 |
| `quality` | `string` | 아니오 | `auto` | **화질 등급 단계**:<br>• `auto`: 지능형 자동 선택 (기본값);<br>• `low`: 저비용 고속 생성, 콘셉트 스케치 및 빠른 검증에 적합;<br>• `medium`: 균형 잡힌 일상 인터랙션;<br>• `high`: 프로덕션 권장 등급, 풍부하고 자연스러운 디테일;<br>• `xhigh` / `max`: **GPT-Image-2.5 전용 최상급 화질**, 극도로 사실적인 빛·접사·미세 모발 및 복합 재질 표현으로 상업 인쇄에 적합. |
| `background` | `string` | 아니오 | `auto` | **배경 투명도 제어**:<br>• `auto`: 자동 인식 (기본값);<br>• `transparent`: **투명 배경 이미지 생성** (누끼 작업 불필요), **반드시 `output_format="png"` 또는 `"webp"`와 함께 사용해야 함**;<br>• `opaque`: 불투명한 실체 배경 장면 강제. |
| `output_format` | `string` | 아니오 | `png` | **이미지 인코딩 형식**: `png`(무손실/투명 지원), `webp`(최신 고압축/투명 지원), `jpeg`(표준 손실/투명 미지원) |
| `output_compression` | `integer` | 아니오 | `100` | **이미지 압축률**: `0` ~ `100`, `webp` 또는 `jpeg`에만 적용되며 값이 작을수록 파일 용량이 가벼워짐 |
| `moderation` | `string` | 아니오 | `auto` | **콘텐츠 심의 안전 정책**: `auto`(표준 공식 안전 필터) 또는 `low`(필터 완화, 특정 예술 창작이나 의료 인체 구조에 대한 오탐 차단 감소) |
| `n` | `integer` | 아니오 | `1` | 한 번에 생성할 이미지 장수 (`1` ~ `10`) |
| `response_format` | `string` | 아니오 | `url` | **반환 형식**: `url`(게이트웨이 호스팅 이미지 링크) 또는 `b64_json`(Base64 인코딩 데이터). 게이트웨이가 업스트림으로 전달 시 자동 적응하며, 사용자가 지정한 이 매개변수에 따라 이미지 URL 또는 Base64를 반환 |
| `image` | `file / string / array` | 아니오 | - | **`/v1/images/edits` 전용**: 편집 대상 원본 이미지 및 참조 이미지. **단일 또는 다중 이미지 지원** (최대 16장):<br>• **단일 이미지**: 단일 이미지 URL 문자열 또는 단일 Form-Data 파일 전달;<br>• **다중 이미지**: 이미지 URL 배열 전달(예: `["https://...", "https://..."]`) 또는 `-F "image=@file1" -F "image=@file2"`를 여러 번 지정;<br>• 호환 별칭: `images` 또는 `image_urls` 배열도 함께 호환. |
| `mask` | `file / string` | 아니오 | - | **`/v1/images/edits` 전용**: 편집 마스크. Alpha 투명 채널을 포함한 PNG 이미지여야 하며, 투명 영역(Alpha=0)이 부분 다시 그리기 대상 영역이 됨 |

---

## 5. 텍스트 투 이미지 주요 실전 시나리오 (Text-to-Image)

### A. 기본 빠른 연동 (초간단 호출)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "붉은 화성 표면에 서 있는 미니멀리즘 스타일의 우주비행사, 광활하고 장엄한 밤하늘과 은하수 배경",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. 4K 초고화질 배경화면급 생성 (16:9 + 최상급 max 화질)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-sunburst",
    "prompt": "비 오는 밤 미래 사이버펑크 대도시, 젖은 거리에 반사되는 네온 불빛, 고층 빌딩 사이를 누비는 비행선, 초고해상도의 극도로 정교한 디테일",
    "size": "3840x2160",
    "quality": "max",
    "output_format": "png",
    "n": 1
  }'
```

### C. 누끼 불필요 순수 투명 배경 이미지 (Transparent Background)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "입체 질감의 반투명 유리 폴더 아이콘, 미니멀한 모던 UI 디자인, 깔끔한 외곽선, 그림자와 잡티 없는 완전 투명 배경",
    "size": "1024x1024",
    "background": "transparent",
    "output_format": "png"
  }'
```

---

## 6. 이미지 편집 및 인페인팅 전체 기능 (Image Edits)

JSON 웹 이미지 직접 전달(파일 다운로드 불필요)과 공식 Form-Data 파일 직접 업로드를 모두 지원합니다.

### A. 단일 / 다중 이미지 JSON 편집 (이미지 URL 직접 전달, 최대 16장)

단일 이미지는 하나의 URL 문자열을 전달하고, 다중 이미지는 URL 배열을 전달하여 다중 이미지 합성 및 스타일 전이를 수행할 수 있습니다:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": [
      "https://example.com/assets/character.png",
      "https://example.com/assets/cyberpunk_style.png"
    ],
    "prompt": "인물의 고유한 특징과 얼굴은 그대로 유지하면서 두 번째 이미지의 미래 사이버펑크 스타일과 의상에 자연스럽게 융합",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. 부분 마스크 영역 인페인팅 (Mask Inpainting)

`mask`로 투명 마스크 이미지를 지정하면 투명 채널(Alpha=0) 부분이 다시 그려져 교체되는 영역이 됩니다:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/my_avatar.png",
    "mask": "https://example.com/assets/mask_face.png",
    "prompt": "마스크로 지정된 얼굴 영역에 멋진 반사형 에비에이터 선글라스를 씌우고 사실적인 빛과 그림자 유지",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### C. 공식 Form-Data (로컬 바이너리 파일 직접 업로드)

단일 `-F "image=@file.png"` 또는 다중 `-F "image=@file1.png" -F "image=@file2.png"` 직접 전달을 지원합니다:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/my_avatar.png" \
  -F "mask=@/path/to/mask_face.png" \
  -F "prompt=마스크로 지정된 영역에 멋진 선글라스를 추가하고 사실적인 빛과 그림자 유지" \
  -F "size=1024x1024" \
  -F "quality=high" \
  -F "n=1"
```

---

## 7. 반환 예시 (200 OK)

### 기본 URL 반환 형식:
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_astronaut_gptimage25.png"
    }
  ]
}
```

### Base64 반환 형식 (요청에 `"response_format": "b64_json"` 전달 시):
```json
{
  "created": 1719441600,
  "data": [
    {
      "b64_json": "iVBORw0KGgoAAAANSUhEUgAABAAAAAQACAIAAAD..."
    }
  ]
}
```
