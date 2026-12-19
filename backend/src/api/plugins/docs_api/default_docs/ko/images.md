# 이미지 생성 및 편집 인터페이스

OpenAI 호환 이미지 생성 인터페이스입니다. 아래 매개변수와 예시에 따라 호출하면 됩니다.

### 1. 이미지 생성 (Image Generations)
* **경로**: `/v1/images/generations`
* **요청 메서드**: `POST`

#### 주요 요청 매개변수 설명
| 매개변수명 | 타입 | 필수 여부 | 설명 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 예 | 이미지 생성 모델명, 예: `gpt-image-2.5-flare` (OpenAI), `doubao-seedream-5-0-flash-260915` (Volcengine), `qwen-image-3.0-pro` (Alibaba Qwen) |
| `prompt` | `string` | 예 | 화면을 묘사하는 텍스트 프롬프트 |
| `n` | `integer` | 아니오 | 생성할 이미지 수 (기본값 `1`. 참고: Volcengine Seedream 5.0 Flash / Pro는 단일 이미지 `n=1`만 지원하며, 연속 그룹 이미지는 `seedream-5.0-lite` 또는 4.5를 사용해야 함) |
| `size` | `string` | 아니오 | 픽셀 크기(예: `1024x1024`, `1536x1024`, `1024x1536`, `auto`), `resolution`과 둘 중 하나 선택 |
| `resolution` | `string` | 아니오 | 해상도 등급: `1k` / `2k` / `4k`(모델별 지원), `size`와 둘 중 하나 선택 |
| `response_format` | `string` | 아니오 | `url`(기본값) 또는 `b64_json`. 게이트웨이가 업스트림에 자동 적응하여 지정된 형식대로 이미지 URL 또는 Base64 데이터를 반환 |
| `output_format` | `string` | 아니오 | 이미지 포맷: `png` / `jpeg` / `webp` |
| `watermark` | `boolean` | 아니오 | `true` 워터마크 추가 / `false` 미추가(미전달 시 모델 기본값) |
| `web_search` | `boolean` | 아니오 | `true` 활성화 / `false` 비활성화(웹 검색; 기본값 `false`, Volcengine/Gemini 등 적용) |
| `ratio` | `string` | 아니오 | 화면 비율: `1:1` / `16:9` / `9:16` / `4:3` / `3:4` / `3:2` / `2:3` / `21:9`(Gemini/Kling 등 적용) |
| `image` | `string / array` | 아니오 | 이미지 투 이미지 참조 이미지 URL 또는 URL 배열 (OpenAI 프로토콜 확장, 웹 이미지 링크를 직접 전달 가능하며 단일 또는 다중 지원) |
| `image_urls` | `array` | 아니오 | 이미지 투 이미지 참조 이미지 URL 배열. 여러 참조 이미지를 지정할 때 사용하며 반드시 배열 형식이어야 함 |

> Alibaba Qwen 이미지(`qwen-image-3.0-pro`)에 대한 자세한 내용은 **[Qwen 이미지 생성]({{doc:wan-image}})**을 참고하세요.

#### Curl 이미지 생성 호출 예시 (텍스트 투 이미지)
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "우주를 유영하는 우주비행사 고양이, 실사 사이버펑크 스타일",
    "size": "1024x1024",
    "n": 1
  }'
```

#### 반환 예시 (이미지 URL 직접 반환)
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_abc123.png"
    }
  ]
}
```

### 2. 이미지 편집 및 인페인팅 (Image Edits)
* **경로**: `/v1/images/edits`
* **요청 메서드**: `POST`

원본 이미지(`Image`)와 마스크(`Mask`)를 프롬프트와 함께 전달하여 부분 지우기 및 다시 그리기를 수행할 수 있습니다. 다음 두 가지 매개변수 전달 방식을 모두 지원합니다:

#### A. 초간단 JSON 전달 방식 (웹 이미지 URL 직접 전달)
이는 게이트웨이가 개발을 간소화하기 위해 추가로 확장한 기능입니다. 번거로운 multipart 파일 스트림 업로드를 처리할 필요 없이 JSON Payload에 이미지의 웹 URL을 직접 전달할 수 있습니다.
*호출 예시:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/base_image.png",
    "mask": "https://example.com/assets/mask_image.png",
    "prompt": "마스크로 지정된 영역에 빨간 니트 비니를 추가하고 배경 환경과 빛 및 그림자가 일관되게 유지",
    "size": "1024x1024",
    "n": 1
  }'
```

#### B. OpenAI 표준 Form-Data 전달 방식 (로컬 바이너리 파일 업로드)
OpenAI 공식 네이티브 사양과 100% 호환되며, 클라이언트에서 로컬 이미지를 직접 업로드하는 시나리오에 적합합니다.
*호출 예시:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/base_image.png" \
  -F "mask=@/path/to/mask_image.png" \
  -F "prompt=마스크로 지정된 영역에 빨간 니트 비니를 추가하고 배경 환경과 빛 및 그림자가 일관되게 유지" \
  -F "size=1024x1024" \
  -F "n=1"
```

### 3. 이미지 투 이미지 (Image-to-Image) 및 다중 이미지 참조 생성
`image` 또는 `image_urls`를 통해 참조 이미지를 전달하여 이미지 투 이미지 / 다중 이미지 참조를 수행할 수 있습니다(`role`과 `type`은 동일):

* **단일 이미지 투 이미지** (이미지 1장만 전달):
  단일 참조 이미지로 사용하여 이미지 투 이미지를 생성합니다.
  *호출 예시:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "이 고양이의 털 색상을 황금빛 노란색으로 변경, 실사 스타일",
    "image": "https://example.com/assets/cat.png"
  }
  ```

* **다중 이미지 / 주체 참조 생성** (여러 이미지 전달):
  다중 이미지 참조 / 주체 참조로 사용됩니다.
  *호출 예시:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "첫 번째 이미지의 캐릭터를 두 번째 이미지의 사이버펑크 거리 풍경에 자연스럽게 녹여내기",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/background.png"
    ]
  }
  ```

* **명시적 이미지 역할 선언 (선택 사항)**:
  이미지의 용도를 정확하게 지정하려면 `role` 또는 동등한 `type` 필드를 가진 객체 형태로 요소를 전달할 수 있습니다:
  *호출 예시:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "첫 번째 이미지의 인물을 참고하여 장면을 다시 그리기",
    "image_urls": [
      {
        "url": "https://example.com/character.png",
        "type": "reference_image"
      }
    ]
  }
  ```
