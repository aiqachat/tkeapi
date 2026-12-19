# Gemini 이미지 생성

OpenAI 호환: `POST /v1/images/generations`. 공식 네이티브 경로: `POST /v1/models/{model}:generateContent` (`/v1beta/models/{model}:generateContent` 호환). [이미지 생성 API](https://ai.google.dev/gemini-api/docs/image-generation?hl=zh-cn)

---

## 1. 이미지 생성 작업 제출 코드 예시 (POST)

* **HTTP Method**: `POST`
* **요청 경로**: `https://{{domain}}/v1/images/generations`
* **인증 헤더**: `Authorization: Bearer sk-your_token`

### A. 기본 텍스트 투 이미지 (비율 및 해상도 제어 포함)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "햇살이 비추는 일본식 정원, 흩날리는 벚꽃잎, 맑은 연못, 극도로 세밀한 빛과 그림자 효과, 신카이 마코토 애니메이션 스타일",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. 이미지 투 이미지 (Image-to-Image) / 참조 이미지 생성

Gemini 이미지 엔진은 직접 연결되는 웹 이미지 URL 또는 `data:image/png;base64,...` 데이터를 전달하여 이미지 투 이미지 또는 다중 이미지 참조 생성을 수행할 수 있습니다.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "화면 속 이 고양이를 더욱 SF 스타일로 그리고, 빛나는 기계 눈을 추가한 실사풍 사이버펑크 스타일",
    "image": "https://example.com/assets/my_cat.png",
    "ratio": "1:1",
    "resolution": "1k",
    "response_format": "url"
  }'
```

### C. 다중 이미지 참조 생성

여러 장의 참조 이미지를 전달할 때는 `image_urls` 배열(또는 `image` 배열)을 사용할 수 있습니다. 캐릭터 + 배경, 스타일 + 피사체 등 다중 에셋 합성에 적합합니다.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "첫 번째 이미지의 캐릭터 외형과 두 번째 이미지의 카페 배경을 참고하여 통일된 일러스트 스타일과 따뜻한 자연광으로 연출",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/cafe_scene.png"
    ],
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

Base64 혼합 전달도 지원합니다(URL과 배열로 조합 가능):

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "첫 번째 이미지의 인물을 두 번째 이미지의 배경에 배치하고 빛과 그림자를 일관되게 유지",
    "image": [
      "https://example.com/person.png",
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg..."
    ],
    "ratio": "1:1",
    "resolution": "1k"
  }'
```

### D. 검색 기반 이미지 생성 (Search Grounding)

웹 검색을 활성화하여 최신 시각 정보를 조회해 이미지 생성에 활용할 수 있습니다.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "투명 디스플레이를 갖춘 2026년 최신 플래그십 스마트폰의 콘셉트 디자인 이미지 제작",
    "google_search": true,
    "google_image_search": true,
    "ratio": "16:9",
    "resolution": "1k"
  }'
```

### E. 공식 네이티브 Gemini 형식 이미지 생성 호출 (POST /v1/models/{model}:generateContent)

클라이언트 프로그램(Google GenAI SDK, ComfyUI, 워크플로 플러그인 등)이 Google 공식 네이티브 요청 구조를 사용하는 경우, 본 플랫폼 API 키로 공식 엔드포인트를 직접 호출하면 됩니다:

```bash
curl -X POST https://{{domain}}/v1/models/gemini-3-pro-image:generateContent \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [
          { "text": "햇살이 비추는 일본식 정원, 흩날리는 벚꽃잎, 극도로 세밀한 빛과 그림자 효과, 신카이 마코토 애니메이션 스타일" }
        ]
      }
    ],
    "generationConfig": {
      "imageConfig": {
        "aspectRatio": "16:9",
        "imageSize": "1K"
      },
      "responseModalities": [
        "IMAGE"
      ]
    }
  }'
```

---

## 2. 전체 매개변수 사전 설명

| 매개변수 | 타입 | 필수 | 기본값 | 설명 및 제한 사항 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **예** | - | 예: `gemini-3.1-flash-image-preview`. |
| `prompt` | `string` | **예** | - | 이미지 프롬프트 설명. |
| `image` | `string / array` | 아니오 | - | 참조 이미지 URL 또는 Base64 (단일 또는 배열). |
| `image_urls` | `array` | 아니오 | - | 다중 이미지 참조 URL 배열. `image`와 둘 중 하나를 선택하며, 다중 이미지 시 이 필드를 권장합니다. |
| `ratio` | `string` | 아니오 | `"1:1"` | 가로세로 비율: `"1:1"` / `"3:4"` / `"4:3"` / `"9:16"` / `"16:9"`. `size`보다 우선 적용. |
| `resolution` | `string` | 아니오 | `"1k"` | 해상도 등급: `"1k"` / `"2k"` / `"4k"`. `size`보다 우선 적용. |
| `size` | `string` | 아니오 | - | 호환 표기: 콜론 포함(예: `"16:9"`)은 비율을 의미하며, 콜론 미포함(예: `"1k"`)은 해상도를 의미합니다. **`"1024x1024"` 같은 픽셀 값은 전달하지 마세요**. |
| `response_format` | `string` | 아니오 | `"url"` | `"url"` 또는 `"b64_json"`. |
| `n` | `integer` | 아니오 | `1` | 생성할 이미지 수. |
| `google_search` | `boolean` | 아니오 | `false` | `true` 활성화 / `false` 비활성화 (Google 웹 검색). |
| `google_image_search` | `boolean` | 아니오 | `false` | `true` 활성화 / `false` 비활성화 (이미지 검색 보조). |

---

## 3. 반환 결과 예시 (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_gemini_garden.png"
    }
  ]
}
```
