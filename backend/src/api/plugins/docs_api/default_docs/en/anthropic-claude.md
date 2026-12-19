# Anthropic Claude Native API Guide

Anthropic Messages–compatible path. Send Claude request payloads (such as `claude-3-5-sonnet-20241022`). [Messages API](https://docs.anthropic.com/en/api/messages)

### 1. Message Generation Dialogue (Messages API)
* **Request Path**: `/v1/messages`
* **Request Method**: `POST`

#### Core Request Parameter Description
* **model** (string, Required)
  Specifies the Claude model name, such as `claude-3-5-sonnet-20241022`.
* **messages** (array, Required)
  Historical conversation array, structured like `[{"role": "user", "content": "Hello"}]`.
* **max_tokens** (integer, Required)
  The maximum limit of tokens generated. Note: The official Anthropic protocol requires this parameter to be filled in.
* **system** (string, Optional)
  System prompt, used to set the role and behavior of the model.
* **stream** (boolean, Optional)
  `true` stream token-by-token (SSE) / `false` full single response (default `false`).
* **temperature** (number, Optional)
  Sampling temperature, ranging between `0.0` and `1.0`.

#### Call Example (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Hello, please describe your core features in one sentence."}
    ]
  }'
```

### 2. API Authentication Methods
When calling the native Claude API, the gateway supports the following two authentication headers:
1. **Unified Bearer Token Authentication (Recommended)**:
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **Official Anthropic API Key**:
   ```http
   x-api-key: sk-your_token
   ```