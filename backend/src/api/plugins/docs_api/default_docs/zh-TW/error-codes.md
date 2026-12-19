# 閘道常見錯誤碼與排解

使用 API 閘道呼叫大型模型時，失敗回應由 **HTTP 狀態碼** + **JSON 錯誤主體** 組成。對外 HTTP 碼與控制台「呼叫日誌」中的 `status_code` **一致**，便於依 `log_id` 追溯。

---

## 1. 統一錯誤回應格式

### 平台本地攔截（驗證、餘額、頻率限制等）

```json
{
  "error": {
    "message": "帳戶餘額不足0.5元",
    "type": "api_error",
    "code": "402"
  }
}
```

| 欄位 | 說明 |
| :--- | :--- |
| `error.message` | 失敗原因說明 |
| `error.type` | 平台攔截時為 `api_error` |
| `error.code` | **HTTP 狀態碼字串**（如 `"402"`），非 OpenAI 語意碼 |

### 上游透傳

上游回傳合法 JSON 時，錯誤主體可能 **原樣透傳**（含廠商自訂 `type` / `code`），HTTP 狀態碼仍與日誌 `status_code` 對齊。

---

## 2. 狀態碼速查

| HTTP | 含義 | 典型 `message` |
| :---: | :--- | :--- |
| **400** | 參數無效、模型類型不符、**內容風控/版權攔截** | 參數錯誤；`PolicyViolation` / `OutputVideoSensitiveContentDetected` / 版權限制 |
| **401** | 驗證失敗 | `Missing Authorization Header` / `Invalid Bearer Token Format` / `Invalid API Key` |
| **402** | **帳戶可用餘額不足** | `帳戶餘額不足…` / `餘額不足` |
| **403** | 權杖/IP/模型白名單等權限不足 | `API key disabled` / `Model xxx not allowed for this token` / `今日額度已耗盡` / `IP x.x.x.x not whitelisted` |
| **404** | 模型不存在、暫時無法使用，或請求中的外部資源無法存取 | `模型不存在: xxx`；或文案含 `status 404`（如輸入圖下載失敗） |
| **429** | **頻率限制或在途任務上限** | `RPS limit exceeded` / `RPM limit exceeded` / `當前餘額較低，任務過多，請充值` |
| **500** | 閘道內部異常 | `Internal server error` |
| **502** | 上游無法使用 / 連線失敗 | `Upstream request failed` 或上游原文 |
| **504** | 逾時 / 閘道中斷 | 含 `timeout`、`gateway` 等 |

> **容易混淆**：餘額不足 → **402**；內容風控/版權 → **400**；權杖無權限 → **403**；**429** 僅表示 RPS/RPM 或低餘額在途門禁。

---

## 3. 分情境排解

### 400 Bad Request（請求格式 / 類型錯誤 / 內容攔截）

* **成因**：JSON 無效、缺必填欄位、在聊天介面呼叫圖片/影片模型；或上游內容安全/版權/敏感策略攔截（如 `PolicyViolation`）。
* **排解方式**：核對 `model` 與路徑；驗證 JSON。風控類請調整 prompt 或參考素材，**不是** 權杖權限問題（權限見 403）。

### 401 Unauthorized（驗證失敗）

* **成因**：未帶 `Authorization`、Bearer 格式錯誤、Key 不存在。
* **排解方式**：`Authorization: Bearer sk-xxx`（一個空格）。停用/過期權杖回傳 **403**。

### 402 Payment Required（餘額不足）

* **成因**：可用餘額不足以支付預扣或最低消費。
* **排解方式**：至控制台儲值。非同步任務 **GET 輪詢 / DELETE 取消** 在超額時仍可放行，**POST 提交** 會被攔截。

### 403 Forbidden（權限 / 權杖配額）

* **成因**：
  - 權杖停用（`API key disabled`）、過期（`API key expired`）
  - 模型不在權杖白名單（`Model xxx not allowed for this token`）
  - IP 不在白名單（`IP x.x.x.x not whitelisted`）
  - 權杖日/週/月/總額度耗盡（`今日額度已耗盡` 等）
  - 創作中心專用權杖在非 Playground 環境呼叫
* **排解方式**：檢查權杖開關、模型/IP 白名單與額度。內容審核/版權攔截為 **400**，不是 403。

### 404 Not Found（模型或資源不存在）

* **成因**：模型 ID 不存在或目前無法使用；或請求中的輸入資源 URL（如圖片、影片連結）無法下載（含 `status 404`）。
* **排解方式**：核對模型 ID 是否與模型廣場一致；檢查請求中的圖片/影片 URL 是否可公開存取。

### 429 Too Many Requests（頻率限制 / 在途限制）

* **成因**：權杖 `rps_limit` / `rpm_limit` 超限；餘額較低時同類非同步在途任務達上限。
* **排解方式**：採用指數退避重試；儲值或減少並發非同步任務。

### 500 / 502 / 504（服務或上游異常）

* **502**：上游服務回傳非 2xx 或連線失敗。
* **504**：連線或生成逾時。
* **500**：伺服器端暫時異常。
* **排解方式**：請稍後重試，可對照呼叫日誌中的 `error_message`。

---

## 4. 非同步任務特殊說明

影片等長任務：**提交與輪詢** 傳輸成功時 HTTP 可為 **200**，業務成敗請檢視 body 中的 `status`：

```json
{
  "id": "video_task_xxx",
  "status": "failed",
  "error": { "message": "上游失敗原因" }
}
```

日誌 `status_code` 記錄推斷的 4xx/5xx，輪詢介面本身仍可能為 200。請以 `status` 與日誌為準。

---

## 5. 日誌追溯

1. **日誌**：每次請求記錄 `log_id`、`status_code`、`error_message`、耗時與扣費；失敗排解時依時間與 `log_id` 檢索，HTTP 碼與 `status_code` 一致。
2. **處理中狀態**：非同步提交成功後日誌可能短暫為 `status_code=0`（處理中），任務完成後更新為終態。

---

## 6. 依能力補充

以下為各介面類型的常見錯誤情境說明：

| 能力 | 常見表現 | 對應碼 / 說明 |
| :--- | :--- | :--- |
| **聊天** | 上下文過長、參數無效 | 可能回傳 OpenAI 風格 `error` 或平台 `api_error` + 對應 HTTP 碼 |
| **影像** | 模型類型與 `/v1/images/generations` 不符 | **400**；多圖/參考圖參數錯誤同理 |
| **千問影像** | `size` 格式錯誤、參考圖 URL 無效 | **400**；`1024x1024` 可寫，閘道會轉為 `1024*1024` |
| **影片（非同步）** | 提交成功但輪詢 `status: failed` | 輪詢 HTTP **200**；日誌 `status_code` 為 4xx/5xx，見第 4 節 |
| **萬相影片** | 首尾幀與參考素材混用、僅傳音訊無圖/影片 | **400** |
| **萬相影片** | `files` / `links` 與首尾幀 role 混用 | **400** |
| **影片（同步攔截）** | 餘額不足、頻率限制、模型暫無法使用 | **402 / 429 / 404** 等與上表一致 |
| **原生路由** | DashScope / 火山等路徑拼寫錯誤 | **404** 或 **400**；確認路徑與模型名稱 |
