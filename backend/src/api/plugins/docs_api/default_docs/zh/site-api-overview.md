# 概述与认证（基础接口API）

基础接口API 使用 **API 调用令牌（`sk-xxx`）** 鉴权，适用于大模型调用以及当前令牌自身的配额、日志与可用模型查询。您可在控制台 **「令牌管理」** 页面创建和管理 API 调用令牌。

> [!IMPORTANT]
> - **Base URL**：`https://{{domain}}`
> - **密钥获取**：控制台 **「令牌管理」** 页面创建（以 `sk-` 开头）
> - **时间格式**：接口返回的时间字段统一按 **站点运营时区** 输出（如 `2026-11-29 21:30:00 (UTC+8)`）

---

### 1. 基础接口一览

| 模块 | 接口路径 | 说明 |
| :--- | :--- | :--- |
| **模型调用** | `/v1/*`、`/v1beta/*` 等 | 调用聊天、图像、视频、语音、向量等大模型接口（支持 OpenAI、Anthropic、Gemini、火山方舟等协议） |
| **令牌配额与信息** | `GET /v1/balance` | 查询当前令牌自身的实时配额、周期消耗与限额配置 |
| **当前令牌日志** | `GET /v1/logs` | 分页查询当前令牌自身产生的大模型调用记录与费用汇总 |
| **当前令牌异步任务** | `GET /v1/task_logs` | 分页查询当前令牌自身发起的视频/图像异步任务记录与产物预览地址 |
| **可用模型列表** | `GET /v1/models`、`GET /v1beta/models`、`GET /anthropic/v1/models` | 动态查询当前令牌可用的模型列表与单模型详情 |

---

### 2. 鉴权方式

所有基础接口均直接使用 **API 调用令牌（`sk-xxx`）** 鉴权，兼容以下请求头或查询参数，可直接配置到业务服务或第三方客户端（如 Claude Code、Codex、Cursor、Cline、Cherry Studio 等）：

| 鉴权方式 | 示例 | 适用场景 |
| :--- | :--- | :--- |
| **Bearer 请求头（推荐）** | `Authorization: Bearer sk-your_api_token` | 通用 REST / OpenAI SDK（scheme 不区分大小写，同时兼容 `Token <key>`） |
| **Anthropic / 兼容请求头** | `x-api-key: sk-your_api_token` | Anthropic SDK / Claude Code / 火山方舟 |
| **Google 请求头 / 查询参数** | `x-goog-api-key: sk-your_api_token` 或 `?key=sk-your_api_token` | Google GenAI SDK / Gemini |

* **请求头示例**：

```http
Authorization: Bearer sk-your_api_token
```

---

### 3. 常见状态码说明

| HTTP 状态码 | 常见原因 |
| :--- | :--- |
| `401 Unauthorized` | 缺少鉴权头、格式错误或令牌不存在 |
| `402 Payment Required` | 账户可用余额不足 |
| `403 Forbidden` | 令牌已停用、已过期、额度/次数耗尽、模型或来源 IP 不在白名单 |
| `404 Not Found` | 请求的模型不存在或不在当前令牌可用范围内 |
| `429 Too Many Requests` | 触发令牌 RPS / RPM 限频或查询频率限制 |
