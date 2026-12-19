# 快速開始 與 介面驗證說明

歡迎使用統一 API 閘道。使用下方 Base URL 與 API 金鑰即可呼叫模型。

### 1. 基礎呼叫位址 (Base URL)
統一的 API 基準請求位址為：
```bash
https://{{domain}}
```

### 2. 安全驗證方式
閘道在所有 API 介面中均提供了嚴格的權限檢查，您可以透過以下任一方式在請求中附帶您的「API 金鑰 (Token)」：

1. **標準 Authorization 請求標頭 (推薦)**
   在 HTTP 請求標頭中，加入標準 Bearer 權杖：
   ```http
   Authorization: Bearer sk-your_token_string_here
   ```

2. **Google 協定相容請求標頭**
   若您的用戶端程式採用 Google 原生協定，可使用官方的 API Key 請求標頭：
   ```http
   X-Goog-Api-Key: sk-your_token_string_here
   ```

3. **URL 參數透傳**
   在部分僅支援 GET/POST 簡單請求或受限的環境下，您也可以直接將金鑰附在 URL 查詢參數中：
   ```bash
   https://{{domain}}/v1/chat/completions?key=sk-your_token_string_here
   ```

> [!IMPORTANT]
> API 金鑰 (Token) 是您帳戶的消費憑證，請妥善保管，切勿在公開的用戶端（如前端 HTML/JS）中明文硬編碼金鑰。建議透過後端服務轉發或設定環境變數保存。