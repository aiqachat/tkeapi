# Qwen 이미지 생성

OpenAI 호환: `POST /v1/images/generations`. 네이티브 경로: `/api/v1/services/aigc/multimodal-generation/generation`. [이미지 생성 API](https://help.aliyun.com/zh/model-studio/qwen-image-generation-and-editing-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_2_0_0.4ef45598uDMl78)

> 모델 ID는 플랫폼의 「오픈 모델 목록」을 기준으로 합니다. OpenAI 호환 경로에서는 **`prompt` + `image` / `image_urls`**를 사용하세요. `messages`, `style`, `quality`는 지원하지 않습니다.

---

## 1. OpenAI 호환 연동 (POST)

* **경로**: `https://{{domain}}/v1/images/generations`
* **인증**: `Authorization: Bearer sk-your_token`

### A. 텍스트 기반 이미지 생성

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "사이버펑크 도시 야경, 네온 불빛 반사, 초고화질 실사, 시네마틱 구도",
    "size": "1024*1024",
    "n": 1,
    "response_format": "url"
  }'
```

### B. 단일 이미지 참조 / 이미지 기반 이미지 생성

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "참조 이미지 속 인물이 도서관 창가에 서서 멀리 바라보고 있다, 시네마틱 자연광",
    "image": "https://example.com/assets/character_face.jpg",
    "size": "1024*1024",
    "n": 1
  }'
```

### C. 다중 이미지 참조 생성

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "이미지 1의 캐릭터 외형과 이미지 2의 배경 분위기를 참조한 통일된 일러스트 스타일, 따뜻한 자연광",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/scene.png"
    ],
    "size": "1280*720",
    "n": 2
  }'
```

### D. 네거티브 프롬프트

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "사이버펑크 도시 야경, 네온 불빛 반사, 초고화질 실사",
    "negative_prompt": "흐림, 저화질, 왜곡, 워터마크",
    "size": "1024*1024",
    "n": 1
  }'
```

---

## 2. OpenAI 호환 매개변수 사전

| 매개변수 | 타입 | 필수 | 설명 |
| :--- | :--- | :---: | :--- |
| `model` | `string` | 예 | 예: `qwen-image-3.0-pro` |
| `prompt` | `string` | 예 | 화면 묘사 |
| `negative_prompt` | `string` | 아니오 | 네거티브 프롬프트 |
| `image` | `string / array` | 아니오 | 참조 이미지 URL. 단일 문자열 또는 URL 배열 |
| `image_urls` | `array` | 아니오 | 다중 이미지 참조 URL 배열 (`image` 배열과 동일하며 둘 중 하나 선택) |
| `size` | `string` | 아니오 | 예: `1024*1024`, `1280*720`. `1024x1024`는 자동으로 `*`로 변환됨 |
| `n` | `integer` | 아니오 | 생성 매수, 기본값 `1` |
| `response_format` | `string` | 아니오 | `url`(기본값, 이미지 링크) 또는 `b64_json`(Base64 인코딩) |

---

## 3. Alibaba Bailian 네이티브 라우트 (요약)

| 기능 | 경로 |
| :--- | :--- |
| 이미지 제출 | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| 비동기 조회 | `GET /api/v1/tasks/{task_id}` |

이미 공식 `input` / `parameters` 구조가 포함된 경우 원본 그대로 전달됩니다. 비동기 작업에는 `X-DashScope-Async: enable` 헤더가 필요합니다.

---

## 4. 반환 예시 (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/qwen_img_1.png" },
    { "url": "https://example.com/output/qwen_img_2.png" }
  ]
}
```
