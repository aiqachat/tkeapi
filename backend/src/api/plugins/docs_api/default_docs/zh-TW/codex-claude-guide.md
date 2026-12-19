# Codex 與 Claude Code 串接指南

針對 AI Agent 用戶端（如 Codex、Claude Code 等），本指南詳細說明如何在用戶端中設定系統介面、設定模型路由代理以及設定帳戶額度與餘額查詢。

---

## 一、 Claude Code 串接

### 1. 介面與模型設定
* **Claude 系列模型**：支援使用標準 `/v1/messages` 介面。設定請參考下圖：

  ![Claude Code Messages 介面設定](/assets/docs/codex-claude/image1.png)

* **進階模型（如 GPT-5.6 / Grok-4.5）**：建議使用 `/v1/responses` 介面。設定請參考下圖：

  ![Claude Code Responses 介面設定](/assets/docs/codex-claude/image2.png)

  > [!TIP]
  > 在用戶端設定中，點擊「取得模型清單」後才會出現可呼叫的模型下拉式選單。

### 2. 代理與路由設定
* 新增模型通道後，請確保勾選並**開啟代理**：

  ![開啟代理設定](/assets/docs/codex-claude/image3.png)

* 另外請檢查是否已啟用**智慧路由**：

  ![路由啟用檢查](/assets/docs/codex-claude/image4.png)

### 3. 額度查詢設定
如需在用戶端中即時顯示系統介面帳戶餘額與額度消耗，可設定如下擷取器函式：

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
        planName: "使用者帳戶餘額",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "CNY"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "查詢失敗"
    };
  }
})
```

---

## 二、 Codex 串接

### 1. 介面與模型設定
* **GPT-5.6 / Grok-4.5 等新一代大型模型**：推薦使用 `/v1/responses` 介面。設定請參考下圖（需點擊「取得模型清單」以顯示下拉式選單）：

  ![Codex Responses 介面設定](/assets/docs/codex-claude/image5.png)

* **通用模型（如 DeepSeek、GLM 等）**：可使用標準 `/v1/chat/completions` (Chat) 介面。設定請參考以下截圖：

  ![Codex Chat 介面設定1](/assets/docs/codex-claude/image6.png)

  ![Codex Chat 介面設定2](/assets/docs/codex-claude/image7.png)

> [!WARNING]
> **關於 Claude 系列模型的串接注意事項**：
> 平台上的 Claude 模型也支援 Chat 介面；但 Codex 用戶端可能會帶入 Claude 不相容的參數，因此 **Codex 請勿用 Chat 介面呼叫 Claude**，請改用 Claude 專用介面。

### 2. 餘額查詢設定
Codex 用戶端查詢帳戶餘額的擷取器腳本如下：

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
        planName: "使用者帳戶餘額",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "USD"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "查詢失敗"
    };
  }
})
```

---

## 三、 常見問題與提示 (QA)

### 1. 為什麼 Agent 用戶端提示詞快取消耗較高？
Codex 和 Claude Code 等 Agent 用戶端在發起請求時，會預設附帶較長的 System Prompt（系統提示詞）與工具定義。因此即使單次對話輸入/輸出字元較少，也可能由於前置 Prompt 較大而產生一定的 Prompt Token 消耗。

![Agent 系統提示詞與快取機制](/assets/docs/codex-claude/image8.png)

### 2. 快取命中條件
Context Caching（上下文快取）通常需在**多輪連續對話**後才會命中並享有快取折扣；單輪獨立請求一般不會命中。
