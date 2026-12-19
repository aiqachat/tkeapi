# チャット補完 (Chat)

OpenAI 互換：`POST /v1/chat/completions`。主要大規模言語モデルへの統一アクセスを提供します。

* **パス**: `https://{{domain}}/v1/chat/completions`
* **認証**: `Authorization: Bearer sk-your_token_here`

マルチモーダルの場合は、`content` を文字列から配列に変更してください。各パートの `type` は下記の例を参照してください。画像・音声・動画のサポート状況は選択したモデルに依存します。

---

## 1. テキストのみ

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "user", "content": "こんにちは、一文で自己紹介してください。"}
    ],
    "stream": false
  }'
```

---

## 2. マルチモーダル：画像 + テキスト

`type: image_url` を使用し、`url` は HTTP(S) または `data:image/...;base64,...` に対応しています。

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "この画像には何がありますか？簡単に説明してください。" },
          {
            "type": "image_url",
            "image_url": { "url": "https://example.com/cat.jpg" }
          }
        ]
      }
    ]
  }'
```

複数画像の場合は `image_url` パートを続けて追加してください。

---

## 3. マルチモーダル：音声 + テキスト

2 種類の一般的な記述方法（モデルの機能に応じて選択してください）：

**A. OpenAI スタイル `input_audio`（base64）**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o-audio-preview",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "この音声は何を話していますか？日本語で要約してください。" },
          {
            "type": "input_audio",
            "input_audio": {
              "data": "<base64-audio>",
              "format": "wav"
            }
          }
        ]
      }
    ]
  }'
```

**B. URL スタイル `audio_url`（一部チャネル対応）**

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-audio-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "この音声を文字起こしして要約してください。" },
          {
            "type": "audio_url",
            "audio_url": { "url": "https://example.com/sample.wav" }
          }
        ]
      }
    ]
  }'
```

> テキスト音声合成（TTS）は専用エンドポイント `POST /v1/audio/speech` を使用してください。チャット `messages` のマルチモーダルには含まれません。

---

## 4. マルチモーダル：動画 + テキスト（一部モデル）

```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "your-video-capable-model",
    "messages": [
      {
        "role": "user",
        "content": [
          { "type": "text", "text": "この動画の主な内容を要約してください。" },
          {
            "type": "video_url",
            "video_url": { "url": "https://example.com/demo.mp4" }
          }
        ]
      }
    ]
  }'
```

---

## 5. 主なパラメータ

| パラメータ | タイプ | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `model` | string | はい | モデル ID |
| `messages` | array | はい | `content`：文字列、または `[text / image_url / input_audio / audio_url / video_url]` |
| `stream` | boolean | いいえ | `true` ストリーム返却（SSE） / `false` 一括返却（デフォルト `false`） |
| `temperature` | number | いいえ | 0~2 |
| `max_tokens` | integer | いいえ | 最大生成トークン数 |

SDK：公式 `openai` を使用し、`base_url="https://{{domain}}/v1"`、`api_key` に本プラットフォームのトークンを設定してください。
