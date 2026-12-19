# Anthropic Claude ネイティブ API 説明

Anthropic Messages 互換パス。Claude リクエストボディ（例：`claude-3-5-sonnet-20241022`）をそのまま送信できます。[Messages API 公式ドキュメント](https://docs.anthropic.com/en/api/messages)

### 1. メッセージ生成対話 (Messages API)
* **リクエストパス**: `/v1/messages`
* **リクエストメソッド**: `POST`

#### 主要リクエストパラメータ説明
* **model** (string, 必須)
  Claude モデル名を指定します。例: `claude-3-5-sonnet-20241022`。
* **messages** (array, 必須)
  対話履歴データの配列。構造例: `[{"role": "user", "content": "こんにちは"}]`。
* **max_tokens** (integer, 必須)
  生成される最大トークン数の制限。注意：Anthropic 公式プロトコルでは、このパラメータの指定が必須となっています。
* **system** (string, 任意)
  システムプロンプト（System Prompt）。モデルの役割や挙動を設定するために使用します。
* **stream** (boolean, 任意)
  `true` 逐次ストリーム返却（SSE） / `false` 一括返却（デフォルト `false`）。
* **temperature** (number, 任意)
  サンプリング温度。`0.0` から `1.0` の間。

#### 呼び出し例 (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "こんにちは、あなた自身の主な特徴を一文で説明してください。"}
    ]
  }'
```

### 2. API 認証方法
ネイティブの Claude API を呼び出す際、ゲートウェイは以下の 2 つの認証リクエストヘッダーをサポートします：
1. **統一 Bearer Token 認証 (推奨)**:
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **Anthropic 公式 API キー**:
   ```http
   x-api-key: sk-your_token
   ```