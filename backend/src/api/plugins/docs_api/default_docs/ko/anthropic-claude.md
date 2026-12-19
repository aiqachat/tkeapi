# Anthropic Claude 네이티브 API 설명

Anthropic Messages 호환 경로입니다. Claude 요청 본문을 직접 전송할 수 있습니다(예: `claude-3-5-sonnet-20241022`). [Messages API 공식 문서](https://docs.anthropic.com/en/api/messages)

### 1. 메시지 생성 대화 (Messages API)
* **요청 경로**: `/v1/messages`
* **요청 메서드**: `POST`

#### 핵심 요청 파라미터 설명
* **model** (string, 필수)
  Claude 모델명을 지정합니다. 예: `claude-3-5-sonnet-20241022`.
* **messages** (array, 필수)
  대화 기록 데이터 배열입니다. 구조 예시: `[{"role": "user", "content": "안녕하세요"}]`.
* **max_tokens** (integer, 필수)
  생성할 최대 토큰 수 제한입니다. 주의: Anthropic 공식 프로토콜에 따라 이 파라미터는 필수로 입력해야 합니다.
* **system** (string, 선택)
  시스템 프롬프트(System Prompt)로, 모델의 역할과 행동을 설정하는 데 사용됩니다.
* **stream** (boolean, 선택)
  `true` 토큰별 스트리밍 반환(SSE) / `false` 전체 일괄 반환(기본값 `false`).
* **temperature** (number, 선택)
  샘플링 온도로, `0.0`에서 `1.0` 사이의 값입니다.

#### 호출 예시 (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "안녕하세요, 자신의 핵심 특징을 한 문장으로 설명해 주세요."}
    ]
  }'
```

### 2. API 인증 방식
네이티브 Claude API 호출 시, 게이트웨이는 다음 두 가지 인증 요청 헤더를 지원합니다:
1. **통합 Bearer Token 인증 (권장)**:
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **Anthropic 공식 API Key**:
   ```http
   x-api-key: sk-your_token
   ```