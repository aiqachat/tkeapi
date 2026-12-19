# 画像生成・編集インターフェース

OpenAI 互換の画像生成インターフェースです。下記のパラメータと例に従って呼び出してください。

### 1. 画像生成 (Image Generations)
* **パス**: `/v1/images/generations`
* **リクエストメソッド**: `POST`

#### 主なリクエストパラメータ説明
| パラメータ名 | タイプ | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | はい | 画像生成モデル名。例：`gpt-image-2.5-flare` (OpenAI)、`doubao-seedream-5-0-flash-260915` (Volcengine)、`qwen-image-3.0-pro` (Alibaba Qwen) |
| `prompt` | `string` | はい | 生成したい画面を説明するテキストプロンプト |
| `n` | `integer` | いいえ | 生成枚数（デフォルト `1`。注：Volcengine Seedream 5.0 Flash / Pro は単一画像 `n=1` のみ対応。複数枚組画像には `seedream-5.0-lite` または 4.5 をご使用ください） |
| `size` | `string` | いいえ | ピクセルサイズ（例：`1024x1024`、`1536x1024`、`1024x1536`、`auto`）。`resolution` と択一 |
| `resolution` | `string` | いいえ | 解像度レベル：`1k` / `2k` / `4k`（モデル対応に準拠）。`size` と択一 |
| `response_format` | `string` | いいえ | `url`（デフォルト）または `b64_json`。ゲートウェイが上流へ自動適応し、指定された形式で画像 URL または Base64 データを返却します |
| `output_format` | `string` | いいえ | 画像形式：`png` / `jpeg` / `webp` |
| `watermark` | `boolean` | いいえ | `true` 透かしあり / `false` 透かしなし（未指定時はモデル既定） |
| `web_search` | `boolean` | いいえ | `true` 有効 / `false` 無効（Web 検索。デフォルト `false`、Volcengine/Gemini などで有効） |
| `ratio` | `string` | いいえ | アスペクト比：`1:1` / `16:9` / `9:16` / `4:3` / `3:4` / `3:2` / `2:3` / `21:9`（Gemini/Kling などで有効） |
| `image` | `string / array` | いいえ | Image-to-Image 参照画像 URL または URL 配列（OpenAI プロトコル拡張。Web 画像リンクを直接指定可能、単一・複数対応） |
| `image_urls` | `array` | いいえ | Image-to-Image 参照画像の URL 配列。複数の参照画像を指定する場合に使用し、必ず配列形式にする必要があります |

> Alibaba Qwen 画像（`qwen-image-3.0-pro`）の詳細は **[Qwen 画像生成]({{doc:wan-image}})** をご参照ください。

#### Curl 画像生成呼び出し例 (テキストから画像)
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "宇宙空間を漂う宇宙飛行士の猫、リアルなサイバーパンクスタイル",
    "size": "1024x1024",
    "n": 1
  }'
```

#### レスポンス例 (画像 URL を直接返却)
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_abc123.png"
    }
  ]
}
```

### 2. 画像編集と部分再描画 (Image Edits)
* **パス**: `/v1/images/edits`
* **リクエストメソッド**: `POST`

元画像（Image）とマスク（Mask）を渡し、プロンプトと組み合わせて部分的な消去や再描画を行えます。以下の 2 種類のパラメータ指定方式に対応しています：

#### A. ミニマル JSON 指定方式 (Web 画像 URL を直接指定)
これは開発を簡素化するためにゲートウェイが追加拡張した機能です。煩雑な multipart ファイルストリームアップロードを処理する必要なく、JSON Payload 内に画像の Web URL を直接指定できます。
*呼び出し例：*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/base_image.png",
    "mask": "https://example.com/assets/mask_image.png",
    "prompt": "マスクで塗りつぶされた領域に赤いニット帽を追加し、背景環境の光と影を自然になじませる",
    "size": "1024x1024",
    "n": 1
  }'
```

#### B. OpenAI 標準 Form-Data 指定方式 (ローカルバイナリファイルをアップロード)
OpenAI 公式ネイティブ仕様と 100% 互換であり、クライアントからローカル画像を直接アップロードするシーンに適しています。
*呼び出し例：*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/base_image.png" \
  -F "mask=@/path/to/mask_image.png" \
  -F "prompt=マスクで塗りつぶされた領域に赤いニット帽を追加し、背景環境の光と影を自然になじませる" \
  -F "size=1024x1024" \
  -F "n=1"
```

### 3. 画像から画像生成 (Image-to-Image) と複数画像参照生成
`image` または `image_urls` 経由で参照画像を渡し、Image-to-Image や複数画像参照を実行できます（`role` と `type` は等価です）：

* **単一画像 Image-to-Image**（画像を 1 枚のみ指定）：
  単一画像の参照として Image-to-Image 生成を行います。
  *呼び出し例：*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "この猫の毛色を黄金色に変更する、リアルスタイル",
    "image": "https://example.com/assets/cat.png"
  }
  ```

* **複数画像/被写体参照生成**（複数枚の画像を指定）：
  複数画像参照 / 被写体参照として使用します。
  *呼び出し例：*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "画像1のキャラクターを画像2のサイバーパンクな街並みに融合させる",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/background.png"
    ]
  }
  ```

* **明示的な画像ロール宣言 (任意)**：
  画像の用途を厳密に指定したい場合は、要素を `role` または等価な `type` フィールドを持つオブジェクトとして渡すことができます：
  *呼び出し例：*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "画像1の人物を参考にして画面を再描画する",
    "image_urls": [
      {
        "url": "https://example.com/character.png",
        "type": "reference_image"
      }
    ]
  }
  ```
