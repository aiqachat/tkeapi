# Gemini 画像生成

OpenAI 互換：`POST /v1/images/generations`。公式ネイティブパス：`POST /v1/models/{model}:generateContent`（`/v1beta/models/{model}:generateContent` と互換）。[画像生成 API](https://ai.google.dev/gemini-api/docs/image-generation?hl=zh-cn)

---

## 1. 画像生成タスク送信コード例 (POST)

* **HTTP Method**: `POST`
* **リクエストパス**: `https://{{domain}}/v1/images/generations`
* **認証ヘッダー**: `Authorization: Bearer sk-your_token`

### A. クラシックテキストから画像生成（アスペクト比と解像度指定付き）

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "陽光の差し込む日本庭園、舞い落ちる桜の花びら、透き通った池、極めて緻密な光と影の表現、新海誠アニメスタイル",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. 画像から画像生成 (Image-to-Image) / 参照画像から生成

Gemini 画像エンジンは、ネットワーク直リンクの画像 URL または `data:image/png;base64,...` データを渡して、画像変換（Image-to-Image）や複数画像参照生成を実行できます。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "この猫を画面内でよりSF風に描き、光るメカの目を追加したサイバーパンク実写風にする",
    "image": "https://example.com/assets/my_cat.png",
    "ratio": "1:1",
    "resolution": "1k",
    "response_format": "url"
  }'
```

### C. 複数画像参照生成

複数の参照画像を渡す場合は、`image_urls` 配列（または `image` 配列）を使用します。キャラクター + シーン、スタイル + 被写体などの複数素材融合に適しています。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "画像1のキャラクターの外見と画像2のカフェシーンを参考に、統一されたイラストスタイルと暖色系の自然光で描く",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/cafe_scene.png"
    ],
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

Base64 の混在指定にも対応しています（URL と組み合わせて配列化可能）：

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "画像1の人物を画像2の背景に配置し、光と影を自然になじませる",
    "image": [
      "https://example.com/person.png",
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg..."
    ],
    "ratio": "1:1",
    "resolution": "1k"
  }'
```

### D. 検索拡張画像生成 (Search Grounding)

Web 検索を有効にして、最新の視覚情報を補助的に参照しながら画像を生成できます。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "透明ディスプレイを搭載した2026年最新型スマートフォンのコンセプトデザイン図を描く",
    "google_search": true,
    "google_image_search": true,
    "ratio": "16:9",
    "resolution": "1k"
  }'
```

### E. 公式ネイティブ Gemini 形式による画像生成呼び出し (POST /v1/models/{model}:generateContent)

クライアントアプリケーション（Google GenAI SDK、ComfyUI、ワークフロープラグインなど）が Google 公式ネイティブのリクエスト構造を採用している場合は、本プラットフォームの API キーでそのまま公式エンドポイントを呼び出してください：

```bash
curl -X POST https://{{domain}}/v1/models/gemini-3-pro-image:generateContent \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [
          { "text": "陽光の差し込む日本庭園、舞い落ちる桜の花びら、極めて緻密な光と影の表現、新海誠アニメスタイル" }
        ]
      }
    ],
    "generationConfig": {
      "imageConfig": {
        "aspectRatio": "16:9",
        "imageSize": "1K"
      },
      "responseModalities": [
        "IMAGE"
      ]
    }
  }'
```

---

## 2. 完全パラメータ辞書

| パラメータ | タイプ | 必須 | デフォルト値 | 説明と制限事項 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **はい** | - | 例：`gemini-3.1-flash-image-preview`。 |
| `prompt` | `string` | **はい** | - | 画像生成プロンプト。 |
| `image` | `string / array` | いいえ | - | 参照画像 URL または Base64（単一または配列）。 |
| `image_urls` | `array` | いいえ | - | 複数画像参照用の URL 配列。`image` との択一で、複数画像時はこのフィールドを推奨。 |
| `ratio` | `string` | いいえ | `"1:1"` | アスペクト比：`"1:1"` / `"3:4"` / `"4:3"` / `"9:16"` / `"16:9"`。`size` より優先。 |
| `resolution` | `string` | いいえ | `"1k"` | 解像度レベル：`"1k"` / `"2k"` / `"4k"`。`size` より優先。 |
| `size` | `string` | いいえ | - | 互換記法：コロン付き（例：`"16:9"`）は比率、コロンなし（例：`"1k"`）は解像度を指定します。**`"1024x1024"` のようなピクセル値は渡さないでください**。 |
| `response_format` | `string` | いいえ | `"url"` | `"url"` または `"b64_json"`。 |
| `n` | `integer` | いいえ | `1` | 生成枚数。 |
| `google_search` | `boolean` | いいえ | `false` | `true` 有効 / `false` 無効（Google Search）。 |
| `google_image_search` | `boolean` | いいえ | `false` | `true` 有効 / `false` 無効（画像検索グラウンディング）。 |

---

## 3. レスポンス例 (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_gemini_garden.png"
    }
  ]
}
```
