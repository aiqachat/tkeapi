# 채팅 및 응답 인터페이스

OpenAI 호환 채팅 인터페이스입니다. 아래 예시에 따라 연동하면 됩니다.

### 1. 채팅 대화 인터페이스 (Chat Completions)
* **경로**: `/v1/chat/completions`
* **요청 메서드**: `POST`

#### 핵심 요청 파라미터 설명
| 매개변수명 | 타입 | 필수 여부 | 설명 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 예 | 대상 모델 이름 (예: `gpt-4o`, `claude-3-5-sonnet-20241022`, `gemini-1.5-pro`) |
| `messages` | `array` | 예 | 대화 기록 메시지 배열 (예: `[{"role": "user", "content": "안녕하세요"}]`) |
| `stream` | `boolean` | 아니오 | `true` 토큰별 스트리밍 반환(SSE) / `false` 전체 일괄 반환(기본값 `false`) |
| `temperature` | `number` | 아니오 | 샘플링 온도 (0~2). 값이 높을수록 무작위성이 강해지며, `0.7` ~ `1.0` 권장 |
| `max_tokens` | `integer` | 아니오 | 모델이 생성할 수 있는 최대 토큰 수 제한 |
| `tools` | `array` | 아니오 | 모델이 호출할 수 있는 도구 (Function Calling) 목록 |

#### 터미널 호출 예시 (Curl)
```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "system", "content": "You are a helpful assistant."},
      {"role": "user", "content": "양자 얽힘이 무엇인지 설명해 주세요."}
    ],
    "stream": false
  }'
```

### 2. Responses 인터페이스
* **경로**: `/v1/responses`
* **요청 메서드**: `POST`

> [!NOTE]
> 클라이언트가 이미 Responses 형식 페이로드를 쓰는 경우 `/v1/responses`를 호출하세요. 과금·쿼터·사용 로그는 계속 적용됩니다.

#### 요청 예시
```json
{
  "model": "gpt-4o",
  "input": [
    {"role": "user", "content": "패스스루 요청 내용"}
  ],
  "stream": false
} 
```