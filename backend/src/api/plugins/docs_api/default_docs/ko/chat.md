# 대화 완성 (Chat)

OpenAI 호환: `POST /v1/chat/completions`. 주요 대형 언어 모델(LLM)을 통합 연동할 수 있습니다.

* **경로**: `https://{{domain}}/v1/chat/completions`
* **인증**: `Authorization: Bearer sk-your_token_here`

멀티모달 입력 시 `content`를 문자열에서 배열로 변경하세요. 각 part의 `type`은 아래 예시를 참고하세요. 이미지/오디오/동영상 지원 여부는 선택한 모델에 따라 다릅니다.

---

## 1. 순수 텍스트

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "user", "content": "안녕하세요, 자기소개를 한 문장으로 해 주세요."}
    ],
    "stream": false
  }'
```

---

## 2. 멀티모달: 이미지 + 텍스트

`type: image_url`, `url`은 HTTP(S) 또는 `data:image/...;base64,...`를 지원합니다.

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "이 이미지에는 무엇이 있나요? 간단히 설명해 주세요." },
          {
            "type": "image_url",
            "image_url": { "url": "https://example.com/cat.jpg" }
          }
        ]
      }
    ]
  }'
```

여러 이미지를 전달할 때는 `image_url` part를 추가로 이어 붙이세요.

---

## 3. 멀티모달: 오디오 + 텍스트

두 가지 일반적인 작성 방식 (모델 기능에 따라 선택):

**A. OpenAI 스타일 `input_audio` (base64)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o-audio-preview",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "이 오디오는 무슨 내용인가요? 한국어로 요약해 주세요." },
          {
            "type": "input_audio",
            "input_audio": {
              "data": "<base64-audio>",
              "format": "wav"
            }
          }
        ]
      }
    ]
  }'
```

**B. URL 스타일 `audio_url` (일부 채널 지원)**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-audio-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "이 오디오를 받아쓰고 요약해 주세요." },
          {
            "type": "audio_url",
            "audio_url": { "url": "https://example.com/sample.wav" }
          }
        ]
      }
    ]
  }'
```

> 텍스트 음성 변환(TTS)은 별도 엔드포인트 `POST /v1/audio/speech`를 사용하며, 채팅 `messages` 멀티모달에 포함되지 않습니다.

---

## 4. 멀티모달: 동영상 + 텍스트 (일부 모델)

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-video-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "이 동영상의 주요 내용을 요약해 주세요." },
          {
            "type": "video_url",
            "video_url": { "url": "https://example.com/demo.mp4" }
          }
        ]
      }
    ]
  }'
```

---

## 5. 주요 매개변수

| 매개변수 | 타입 | 필수 | 설명 |
| :--- | :--- | :--- | :--- |
| `model` | string | 예 | 모델 ID |
| `messages` | array | 예 | `content`: 문자열 또는 `[text / image_url / input_audio / audio_url / video_url]` |
| `stream` | boolean | 아니오 | `true` 스트리밍 반환(SSE) / `false` 일괄 반환(기본값 `false`) |
| `temperature` | number | 아니오 | 0~2 |
| `max_tokens` | integer | 아니오 | 최대 생성 토큰 수 |

SDK: 공식 `openai` 라이브러리에서 `base_url="https://{{domain}}/v1"`로 설정하고 `api_key`에 본 플랫폼 Token을 입력합니다.
