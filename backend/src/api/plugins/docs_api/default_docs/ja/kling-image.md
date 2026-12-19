# Kling 画像生成

OpenAI 互換：`POST /v1/images/generations`。ネイティブパス：`/v1/images/generations`、`/v1/images/omni-image`。

---

## 1. 画像生成タスク送信コード例 (POST)

* **HTTP Method**: `POST`
* **リクエストパス**: `https://{{domain}}/v1/images/generations`
* **認証ヘッダー**: `Authorization: Bearer sk-your_token`

### A. クラシックテキストから画像生成（比率指定とネガティブプロンプト付き）

アスペクト比、解像度、およびネガティブプロンプトを指定して生成結果をコントロールできます。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "繁華街のストリート、雨夜のネオンの光が濡れた路面に反射している、SF実写風、シネマティックなローライト表現、4K解像度",
    "negative_prompt": "低画質、ぼやけ、崩壊、歪み、醜い",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Image-to-Image と被写体複数画像参照 (Image-to-Image / Subject Image)

`image` / `image_urls` を渡すことで Image-to-Image または被写体参照を実行できます（1 枚は Image-to-Image、複数枚は被写体参照）。
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "画像1のアニメ調キャラクターの造形を維持したまま再描画し、ポーズを保って背景に自然に融合させる",
    "image_urls": [
      "https://example.com/assets/cartoon_char.png",
      "https://example.com/assets/background_scene.png"
    ],
    "ratio": "3:4",
    "n": 1
  }'
```

---

## 2. 完全パラメータ辞書

| パラメータ | タイプ | 必須 | デフォルト値 | 説明と制限事項 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **はい** | - | 画像生成モデル（例：`kling-v3-omni`）。 |
| `prompt` | `string` | **はい** | - | 画面説明プロンプト。上限 2000 文字。 |
| `negative_prompt` | `string` | いいえ | - | ネガティブプロンプト。 |
| `ratio` / `aspect_ratio` | `string` | いいえ | `"1:1"` | アスペクト比。選択肢：`"1:1"`、`"16:9"`、`"9:16"`、`"4:3"`、`"3:4"`。 |
| `resolution` / `size` | `string` | いいえ | `"1k"` | 解像度レベル：`"1k"` / `"2k"`。 |
| `image` | `string / array` | いいえ | - | 参照画像 URL（文字列または配列）。 |
| `image_urls` | `array` | いいえ | - | 参照画像 URL 配列。 |
| `n` | `integer` | いいえ | `1` | 生成枚数。通常 `1`–`4`。 |
| `watermark` | `boolean` | いいえ | `false` | `true` 透かしあり / `false` 透かしなし。 |
| `response_format` | `string` | いいえ | `"url"` | `"url"` または `"b64_json"`。 |

---

## 3. レスポンス例 (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_kling_city.png"
    }
  ]
}
```
