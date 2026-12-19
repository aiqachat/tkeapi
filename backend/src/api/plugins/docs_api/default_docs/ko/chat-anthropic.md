# 대화 메시지 (Anthropic)

Anthropic 호환 경로: `POST /v1/messages`. Anthropic SDK나 네이티브 프로토콜을 연동한 서비스에 적합합니다. [Messages API](https://docs.anthropic.com/en/api/messages)

* **경로**: `https://{{domain}}/v1/messages`
* **인증**: `x-api-key: sk-your_token_here`
* **필수 Header**: `anthropic-version: 2023-06-01`
* **`max_tokens`**: 필수

멀티모달 입력 시 `content`는 배열이며, 이미지는 `type: image`를 사용하고 **base64만 지원**합니다(`source.type = base64`). URL은 지원하지 않습니다.

---

## 1. 순수 텍스트

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "안녕하세요, 자기소개를 한 문장으로 해 주세요."}
    ]
  }'
```

---

## 2. 멀티모달: 이미지 + 텍스트 (Base64)

`data`는 **순수 base64**여야 합니다(`data:image/...;base64,` 접두사를 포함하지 마세요).

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/jpeg",
              "data": "<raw-base64>"
            }
          },
          { "type": "text", "text": "이 이미지에는 무엇이 있나요? 간단히 설명해 주세요." }
        ]
      }
    ]
  }'
```

`media_type`: `image/jpeg`, `image/png`, `image/gif`, `image/webp`.

---

## 3. 멀티모달: 다중 이미지 비교

여러 개의 base64 `image`를 이어서 추가하고 마지막에 `text`를 배치합니다:

```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token_here" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-opus-4-6",
    "max_tokens": 1024,
    "messages": [
      {
        "role": "user",
        "content": [
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-a>"
            }
          },
          {
            "type": "image",
            "source": {
              "type": "base64",
              "media_type": "image/png",
              "data": "<raw-base64-b>"
            }
          },
          { "type": "text", "text": "이 두 이미지의 차이점을 비교해 주세요." }
        ]
      }
    ]
  }'
```

---

## 4. 주요 매개변수

| 매개변수 | 타입 | 필수 | 설명 |
| :--- | :--- | :--- | :--- |
| `model` | string | 예 | Claude 모델 ID |
| `messages` | array | 예 | `content`: 문자열 또는 `[text / image(base64)]` |
| `max_tokens` | integer | 예 | 최대 생성 토큰 수 |
| `stream` | boolean | 아니오 | `true` 스트리밍 반환(SSE) / `false` 일괄 반환(기본값 `false`) |
| `temperature` | number | 아니오 | 0~1 |
| `system` | string | 아니오 | 시스템 프롬프트 (messages 내부가 아닌 최상위 필드) |

SDK: 공식 `anthropic` 라이브러리에서 `base_url="https://{{domain}}"`(자동으로 `/v1` 결합)로 설정하고 `api_key`에 본 플랫폼 Token을 입력합니다.

> OpenAI 호환 채팅(`/v1/chat/completions`)은 메뉴 「채팅 Chat」을 참고하세요.
