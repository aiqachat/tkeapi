# Kling 이미지 생성

OpenAI 호환: `POST /v1/images/generations`. 네이티브 경로: `/v1/images/generations`, `/v1/images/omni-image`.

---

## 1. 이미지 생성 작업 제출 코드 예시 (POST)

* **HTTP Method**: `POST`
* **요청 경로**: `https://{{domain}}/v1/images/generations`
* **인증 헤더**: `Authorization: Bearer sk-your_token`

### A. 기본 텍스트 투 이미지 (비율 제어 및 네거티브 프롬프트 포함)

비율, 해상도 및 네거티브 프롬프트를 지정하여 생성 결과를 제어할 수 있습니다.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "번화한 도심 거리, 비 오는 밤 젖은 노면에 반사되는 네온 불빛, 실사 SF 스타일, 시네마틱 저조도 표현, 4K 해상도",
    "negative_prompt": "저화질, 흐릿함, 붕괴, 왜곡, 추함",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. 이미지 투 이미지 및 주체 다중 이미지 참조 (Image-to-Image / Subject Image)

`image` / `image_urls`를 전달하여 이미지 투 이미지 또는 주체 참조를 수행할 수 있습니다(1장은 이미지 투 이미지, 여러 장은 주체 참조).
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "첫 번째 이미지의 카툰 캐릭터 디자인을 배경에 자연스럽게 녹여 다시 그리고 포즈는 일관되게 유지",
    "image_urls": [
      "https://example.com/assets/cartoon_char.png",
      "https://example.com/assets/background_scene.png"
    ],
    "ratio": "3:4",
    "n": 1
  }'
```

---

## 2. 전체 매개변수 사전 설명

| 매개변수 | 타입 | 필수 | 기본값 | 설명 및 제한 사항 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **예** | - | 이미지 생성 모델, 예: `kling-v3-omni`. |
| `prompt` | `string` | **예** | - | 화면 묘사 프롬프트, 최대 2,000자. |
| `negative_prompt` | `string` | 아니오 | - | 네거티브 프롬프트. |
| `ratio` / `aspect_ratio` | `string` | 아니오 | `"1:1"` | 화면 비율. 선택 가능: `"1:1"`, `"16:9"`, `"9:16"`, `"4:3"`, `"3:4"`. |
| `resolution` / `size` | `string` | 아니오 | `"1k"` | 해상도 등급: `"1k"` / `"2k"`. |
| `image` | `string / array` | 아니오 | - | 참조 이미지 URL (문자열 또는 배열). |
| `image_urls` | `array` | 아니오 | - | 참조 이미지 URL 배열. |
| `n` | `integer` | 아니오 | `1` | 생성 장수, 보통 `1`–`4`. |
| `watermark` | `boolean` | 아니오 | `false` | `true` 워터마크 추가 / `false` 미추가. |
| `response_format` | `string` | 아니오 | `"url"` | `"url"` 또는 `"b64_json"`. |

---

## 3. 반환 결과 예시 (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_kling_city.png"
    }
  ]
}
```
