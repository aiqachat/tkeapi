# チャットおよびレスポンスインターフェース

OpenAI 互換チャットインターフェース。下記の例に従って連携してください。

### 1. チャット対話インターフェース (Chat Completions)
* **パス**: `/v1/chat/completions`
* **リクエストメソッド**: `POST`

#### 主要リクエストパラメータ説明
| パラメータ名 | タイプ | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | はい | 対象モデル名。例：`gpt-4o`, `claude-3-5-sonnet-20241022`, `gemini-1.5-pro` |
| `messages` | `array` | はい | 対話履歴メッセージの配列。例：`[{"role": "user", "content": "こんにちは"}]` |
| `stream` | `boolean` | いいえ | `true` 逐次ストリーム返却（SSE） / `false` 一括返却（デフォルト `false`） |
| `temperature` | `number` | いいえ | サンプリング温度 (0〜2)。数値が高いほどランダム性が強くなります。推奨値：`0.7` 〜 `1.0` |
| `max_tokens` | `integer` | いいえ | モデルが生成する最大トークン数の制限 |
| `tools` | `array` | いいえ | モデルが呼び出し可能なツール（Function Calling）のリスト |

#### ターミナル呼び出し例 (Curl)
```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "system", "content": "You are a helpful assistant."},
      {"role": "user", "content": "量子もつれについて説明してください。"}
    ],
    "stream": false
  }'
```

### 2. Responses インターフェース
* **パス**: `/v1/responses`
* **リクエストメソッド**: `POST`

> [!NOTE]
> クライアントがすでに Responses 形式のペイロードを使う場合は `/v1/responses` を呼び出してください。課金・クォータ・利用ログは引き続き適用されます。

#### リクエスト例
```json
{
  "model": "gpt-4o",
  "input": [
    {"role": "user", "content": "透過送信リクエスト内容"}
  ],
  "stream": false
} 
```