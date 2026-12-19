# Google Gemini ネイティブ API 説明

Google SDK または Gemini リクエスト形式を使用する場合は、下記パスと本プラットフォームの API キーで呼び出してください。[Gemini API 公式ドキュメント](https://ai.google.dev/gemini-api/docs/generate-content/image-generation?hl=zh-cn)

### 1. テキスト生成 (Non-stream)
* **公式ネイティブパス**: `/v1/models/{model}:generateContent`（`/v1beta/models/{model}:generateContent` と互換）
* **リクエストメソッド**: `POST`

### 2. ストリーミング生成 (Streaming)
* **公式ネイティブパス**: `/v1/models/{model}:streamGenerateContent`（`/v1beta/models/{model}:streamGenerateContent` と互換）
* **リクエストメソッド**: `POST`

#### 主要リクエストペイロード例
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [
        {
          "text": "私の専属トラベルアシスタントとして、3日間の京都の桜観光プランを立ててください。"
        }
      ]
    }
  ],
  "systemInstruction": {
    "parts": [
      {
        "text": "あなたは親切でユーモアのあるプロの旅行プランナーです。"
      }
    ]
  },
  "generationConfig": {
    "temperature": 0.4,
    "maxOutputTokens": 2000,
    "responseMimeType": "text/plain"
  }
}
```

### 3. Interactions 統合インターフェース (v1 / v1beta)
* **公式ネイティブパス**: `/v1/interactions`（`/v1beta/interactions` と互換）
* **リクエストメソッド**: `POST`

Google Gemini の新しい統合インタラクション API。`model`（または `agent`）と `input`（テキスト、マルチモーダル、またはマルチターン対話）を直接指定でき、`system_instruction`、`tools`、`response_format` などのネイティブパラメータをサポートします。

#### 主要リクエストペイロード例
```json
{
  "model": "gemini-2.5-flash",
  "input": "京都の3日間の桜観光プランを作成してください。",
  "system_instruction": "あなたは親切でユーモアのあるプロの旅行プランナーです。",
  "stream": false
}
```

#### 認証方法（以下のいずれか1つ）
* 標準ヘッダー: `Authorization: Bearer sk-your_token`
* Google ヘッダー: `X-Goog-Api-Key: sk-your_token`
* URL パラメータ末尾: `?key=sk-your_token`