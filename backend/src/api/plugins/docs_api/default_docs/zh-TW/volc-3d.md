# 火山方舟 3D 生成

OpenAI 相容：`POST /v1/3d/generations`；火山原生：`POST /api/v3/contents/generations/tasks`。[3D 生成 API](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## 能力概述

| 能力維度 | Seed3D | 影眸 Hyper3D | 數美 Hitem3D |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **文生 3D** | ✗（僅支援單圖） | ✓（僅英文 Prompt） | ✗（須傳參考圖） |
| **單圖生 3D** | ✓ | ✓ | ✓ |
| **多圖 / 多視圖生 3D** | ✗ | ✓ | ✓ |
| **輸出檔案格式** | `glb`（預設）/ `obj` / `usd` / `usdz` | `glb`（預設）/ `obj` / `fbx` / `usdz` 等 | `1=obj`（預設）/ `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **結算方式** | `usage.completion_tokens`（失敗/排隊取消退費） | 同左 | 同左 |

## 呼叫場景與請求範例

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D 單圖生 3D（`doubao-seed3d-2-0-260328`）
> **提示**：僅支援單圖輸入，不支援純文字生 3D 與多圖。

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. 影眸 Hyper3D 文生 / 圖生 3D（`hyper3d-gen2-260112`）
> **提示**：僅支援英文 Prompt，可按需附加單/多張 `images`；OpenAI 入口直接傳頂層控制欄位即可。

```json
{
  "model": "hyper3d-gen2-260112",
  "prompt": "A futuristic cybernetic robotic cat figurine, studio lighting",
  "material": "PBR",
  "mesh_mode": "Quad",
  "subdivision_level": "high",
  "file_format": "glb",
  "bbox_condition": [100, 100, 100],
  "hd_texture": true,
  "seed": 42
}
```

### C. 數美 Hitem3D 多視圖生 3D（`hitem3d-2-0-251223`）
> **提示**：支援單圖與多視圖；OpenAI 入口直接傳頂層參數，`"glb"` 等格式字串自動轉為上游整數碼 `1..5`。

```json
{
  "model": "hitem3d-2-0-251223",
  "images": [
    "https://example.com/front.png",
    "https://example.com/side.png",
    "https://example.com/back.png"
  ],
  "resolution": "1536",
  "face": 2000000,
  "request_type": 3,
  "file_format": "glb"
}
```

### D. 火山原生協定透傳（`/api/v3/contents/generations/tasks`）
```bash
curl -X POST https://{{domain}}/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed3d-2-0-260328",
    "content": [
      { "type": "image_url", "image_url": { "url": "https://example.com/object.png" } }
    ],
    "file_format": "glb",
    "subdivision_level": "medium"
  }'
```
* **查詢**：`GET /api/v3/contents/generations/tasks/{task_id}` · **取消**：`DELETE /api/v3/contents/generations/tasks/{task_id}` · **列表**：`GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## 輪詢與回應範例

### OpenAI 相容回應（`GET /v1/3d/generations/{id}`）
```json
{
  "id": "cgt-20260401000000-abcde",
  "object": "3d.generation",
  "status": "completed",
  "created": 1775000000,
  "data": [{ "url": "https://example.com/output/model.zip" }],
  "usage": { "prompt_tokens": 0, "completion_tokens": 12000, "total_tokens": 12000 }
}
```

### 火山原生回應（`GET /api/v3/contents/generations/tasks/{id}`）
```json
{
  "id": "cgt-20260401000000-abcde",
  "model": "doubao-seed3d-2-0-260328",
  "status": "succeeded",
  "content": { "file_url": "https://example.com/output/model.zip" },
  "usage": { "completion_tokens": 12000, "total_tokens": 12000 },
  "created_at": 1775000000,
  "updated_at": 1775000180
}
```
> 產物連結有效期限有限，任務完成後請及時下載儲存；開啟物件儲存持久化後會自動轉為站點永久連結。

## 完整參數字典

| 參數 | 類型 | 適用 | 說明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 通用 | 必填，模型 ID（相容自訂別名與方舟 `ep-xxx` 接入點） |
| `prompt` | `string` | Hyper3D | 英文提示詞 |
| `images` / `image_urls` | `array` | 通用 | 參考圖 URL 或 Base64 陣列；Seed3D 限 1 張，Hyper3D/Hitem3D 支援多張 |
| `file_format` | `string \| integer` | 通用 | Seed3D：`glb`(預設)/`obj`/`usd`/`usdz`；Hyper3D：`glb`(預設)等（相容 `fileformat`/`ff`）；Hitem3D：`1=obj`(預設)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz`，傳字串自動轉碼 |
| `subdivision_level` | `string` | Seed3D / Hyper3D | 面數等級：`low` / `medium`(預設) / `high`（Hyper3D 相容 `subdivisionlevel`/`sl`） |
| `seed` | `integer` | Hyper3D | 隨機種子 |
| `material` | `string` | Hyper3D | 材質類型，預設 `"PBR"`（可選 `Shaded` / `All` 等） |
| `mesh_mode` | `string` | Hyper3D | 網格形狀，預設 `"Quad"`（可選 `Raw` 等） |
| `quality_override` | `number` | Hyper3D | 自訂多邊形面數上限 |
| `addons` | `string` | Hyper3D | 紋理增強選項，如 `"HighPack"` |
| `use_original_alpha` | `boolean` | Hyper3D | 透明通道處理，預設 `false` |
| `bbox_condition` | `integer[]` | Hyper3D | 模型邊界框比例，如 `[100, 100, 100]` |
| `TAPose` | `boolean` | Hyper3D | 標準 A/T-Pose 綁定姿態，預設 `false` |
| `hd_texture` | `boolean` | Hyper3D | 高解析紋理開關，預設 `false` |
| `resolution` | `string` | Hitem3D | 解析度檔位，預設 `"1536"`（如 `"512"`/`"1024"`/`"1536"`/`"1536pro"`） |
| `face` | `integer` | Hitem3D | 目標面數，如 `2000000` |
| `request_type` | `integer` | Hitem3D | 生成類型，預設 `3` |
| `multi_images_bit` | `string` | Hitem3D | 多視圖方位位圖標識 |
| `callback_url` | `string` | 通用 | 非同步終態通知回呼位址，須公網 HTTPS |
| `content` | `array` | 火山原生 | 原生 `/api/v3/contents/generations/tasks` 多模態陣列 |

> OpenAI 入口直接傳頂層參數即可；火山原生入口依官方文件將 Hyper3D / Hitem3D 控制項以 `--<參數> <值>` 寫入 `content.text`。
