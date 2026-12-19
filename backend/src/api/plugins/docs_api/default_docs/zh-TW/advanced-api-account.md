# 用戶資訊（進階介面API）

使用 **帳戶權限金鑰** 唯讀查詢目前個人帳號的身份資訊、用戶等級、基礎折扣與帳號安全狀態。您可在主控台 **「設定 → 進階介面」** 中簽發帳戶權限金鑰（支援 2FA 與 IP 白名單保護）。

> [!IMPORTANT]
> - **Base URL**：`https://{{domain}}/api/open/v1`
> - **驗證請求標頭（三選一）**：`Authorization: Bearer <your_account_key>`、`X-Account-Api-Key: <your_account_key>` 或 `X-Api-Key: <your_account_key>`
> - **介面性質**：本頁介面均為唯讀介面；時間欄位統一依 **站點營運時區** 輸出

---

### 1. 取得個人用戶基礎資訊

查詢目前帳戶權限金鑰所屬用戶的對外 UID、用戶名與暱稱、用戶等級與基礎折扣、兩步驟驗證啟用狀態、偏好時區與語言以及帳號註冊時間。

* **路徑**：`GET /api/open/v1/account`
* **查詢參數 (Query)**：無
* **呼叫範例 (Curl)**：

```bash
curl -s "https://{{domain}}/api/open/v1/account" \
  -H "Authorization: Bearer <your_account_key>"
```

* **回應範例**：

```json
{
  "uid": "10086",
  "username": "alice",
  "nickname": "Alice",
  "user_group": "vip",
  "level_name": "VIP 1",
  "level_discount": 0.9,
  "is_active": 1,
  "totp_enabled": 1,
  "timezone": "Asia/Shanghai",
  "language": "zh-TW",
  "created_at": "2026-06-01 12:00:00 (UTC+8)",
  "site_name": "System API"
}
```

* **回傳欄位說明**：

| 欄位名 | 類型 | 說明 |
| :--- | :--- | :--- |
| `uid` | `string` | 目前用戶的對外唯一展示 UID |
| `username` | `string` | 登入用戶名 |
| `nickname` | `string` | 用戶暱稱（未設定時為空字串） |
| `user_group` | `string` | 所屬用戶等級分組識別（如 `default`、`vip`） |
| `level_name` | `string` | 用戶等級顯示名稱（如 `VIP 1`） |
| `level_discount` | `number` | 用戶等級基礎折扣係數（如 `0.9` 表示 9 折，`1.0` 表示無折扣） |
| `is_active` | `integer` | 帳號狀態（`1` 正常啟用，`0` 已停用） |
| `totp_enabled` | `integer` | 兩步驟驗證（2FA）綁定狀態（`1` 已啟用，`0` 未啟用） |
| `timezone` | `string` | 個人偏好時區（未單獨指定時為空字串，預設跟隨站點時區） |
| `language` | `string` | 個人介面語言偏好（如 `zh-TW`、`en`） |
| `created_at` | `string` | 帳號註冊時間（依站點營運時區格式化） |
| `site_name` | `string` | 目前站點名稱 |

---

### 2. 進階介面通用錯誤碼

| HTTP 狀態碼 | 常見原因 |
| :--- | :--- |
| `401 Unauthorized` | 缺少帳戶權限金鑰或金鑰無效 |
| `403 Forbidden` | 目前帳號未開放此介面權限、未綁定或已暫停 2FA、金鑰已停用或過期、來源 IP 不在白名單 |
| `429 Too Many Requests` | 觸發頻率限制或併發上限 |
