# Kling 影像生成

OpenAI 相容：`POST /v1/images/generations`。原生路徑：`/v1/images/generations`、`/v1/images/omni-image`。

---

## 1. 提交生圖任務程式碼範例 (POST)

* **HTTP Method**: `POST`
* **請求路徑**: `https://{{domain}}/v1/images/generations`
* **驗證標頭**: `Authorization: Bearer sk-your_token`

### A. 經典文生圖（含比例控制與負向提示詞）

您可以透過指定比例、解析度和負向提示詞來控制生成效果。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "繁華都市街頭，雨夜的霓虹燈影倒映在濕滑的路面上，科幻寫實風格，電影級弱光表現，4K解析度",
    "negative_prompt": "低畫質，模糊，崩壞，變形，醜陋",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. 圖生圖與主體多圖參考 (Image-to-Image / Subject Image)

傳入 `image` / `image_urls` 即可進行圖生圖或主體參考（1 張為圖生圖，多張為主體參考）。
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "將圖一中的卡通角色造型，重繪融入到背景中，動作保持一致",
    "image_urls": [
      "https://example.com/assets/cartoon_char.png",
      "https://example.com/assets/background_scene.png"
    ],
    "ratio": "3:4",
    "n": 1
  }'
```

---

## 2. 完整參數字典說明

| 參數 | 型別 | 必填 | 預設值 | 描述與限制 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **是** | - | 影像生成模型，如 `kling-v3-omni`。 |
| `prompt` | `string` | **是** | - | 畫面描述提示詞，上限 2000 字元。 |
| `negative_prompt` | `string` | 否 | - | 負向提示詞。 |
| `ratio` / `aspect_ratio` | `string` | 否 | `"1:1"` | 畫面比例。可選 `"1:1"`、`"16:9"`、`"9:16"`、`"4:3"`、`"3:4"`。 |
| `resolution` / `size` | `string` | 否 | `"1k"` | 解析度檔位：`"1k"` / `"2k"`。 |
| `image` | `string / array` | 否 | - | 參考圖片 URL（字串或陣列）。 |
| `image_urls` | `array` | 否 | - | 參考圖 URL 陣列。 |
| `n` | `integer` | 否 | `1` | 生成張數，通常 `1`–`4`。 |
| `watermark` | `boolean` | 否 | `false` | `true` 加浮水印 / `false` 不加浮水印。 |
| `response_format` | `string` | 否 | `"url"` | `"url"` 或 `"b64_json"`。 |

---

## 3. 回傳結果範例 (200 OK)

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
