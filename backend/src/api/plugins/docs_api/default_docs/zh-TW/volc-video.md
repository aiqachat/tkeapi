# Seedance 影片生成

OpenAI 相容：`POST /v1/video/generations`。原生路徑：`/api/v3/contents/generations/tasks`。[影片生成 API](https://www.volcengine.com/docs/82379/1520757)

## 能力概述

| 能力維度 | 子項 | Seedance 2.5 | Seedance 2.0 | Seedance 2.0 fast | Seedance 2.0 mini |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Model ID** | — | `doubao-seedance-2-5-260628` | `doubao-seedance-2-0-260128` | `doubao-seedance-2-0-fast-260128` | `doubao-seedance-2-0-mini-260615` |
| **文字生成影片** | — | ✓ | ✓ | ✓ | ✓ |
| **首影格生成影片** | — | ✓ | ✓ | ✓ | ✓ |
| **首尾影格生成影片** | — | ✓ | ✓ | ✓ | ✓ |
| **全模態參考** | 圖片參考 | ✓ | ✓ | ✓ | ✓ |
| **全模態參考** | 影片參考 | ✓ | ✓ | ✓ | ✓ |
| **全模態參考** | 音訊參考 | ✓ | ✗（須搭配圖片/影片） | ✗（須搭配圖片/影片） | ✗（須搭配圖片/影片） |
| **全模態參考** | 組合參考（圖片+音訊 / 圖片+影片 / 影片+音訊 / 圖片+影片+音訊） | ✓ | ✓ | ✓ | ✓ |
| **編輯影片** | — | ✓ | ✓ | ✓ | ✓ |
| **延長影片** | — | ✓ | ✓ | ✓ | ✓ |
| **生成有聲影片** | — | ✓ | ✓ | ✓ | ✓ |
| **參考素材數量上限** | — | 50（30 張圖 + 10 部影片 + 10 段音訊） | 15（9 張圖 + 3 部影片 + 3 段音訊） | 15（9 張圖 + 3 部影片 + 3 段音訊） | 15（9 張圖 + 3 部影片 + 3 段音訊） |
| **聯網搜尋工具** | — | ✓ | ✓ | ✓ | ✓ |
| **樣片模式** | — | ✓ | ✗ | ✗ | ✗ |
| **回傳尾影格** | — | ✓ | ✓ | ✓ | ✓ |
| **輸出影片規格** | 輸出解析度 | 480p（8bit 位元深度）、720p（8bit 位元深度）、1080p（10bit 位元深度） | 480p（8bit 位元深度）、720p（8bit 位元深度）、1080p（8bit 位元深度）、4k（10bit 位元深度） | 480p（8bit 位元深度）、720p（8bit 位元深度） | 480p（8bit 位元深度）、720p（8bit 位元深度） |
| **輸出影片規格** | 輸出長寬比 | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive |
| **輸出影片規格** | 輸出時長 | 4~30 秒；-1（在有效時長內由模型自動選擇最佳時長） | 4~15 秒；-1（在有效時長內由模型自動選擇最佳時長） | 4~15 秒；-1（在有效時長內由模型自動選擇最佳時長） | 4~15 秒；-1（在有效時長內由模型自動選擇最佳時長） |
| **輸出影片規格** | 輸出影片格式 | mp4, mov | mp4 | mp4 | mp4 |
| **離線推論** | — | ✗ | ✗ | ✗ | ✗ |

## 呼叫場景與請求範例

時長 `4`–`30` 或 `-1`，解析度 `480p`/`720p`/`1080p`，參考最多 50（圖 30 + 影片 10 + 音訊 10）。

| 場景 | Body | 2.5 限制 |
| :--- | :--- | :--- |
| 文字生成影片 | 僅 `prompt` | 無 |
| 首影格 / 首尾影格 | `images`：`first_frame` / `last_frame` | `ratio=adaptive` |
| 參考生成影片 | `reference_*` + `omni_reference_task_type=auto` | 參考影片建議 4–30 秒 |
| 編輯 | `reference_video` + `omni_reference_task_type=edit` | `ratio=adaptive`，`duration=-1` |
| 延長 | `reference_video` + `omni_reference_task_type=extend` | `ratio=adaptive`；時長 4–30 或 `-1` |
| 樣片預覽 (Draft) | `draft=true` | 僅支援 `480p`（省略時自動預設），計費同一般 480p，7 天有效 |
| 樣片轉正片 | `draft_task_id` + `resolution` | 自動繼承樣片 Prompt 與素材，指定目標解析度生成正片 |

```http
POST https://{{domain}}/v1/video/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### 文字生成影片
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "一隻穿紅大衣的小貓在雪地裡抓雪花，電影微距",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```
`duration` 可改為 `30` 或 `-1`（模型自選）。

### 圖片生成影片（首影格 / 首尾影格）
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "畫面從日出過渡到雷雨，女孩對著鏡頭說茄子，環繞運鏡",
  "images": [
    {"url": "https://example.com/first.png", "role": "first_frame"},
    {"url": "https://example.com/last.png", "role": "last_frame"}
  ],
  "ratio": "adaptive",
  "duration": 5,
  "generate_audio": true
}
```
只要首影格時去掉 `last_frame` 那一項。兩張純 URL 也會依首/尾影格推論。

### 參考生成影片
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "角色與參考圖一致，動作跟隨參考影片，節奏貼合參考音訊",
  "images": [{"url": "https://example.com/char.png", "role": "reference_image"}],
  "videos": [{"url": "https://example.com/motion.mp4", "role": "reference_video"}],
  "audios": [{"url": "https://example.com/bgm.mp3", "role": "reference_audio"}],
  "ratio": "16:9",
  "duration": 12,
  "generate_audio": true,
  "omni_reference_task_type": "auto"
}
```
可只傳圖、只傳影片或只傳音訊（2.5）。`role` 與 `type` 等價。

### 影片編輯
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "將外套改為紅色，構圖與運鏡不變",
  "videos": [{"url": "https://example.com/edit.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": -1,
  "generate_audio": true,
  "omni_reference_task_type": "edit",
  "output_format": "mov"
}
```

### 影片延長
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "延續故事，人物繼續走入街道",
  "videos": [{"url": "https://example.com/clip.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": 11,
  "generate_audio": true,
  "omni_reference_task_type": "extend",
  "output_format": "mov"
}
```

### 樣片預覽與轉正片（Draft Mode）

Seedance 2.5 支援兩階段樣片模式：先低成本生成 480p 預覽樣片，滿意後再轉成高畫質正式影片。

#### 階段 1：生成 480p 預覽樣片
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "一隻穿紅大衣的小貓在雪地裡抓雪花，電影微距",
  "draft": true
}
```
> **提示**：設定 `"draft": true` 後無需傳入解析度，系統預設按 `480p` 提交，計費與一般 480p 影片一致。提交成功後取得任務 ID，該樣片任務 ID 有效期為 **7 天**。

#### 階段 2：基於樣片生成高畫質正片
```json
{
  "model": "doubao-seedance-2-5",
  "draft_task_id": "cgt-xxxxxxxx",
  "resolution": "1080p"
}
```
> **提示**：傳入 `draft_task_id`（填入 7 天內的樣片任務 ID）與目標解析度（如 `720p` / `1080p`），模型會自動繼承原樣片的 Prompt、參考素材、長寬比與種子，無需重複傳遞入參。

`omni_reference_task_type`：`auto`（依提示詞判斷，不符限制時非同步報錯）/ `edit` / `extend`（提交時前置驗證）。提示詞須與類型一致（編輯：修改/替換/加上/去掉；延長：延長/延續/續寫）。

`output_format`：`mp4`（預設，相容性佳）/ `mov`（編輯、延長推薦，後期調色用）。

常用可選：`web_search`、`watermark`、`return_last_frame`、`seed`。已有官方 `content` 則整包透傳，不要再疊加 `prompt`/`images`。

### 回應（OpenAI 相容）

`POST /v1/video/generations` 立即回傳任務 ID：

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "pending",
  "created": 1719441600
}
```

`GET /v1/video/generations/{id}` 完成時：

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "completed",
  "created": 1719441600,
  "data": [{ "url": "https://example.com/output/seedance.mp4" }],
  "usage": {
    "prompt_tokens": 128,
    "completion_tokens": 256,
    "total_tokens": 384
  }
}
```

成片取 `data[0].url`。`usage` 為 OpenAI token 消耗；上游未回傳時為 0。失敗時 `status` 為 `failed`，帶 `error`。

## 完整參數字典說明

| 參數 | 型別 | 必填 | 說明 |
| :--- | :--- | :--- | :--- |
| `model` | string | 是 | 推薦 `doubao-seedance-2-5` |
| `prompt` | string | 是 | 畫面 / 編輯 / 延長意圖 |
| `images` / `image_urls` | array | 否 | URL 或 `{url, role}`：`first_frame` / `last_frame` / `reference_image` |
| `videos` | array | 否 | `{url, role: "reference_video"}` |
| `audios` | array | 否 | `{url, role: "reference_audio"}`；2.5 可僅傳音訊 |
| `resolution` | string | 否 | 2.5：`480p` / `720p` / `1080p` |
| `ratio` | string | 否 | `21:9` `16:9` `4:3` `1:1` `3:4` `9:16` `adaptive` |
| `duration` | integer | 否 | 2.5：`4`–`30` 或 `-1`（模型自選） |
| `omni_reference_task_type` | string | 否 | 全模態任務類型：`auto` / `edit` / `extend`。`edit`/`extend` 提交時驗證；`auto` 不符限制則非同步報錯 |
| `output_format` | string | 否 | `mp4`（預設）/ `mov`（編輯、延長推薦） |
| `generate_audio` | boolean | 否 | `true` 生成音軌（預設） / `false` 靜音 |
| `watermark` | boolean | 否 | `true` 加浮水印 / `false` 不加浮水印（預設） |
| `return_last_frame` | boolean | 否 | `true` 回傳尾影格圖連結 / `false` 不回傳（預設） |
| `web_search` | boolean | 否 | `true` 開啟 / `false` 關閉聯網搜尋（預設） |
| `seed` | integer | 否 | 亂數種子整數（`-1` 或未傳為隨機） |
| `camera_fixed` | boolean | 否 | `true` 固定鏡頭 / `false` 自由運鏡（預設） |
| `content` | array | 否 | 官方多模態陣列，有則直通透傳 |
| `draft` | boolean | 否 | `true` 開啟 480p 樣片預覽 / `false` 正常正片（預設） |
| `draft_task_id` | string | 否 | 樣片轉正片時引用的樣片任務 ID（7 天內有效） |

`role` 與 `type` 等價。

---

## 2.0 及更早版本

`doubao-seedance-2-0`（及 fast/mini）：將上方範例的 `model` 換成對應 ID。時長為 `4`–`15` 或 `-1`；解析度可達 `4k`（非 fast/mini）；首影格不強制 `adaptive`；參考上限 15（圖 9 + 影片 3 + 音訊 3），不能只傳音訊。

```json
{
  "model": "doubao-seedance-2-0",
  "prompt": "一隻穿紅大衣的小貓在雪地裡抓雪花，電影微距",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 5,
  "generate_audio": true
}
```
