# Anthropic Claude 原生接口说明

Anthropic Messages 兼容路径。可直接发送 Claude 请求体（如 `claude-3-5-sonnet-20241022`）。[Messages API 官方文档](https://docs.anthropic.com/en/api/messages)

### 1. 消息生成对话 (Messages API)
* **请求路径**: `/v1/messages`
* **请求方式**: `POST`

#### 核心请求参数说明
* **model** (string, 必填)
  指定 Claude 模型名，如 `claude-3-5-sonnet-20241022`。
* **messages** (array, 必填)
  历史对话数据数组，结构如 `[{"role": "user", "content": "你好"}]`。
* **max_tokens** (integer, 必填)
  生成的最大 Token 限制。注意：Anthropic 官方协议要求此参数必须填写。
* **system** (string, 可选)
  系统提示词（System Prompt），用于设定模型的角色和行为。
* **stream** (boolean, 可选)
  `true` 流式逐字返回（SSE） / `false` 完整一次性返回（默认 `false`）。
* **temperature** (number, 可选)
  采样温度，介于 `0.0` 到 `1.0` 之间。

#### 调用示例 (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "你好，请用一句话描述你自己的核心特征。"}
    ]
  }'
```

### 2. 接口鉴权方式
调用原生 Claude 接口时，网关支持以下两种鉴权请求头：
1. **统一 Bearer Token 鉴权 (推荐)**:
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **Anthropic 官方 API Key 键**:
   ```http
   x-api-key: sk-your_token
   ```