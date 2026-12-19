# Qwen 画像生成

OpenAI 互換：`POST /v1/images/generations`。ネイティブパス：`/api/v1/services/aigc/multimodal-generation/generation`。[画像生成 API](https://help.aliyun.com/zh/model-studio/qwen-image-generation-and-editing-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_2_0_0.4ef45598uDMl78)

> 正確なモデル ID はプラットフォームの「オープンモデル一覧」をご参照ください。OpenAI 互換パスでは **`prompt` + `image` / `image_urls`** を使用してください。`messages`、`style`、`quality` には非対応です。

---

## 1. OpenAI 互換連携 (POST)

* **パス**: `https://{{domain}}/v1/images/generations`
* **認証**: `Authorization: Bearer sk-your_token`

### A. テキストから画像生成

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "サイバーパンクな都市の夜景、ネオンの反射、超高精細な写実表現、映画のような構図",
    "size": "1024*1024",
    "n": 1,
    "response_format": "url"
  }'
```

### B. 単一画像参照 / 画像から画像生成

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "参照画像の人物が図書館の窓辺に立って遠くを眺めている、映画のような自然光",
    "image": "https://example.com/assets/character_face.jpg",
    "size": "1024*1024",
    "n": 1
  }'
```

### C. 複数画像参照生成

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "画像1のキャラクターの外見と画像2の情景・雰囲気を参照し、統一感のあるイラストスタイル、暖色系の自然光",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/scene.png"
    ],
    "size": "1280*720",
    "n": 2
  }'
```

### D. ネガティブプロンプト

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "サイバーパンクな都市の夜景、ネオンの反射、超高精細な写実表現",
    "negative_prompt": "ぼやけ、低画質、歪み、透かし",
    "size": "1024*1024",
    "n": 1
  }'
```

---

## 2. OpenAI 互換パラメータ一覧

| パラメータ | タイプ | 必須 | 説明 |
| :--- | :--- | :---: | :--- |
| `model` | `string` | はい | 例：`qwen-image-3.0-pro` |
| `prompt` | `string` | はい | 画像の説明プロンプト |
| `negative_prompt` | `string` | いいえ | ネガティブプロンプト |
| `image` | `string / array` | いいえ | 参照画像 URL（単一の文字列または URL 配列） |
| `image_urls` | `array` | いいえ | 複数画像参照用の URL 配列（`image` 配列と同等。いずれか一方を使用） |
| `size` | `string` | いいえ | 例：`1024*1024`、`1280*720`（`1024x1024` は自動的に `*` へ変換されます） |
| `n` | `integer` | いいえ | 生成枚数、デフォルト `1` |
| `response_format` | `string` | いいえ | `url`（デフォルト、画像 URL）または `b64_json`（Base64 エンコード） |

---

## 3. Alibaba Bailian ネイティブルート（概要）

| 機能 | パス |
| :--- | :--- |
| 画像送信 | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| 非同期照会 | `GET /api/v1/tasks/{task_id}` |

すでに公式の `input` / `parameters` 構造を含んでいる場合はそのままパススルーされます。非同期タスクには `X-DashScope-Async: enable` ヘッダーが必要です。

---

## 4. レスポンス例 (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/qwen_img_1.png" },
    { "url": "https://example.com/output/qwen_img_2.png" }
  ]
}
```
