# 模型列表查询（基础接口API）

使用 **API 调用令牌（`sk-xxx`）** 动态获取当前令牌可用的模型列表或单个模型详情（按当前令牌的模型白名单与账户可见范围自动筛选）。同时兼容 **OpenAI 标准协议**、**Anthropic Messages SDK** 与 **Google Gemini 原生协议**。

> [!IMPORTANT]
> - **Base URL**：`https://{{domain}}`
> - **鉴权请求头**：OpenAI 协议使用 `Authorization: Bearer sk-your_api_token`；Anthropic 协议兼容 `x-api-key`；Gemini 协议兼容 `x-goog-api-key` 或查询参数 `?key=sk-your_api_token`
> - **单模型查询**：若模型不存在或不在当前令牌可用范围内，统一返回 HTTP `404`

---

### 1. OpenAI / Anthropic 协议模型列表与详情

适用于 OpenAI SDK、Anthropic SDK、Claude Code、火山方舟等客户端。当请求携带 `anthropic-version` 请求头或访问 `/anthropic/v1/models` 时，响应会自动附带 Anthropic 标准字段（`type`、`display_name`、`created_at`、`has_more`、`first_id`、`last_id`），同时保持 OpenAI `object` / `data[].id` 兼容。

* **列表查询路径**：`GET /v1/models`（兼容 `/api/v3/models`、`/anthropic/v1/models`、`/api/compatible/v1/models`）
* **单模型详情路径**：`GET /v1/models/{model_id}`（兼容 `/api/v3/models/{model_id}`、`/anthropic/v1/models/{model_id}`、`/api/compatible/v1/models/{model_id}`）
* **调用示例 (Curl)**：

```bash
curl -s "https://{{domain}}/v1/models" \
  -H "Authorization: Bearer sk-your_api_token"
```

* **响应示例**：

```json
{
  "object": "list",
  "data": [
    {
      "id": "gpt-4o",
      "object": "model",
      "created": 1719441600,
      "owned_by": "OpenAI"
    },
    {
      "id": "gemini-2.5-flash",
      "object": "model",
      "created": 1719441600,
      "owned_by": "Google"
    }
  ]
}
```

* **返回字段说明**：

| 字段名 | 类型 | 说明 |
| :--- | :--- | :--- |
| `object` | `string` | 固定为 `"list"` |
| `data` | `array` | 当前令牌可用的模型对象列表 |
| `data[].id` | `string` | 调用模型时传入的模型 ID（如 `gpt-4o`） |
| `data[].object` | `string` | 固定为 `"model"` |
| `data[].created` | `integer` | 模型创建时间戳（Unix 秒） |
| `data[].owned_by` | `string` | 模型所属供应商名称（如 `OpenAI`、`Google`） |

---

### 2. Google Gemini 原生协议模型列表与详情

适用于 Google GenAI SDK 等原生 Gemini 客户端，读取 `models` 数组中的 `name`（去掉 `models/` 前缀）或 `baseModelId` 即可获取可调用的模型 ID。

* **列表查询路径**：`GET /v1beta/models`（携带 `x-goog-api-key` 请求 `/v1/models` 时同样返回 Gemini 格式）
* **单模型详情路径**：`GET /v1beta/models/{model_id}`
* **调用示例 (Curl)**：

```bash
curl -s "https://{{domain}}/v1beta/models" \
  -H "x-goog-api-key: sk-your_api_token" \
  -H "Content-Type: application/json"
```

* **响应示例**：

```json
{
  "models": [
    {
      "name": "models/gemini-2.5-flash",
      "baseModelId": "gemini-2.5-flash",
      "displayName": "Gemini 2.5 Flash",
      "description": "Google Gemini 2.5 Flash 多模态模型",
      "supportedGenerationMethods": [
        "generateContent",
        "streamGenerateContent"
      ]
    }
  ]
}
```

* **返回字段说明**：

| 字段名 | 类型 | 说明 |
| :--- | :--- | :--- |
| `models` | `array` | 当前令牌可用的 Gemini 格式模型列表 |
| `models[].name` | `string` | 带 `models/` 前缀的完整资源名称（如 `models/gemini-2.5-flash`） |
| `models[].baseModelId` | `string` | 实际调用时传入的基础模型 ID |
| `models[].displayName` | `string` | 模型展示名称 |
| `models[].description` | `string` | 模型简介 |
| `models[].supportedGenerationMethods` | `string[]` | 该模型支持的生成方法列表（如 `generateContent`、`streamGenerateContent`） |
