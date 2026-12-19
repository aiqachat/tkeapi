# Qwen 圖片生成

OpenAI 相容：`POST /v1/images/generations`。原生路徑：`/api/v1/services/aigc/multimodal-generation/generation`。[圖片生成 API](https://help.aliyun.com/zh/model-studio/qwen-image-generation-and-editing-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_2_0_0.4ef45598uDMl78)

> 模型 ID 以平台「開放模型清單」為準。OpenAI 相容路徑請用 **`prompt` + `image` / `image_urls`**；不支援 `messages`、`style`、`quality`。

---

## 1. OpenAI 相容串接 (POST)

* **路徑**: `https://{{domain}}/v1/images/generations`
* **驗證**: `Authorization: Bearer sk-your_token`

### A. 文字生圖

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "賽博龐克城市夜景，霓虹倒影，超清寫實，電影級構圖",
    "size": "1024*1024",
    "n": 1,
    "response_format": "url"
  }'
```

### B. 單圖參考 / 圖生圖

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "參考圖中人物，站在圖書館窗邊遠眺，電影感自然光",
    "image": "https://example.com/assets/character_face.jpg",
    "size": "1024*1024",
    "n": 1
  }'
```

### C. 多圖參考生圖

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "參考圖一角色外形與圖二場景氛圍，統一插畫風格，暖色自然光",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/scene.png"
    ],
    "size": "1280*720",
    "n": 2
  }'
```

### D. 負向提示詞

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "賽博龐克城市夜景，霓虹倒影，超清寫實",
    "negative_prompt": "模糊，低畫質，變形，浮水印",
    "size": "1024*1024",
    "n": 1
  }'
```

---

## 2. OpenAI 相容參數字典

| 參數 | 型別 | 必填 | 說明 |
| :--- | :--- | :---: | :--- |
| `model` | `string` | 是 | 如 `qwen-image-3.0-pro` |
| `prompt` | `string` | 是 | 畫面描述 |
| `negative_prompt` | `string` | 否 | 負向提示詞 |
| `image` | `string / array` | 否 | 參考圖 URL；單張字串或 URL 陣列 |
| `image_urls` | `array` | 否 | 多圖參考 URL 陣列（與 `image` 陣列等價，任選其一） |
| `size` | `string` | 否 | 如 `1024*1024`、`1280*720`；`1024x1024` 自動轉為 `*` |
| `n` | `integer` | 否 | 生成張數，預設 `1` |
| `response_format` | `string` | 否 | `url`（預設，圖片連結）或 `b64_json`（Base64 編碼） |

---

## 3. 阿里百煉原生路由（簡要）

| 能力 | 路徑 |
| :--- | :--- |
| 影像提交 | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| 非同步查詢 | `GET /api/v1/tasks/{task_id}` |

已含官方 `input` / `parameters` 結構時可原樣透傳；非同步任務須標頭 `X-DashScope-Async: enable`。

---

## 4. 回傳範例 (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/qwen_img_1.png" },
    { "url": "https://example.com/output/qwen_img_2.png" }
  ]
}
```
