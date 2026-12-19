# Codex 및 Claude Code 연동 가이드

AI Agent 클라이언트(Codex, Claude Code 등)를 대상으로, 클라이언트에서 시스템 인터페이스 엔드포인트 설정, 모델 라우팅 프록시 설정 및 계정 한도/잔액 조회를 구성하는 방법을 자세히 안내합니다.

---

## 1. Claude Code 연동

### 1. 인터페이스 및 모델 설정
* **Claude 시리즈 모델**: 표준 `/v1/messages` 인터페이스 사용을 지원합니다. 설정은 아래 스크린샷을 참고하세요:

  ![Claude Code Messages 인터페이스 설정](/assets/docs/codex-claude/image1.png)

* **고급 모델 (예: GPT-5.6 / Grok-4.5)**: `/v1/responses` 인터페이스 사용을 권장합니다. 설정은 아래 스크린샷을 참고하세요:

  ![Claude Code Responses 인터페이스 설정](/assets/docs/codex-claude/image2.png)

  > [!TIP]
  > 클라이언트 설정에서 "모델 목록 가져오기"를 클릭해야 호출 가능한 모델 드롭다운 메뉴가 표시됩니다.

### 2. 프록시 및 라우팅 설정
* 모델 채널을 추가한 후 반드시 체크하고 **프록시 활성화**를 켜세요:

  ![프록시 활성화 설정](/assets/docs/codex-claude/image3.png)

* 또한 **스마트 라우팅**이 활성화되어 있는지 확인하세요:

  ![스마트 라우팅 활성화 확인](/assets/docs/codex-claude/image4.png)

### 3. 한도 조회 설정
클라이언트에서 시스템 인터페이스 계정 잔액 및 한도 소진 현황을 실시간으로 표시하려면 다음과 같이 추출기(extractor) 함수를 구성할 수 있습니다:

```javascript
({
  request: {
    url: "{{baseUrl}}/v1/balance",
    method: "GET",
    headers: {
      "Authorization": "Bearer {{apiKey}}"
    }
  },
  extractor: function (response) {
    if (response.success) {
      return {
        planName: "사용자 계정 잔액",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "CNY"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "조회 실패"
    };
  }
})
```

---

## 2. Codex 연동

### 1. 인터페이스 및 모델 설정
* **GPT-5.6 / Grok-4.5 등 차세대 대형 모델**: `/v1/responses` 인터페이스 사용을 권장합니다. 설정은 아래 스크린샷을 참고하세요("모델 목록 가져오기"를 클릭해야 드롭다운 메뉴가 표시됨):

  ![Codex Responses 인터페이스 설정](/assets/docs/codex-claude/image5.png)

* **범용 모델 (예: DeepSeek, GLM 등)**: 표준 `/v1/chat/completions` (Chat) 인터페이스를 사용할 수 있습니다. 설정은 아래 스크린샷을 참고하세요:

  ![Codex Chat 인터페이스 설정 1](/assets/docs/codex-claude/image6.png)

  ![Codex Chat 인터페이스 설정 2](/assets/docs/codex-claude/image7.png)

> [!WARNING]
> **Claude 시리즈 모델 연동 시 주의사항**:
> 플랫폼의 Claude 모델도 Chat 인터페이스를 지원하지만, Codex 클라이언트가 Claude와 호환되지 않는 매개변수를 전달할 수 있으므로 **Codex에서는 Chat 인터페이스로 Claude를 호출하지 말고** Claude 전용 인터페이스를 사용하세요.

### 2. 잔액 조회 설정
Codex 클라이언트에서 계정 잔액을 조회하는 추출기 스크립트는 다음과 같습니다:

```javascript
({
  request: {
    url: "{{baseUrl}}/balance",
    method: "GET",
    headers: {
      "Authorization": "Bearer {{apiKey}}"
    }
  },
  extractor: function (response) {
    if (response.success) {
      return {
        planName: "사용자 계정 잔액",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "USD"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "조회 실패"
    };
  }
})
```

---

## 3. 자주 묻는 질문 및 팁 (QA)

### 1. Agent 클라이언트에서 프롬프트 캐시 소비량이 높은 이유는 무엇인가요?
Codex 및 Claude Code와 같은 Agent 클라이언트는 요청을 보낼 때 기본적으로 긴 System Prompt(시스템 프롬프트)와 도구 정의를 함께 전송합니다. 따라서 단일 세션의 입출력 문자 수가 적더라도 앞부분의 프롬프트 크기로 인해 일정 수준의 Prompt Token 소비가 발생할 수 있습니다.

![Agent 시스템 프롬프트 및 캐시 메커니즘](/assets/docs/codex-claude/image8.png)

### 2. 캐시 적중 조건
Context Caching(컨텍스트 캐싱)은 일반적으로 **여러 차례 연속된 대화**가 이어진 후에야 적중되어 캐시 할인이 적용되며, 단일 독립 요청에서는 보통 적중하지 않습니다.
