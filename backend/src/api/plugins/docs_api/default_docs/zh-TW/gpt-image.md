# GPT 影像生成

本指南中的呼叫範例遵循 **OpenAI Images 官方規範**。介面與 OpenAI 官方參數 **100% 完全相容**，您既可直接使用 OpenAI 官方 SDK（如 Python / Node.js `openai` 函式庫）或原生參數直接呼叫，也可透過平台提供的增強擴充功能（如直接傳入網路圖片 URL、多圖參考陣列等）快速串接，無需更改現有商業邏輯。

官方文件參考：[圖片生成 API (Generate)](https://developers.openai.com/api/reference/resources/images/methods/generate?site_locale=en)、[圖片編輯 API (Edit)](https://developers.openai.com/api/reference/resources/images/methods/edit?site_locale=en)。

---

## 1. 基礎呼叫位址 (Endpoint)

* **文生圖 (Generations)**: `POST https://{{domain}}/v1/images/generations`
* **影像編輯與重繪 (Edits)**: `POST https://{{domain}}/v1/images/edits`
* **驗證方式**: `Authorization: Bearer sk-your_token`
* **請求格式**: `application/json`（推薦，支援網路圖片 URL 直傳）或 `multipart/form-data`（官方二進位檔案直傳）

---

## 2. 常用模型推薦 (Models)

| 模型 ID | 特點與定位 | 建議使用情境 |
| :--- | :--- | :--- |
| `gpt-image-2.5-flare` | **推薦主力模型**。速度最快、成本最優、畫質細膩且指令遵循極為出色 | 生產環境預設首選，適合高並發生成、日常配圖與互動式應用 |
| `gpt-image-2.5-sunburst` | **旗艦高精模型**。超大算力、極致細節與複雜畫面構圖能力達到頂峰 | 商業視覺設計、海報大圖輸出、複雜場景與對微觀質感要求嚴苛的情境 |
| `gpt-image-2` | 上一代經典基座模型，向前相容性佳 | 相容歷史舊工作流程與既有業務系統 |

---

## 3. 解析度標準速查表 (Size & Aspect Ratio)

介面支援官方標準比例與自訂尺寸，開發者可直接使用下方標準解析度（無需手動計算倍數）：

| 比例類型 | 長寬比 | 1K 標準畫質 (預設推薦) | 2K 高畫質 | 4K 超高畫質 (頂級畫質) | 典型應用情境 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **方形正圖** | `1:1` | `1024x1024` | `2048x2048` | `2880x2880` | 頭像、商品主圖、方圖設計 |
| **橫式寬螢幕/影片** | `16:9` | `1280x720` | `2048x1152` | `3840x2160` | 電腦桌布、橫式影片封面、簡報 |
| **直式手機/海報** | `9:16` | `720x1280` | `1152x2048` | `2160x3840` | 手機桌布、短影音封面、直式海報 |
| **傳統橫向畫幅** | `4:3` | `1024x768` | `2048x1536` | `3264x2448` | 平板展示、傳統顯示裝置 |
| **傳統直向畫幅** | `3:4` | `768x1024` | `1536x2048` | `2448x3264` | 電商詳情頁、小紅書圖文配圖 |
| **單眼攝影橫向畫幅** | `3:2` | `1536x1024` | `2048x1360` | `3504x2336` | 專業攝影插畫、畫冊跨頁 |
| **單眼攝影直向畫幅** | `2:3` | `1024x1536` | `1360x2048` | `2336x3504` | 肖像寫真攝影、書籍封面 |
| **電影級超寬螢幕** | `21:9` | `1344x576` | `2016x864` | `3840x1648` | 電影寬銀幕質感、超寬螢幕桌布 |
| **自適應構圖** | `auto` | 由模型依 prompt 語意智慧推斷最佳尺寸 | - | 通用自由創作 |

> [!TIP]
> **自訂任意解析度規範**：支援傳入任意 `WIDTHxHEIGHT`（如 `1536x864`），需滿足：
> 1. **16 的倍數**：寬度與高度均必須為 16 的整數倍；
> 2. **長寬比限制**：長短邊比例介於 `1:3` 到 `3:1` 之間（即 `0.33 <= W/H <= 3.0`）；
> 3. **像素總數區間**：總像素數需在 `[655,360, 8,294,400]` 內，單邊最大支援 `3840`（超過 `2560x1440` 的 4K 級別計算耗時略長）。

---

## 4. 核心請求參數說明

| 參數名稱 | 型別 | 必填 | 預設值 | 詳細功能說明與取值建議 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **是** | - | 模型名稱，推薦 `gpt-image-2.5-flare`、`gpt-image-2.5-sunburst`（舊版為 `gpt-image-2`） |
| `prompt` | `string` | **是** | - | 畫面內容、視覺藝術風格、構圖與環境細節描述（最長約 32,000 字元） |
| `size` | `string` | 否 | `auto` | 輸出解析度，可傳入上表預設尺寸（如 `1024x1024`、`3840x2160`）或符合規範的自訂尺寸 |
| `quality` | `string` | 否 | `auto` | **畫質等級檔位**：<br>• `auto`: 智慧自適應（預設）；<br>• `low`: 低耗快速，用於概念構思草圖與極速驗證；<br>• `medium`: 均衡日常互動；<br>• `high`: 推薦生產環境檔位，細節豐富自然；<br>• `xhigh` / `max`: **GPT-Image-2.5 獨佔頂級畫質**，光影微距、微觀毛髮與複雜材質極致逼真，適合商業印刷。 |
| `background` | `string` | 否 | `auto` | **背景透明度控制**：<br>• `auto`: 自動識別（預設）；<br>• `transparent`: **生成透明背景圖**（免去背），**必須搭配 `output_format="png"` 或 `"webp"`**；<br>• `opaque`: 強制實體場景背景。 |
| `output_format` | `string` | 否 | `png` | **圖片編碼格式**：`png`（無損/支援透明）、`webp`（現代高壓縮/支援透明）、`jpeg`（標準有損/不支援透明） |
| `output_compression` | `integer` | 否 | `100` | **圖片壓縮率**：`0` ~ `100`，僅對 `webp` 或 `jpeg` 生效，數值越小檔案體積越輕量 |
| `moderation` | `string` | 否 | `auto` | **內容審核安全策略**：`auto`（標準官方安全過濾）或 `low`（放寬過濾限制，減少特定藝術創作或醫療人體結構誤攔截） |
| `n` | `integer` | 否 | `1` | 單次生成的圖片張數（`1` ~ `10`） |
| `response_format` | `string` | 否 | `url` | **回傳格式**：`url`（圖片連結）或 `b64_json`（Base64 編碼資料） |
| `image` | `file / string / array` | 否 | - | **僅用於 `/v1/images/edits`**：編輯底圖與參考圖。**支援單張或多張圖片**（最多 16 張）：<br>• **單圖**：傳入單張圖片 URL 字串或單一 Form-Data 檔案；<br>• **多圖**：傳入圖片 URL 陣列（如 `["https://...", "https://..."]`）或多次指定 `-F "image=@file1" -F "image=@file2"`；<br>• 相容別名：同時相容 `images` 或 `image_urls` 陣列。 |
| `mask` | `file / string` | 否 | - | **僅用於 `/v1/images/edits`**：編輯遮罩。需為包含 Alpha 透明通道的 PNG 圖，透明區域（Alpha=0）即為局部重繪目標區域 |

---

## 5. 文生圖核心情境實戰 (Text-to-Image)

### A. 常用快速串接 (極簡呼叫)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "一位極簡主義風格的太空人站在紅色火星表面，背景是壯麗的浩瀚星空與銀河",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. 4K 超高畫質桌布級生成 (16:9 + 頂級 max 畫質)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-sunburst",
    "prompt": "雨夜未來賽博龐克大都市，濕漉漉的街道倒映著霓虹燈光，飛艇在摩天大樓群間穿梭，超高解析度極致細節",
    "size": "3840x2160",
    "quality": "max",
    "output_format": "png",
    "n": 1
  }'
```

### C. 免去背純透明背景圖 (Transparent Background)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "一枚立體質感玻璃資料夾圖示，極簡現代設計，乾淨邊緣，完全透明背景，無陰影無雜質",
    "size": "1024x1024",
    "background": "transparent",
    "output_format": "png"
  }'
```

---

## 6. 影像編輯與局部重繪全功能 (Image Edits)

支援 JSON 網路圖片直傳（無需下載檔案）與官方 Form-Data 檔案直傳。

### A. 單圖 / 多圖 JSON 編輯（直接傳圖片 URL，最多 16 張）

單圖傳入單一 URL 字串；多圖傳入 URL 陣列實現多圖融合與風格遷移：

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": [
      "https://example.com/assets/character.png",
      "https://example.com/assets/cyberpunk_style.png"
    ],
    "prompt": "保持人物主體特徵與臉孔不變，將人物融入第二張圖的未來賽博龐克風格與服飾中",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. 局部遮罩塗抹重繪 (Mask Inpainting)

透過 `mask` 指定透明遮罩圖，透明通道（Alpha=0）部分即為重繪替換區域：

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/my_avatar.png",
    "mask": "https://example.com/assets/mask_face.png",
    "prompt": "在遮罩塗抹的臉部區域戴上一副酷炫的飛行員反光墨鏡，保持逼真光影",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### C. 官方 Form-Data（本機二進位檔案直接上傳）

支援單個 `-F "image=@file.png"` 或多個 `-F "image=@file1.png" -F "image=@file2.png"` 直傳：

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/my_avatar.png" \
  -F "mask=@/path/to/mask_face.png" \
  -F "prompt=在遮罩塗抹的區域加上一副酷炫的墨鏡，保持逼真光影" \
  -F "size=1024x1024" \
  -F "quality=high" \
  -F "n=1"
```

---

## 7. 回傳範例 (200 OK)

### 預設 URL 回傳格式：
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_astronaut_gptimage25.png"
    }
  ]
}
```

### Base64 回傳格式（請求傳入 `"response_format": "b64_json"` 時）：
```json
{
  "created": 1719441600,
  "data": [
    {
      "b64_json": "iVBORw0KGgoAAAANSUhEUgAABAAAAAQACAIAAAD..."
    }
  ]
}
```
