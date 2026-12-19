# 快速开始 与 接口鉴权说明

欢迎使用统一 API 网关。使用下方 Base URL 与 API 密钥即可调用模型。

### 1. 基础调用地址 (Base URL)
统一的 API 基准请求地址为：
```bash
https://{{domain}}
```

### 2. 安全鉴权方式
网关在所有 API 接口中均提供了严格的权限检查，您可以通过以下任一方式在请求中附带您的「API 密钥 (Token)」：

1. **标准 Authorization 请求头 (推荐)**
   在 HTTP 请求头部中，添加标准 Bearer 令牌：
   ```http
   Authorization: Bearer sk-your_token_string_here
   ```

2. **Google 协议兼容请求头**
   若您的客户端程序采用 Google 原生协议，可使用官方的 API Key 请求头：
   ```http
   X-Goog-Api-Key: sk-your_token_string_here
   ```

3. **URL 参数透传**
   在部分仅支持 GET/POST 简单请求或受限的环境下，您也可以直接将密钥附在 URL 查询参数中：
   ```bash
   https://{{domain}}/v1/chat/completions?key=sk-your_token_string_here
   ```

> [!IMPORTANT]
> API 密钥 (Token) 是您账户的消费凭证，请妥善保管，切勿在公开的客户端（如前端 HTML/JS）中明文硬编码密钥。建议通过后端服务转发或配置环境变量保存。