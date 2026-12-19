# 聊天与响应接口

OpenAI 兼容聊天接口。按下方示例接入即可。

### 1. 聊天对话接口 (Chat Completions)
* **路径**: `/v1/chat/completions`
* **请求方式**: `POST`

#### 核心请求参数说明
| 参数名 | 类型 | 必填 | 说明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 是 | 目标模型名称，例如 `gpt-4o`, `claude-3-5-sonnet-20241022`, `gemini-1.5-pro` |
| `messages` | `array` | 是 | 历史对话消息数组，如 `[{"role": "user", "content": "你好"}]` |
| `stream` | `boolean` | 否 | `true` 流式逐字返回（SSE） / `false` 完整一次性返回（默认 `false`） |
| `temperature` | `number` | 否 | 采样温度 (0~2)，数值越高随机性越强，建议 `0.7` ~ `1.0` |
| `max_tokens` | `integer` | 否 | 模型最大生成 Token 数量限制 |
| `tools` | `array` | 否 | 模型可调用的工具（Function Calling）列表 |

#### 终端调用示例 (Curl)
```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "system", "content": "You are a helpful assistant."},
      {"role": "user", "content": "请解释什么是量子纠缠。"}
    ],
    "stream": false
  }'
```

### 2. Responses 接口
* **路径**: `/v1/responses`
* **请求方式**: `POST`

> [!NOTE]
> 若客户端已使用 Responses 请求体格式，可调用 `/v1/responses`。计费、配额与用量日志仍生效。

#### 请求示例
```json
{
  "model": "gpt-4o",
  "input": [
    {"role": "user", "content": "透传请求内容"}
  ],
  "stream": false
} 
```