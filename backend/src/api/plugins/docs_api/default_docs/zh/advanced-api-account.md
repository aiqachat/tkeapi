# 用户信息（高级接口API）

使用 **账户权限密钥** 只读查询当前个人账号的身份信息、用户等级、基础折扣与账号安全状态。您可在控制台 **「设置 → 高级接口」** 中签发账户权限密钥（支持 2FA 与 IP 白名单保护）。

> [!IMPORTANT]
> - **Base URL**：`https://{{domain}}/api/open/v1`
> - **鉴权请求头（三选一）**：`Authorization: Bearer <your_account_key>`、`X-Account-Api-Key: <your_account_key>` 或 `X-Api-Key: <your_account_key>`
> - **接口性质**：本页接口均为只读接口；时间字段统一按 **站点运营时区** 输出

---

### 1. 获取个人用户基础信息

查询当前账户权限密钥所属用户的对外 UID、用户名与昵称、用户等级与基础折扣、两步验证启用状态、偏好时区与语言以及账号注册时间。

* **路径**：`GET /api/open/v1/account`
* **查询参数 (Query)**：无
* **调用示例 (Curl)**：

```bash
curl -s "https://{{domain}}/api/open/v1/account" \
  -H "Authorization: Bearer <your_account_key>"
```

* **响应示例**：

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
  "language": "zh",
  "created_at": "2026-06-01 12:00:00 (UTC+8)",
  "site_name": "System API"
}
```

* **返回字段说明**：

| 字段名 | 类型 | 说明 |
| :--- | :--- | :--- |
| `uid` | `string` | 当前用户的对外唯一展示 UID |
| `username` | `string` | 登录用户名 |
| `nickname` | `string` | 用户昵称（未设置时为空字符串） |
| `user_group` | `string` | 所属用户等级分组标识（如 `default`、`vip`） |
| `level_name` | `string` | 用户等级显示名称（如 `VIP 1`） |
| `level_discount` | `number` | 用户等级基础折扣系数（如 `0.9` 表示 9 折，`1.0` 表示无折扣） |
| `is_active` | `integer` | 账号状态（`1` 正常启用，`0` 已停用） |
| `totp_enabled` | `integer` | 两步验证（2FA）绑定状态（`1` 已启用，`0` 未启用） |
| `timezone` | `string` | 个人偏好时区（未单独指定时为空字符串，默认跟随站点时区） |
| `language` | `string` | 个人界面语言偏好（如 `zh`、`en`） |
| `created_at` | `string` | 账号注册时间（按站点运营时区格式化） |
| `site_name` | `string` | 当前站点名称 |

---

### 2. 高级接口通用错误码

| HTTP 状态码 | 常见原因 |
| :--- | :--- |
| `401 Unauthorized` | 缺少账户权限密钥或密钥无效 |
| `403 Forbidden` | 当前账号未开放此接口权限、未绑定或已暂停 2FA、密钥已停用或过期、来源 IP 不在白名单 |
| `429 Too Many Requests` | 触发频率限制或并发上限 |
