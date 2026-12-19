# 火山方舟 3D 生成

OpenAI 兼容：`POST /v1/3d/generations`；火山原生：`POST /api/v3/contents/generations/tasks`。[3D 生成 API](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## 能力概述

| 能力维度 | Seed3D | 影眸 Hyper3D | 数美 Hitem3D |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **文生 3D** | ✗（仅支持单图） | ✓（仅英文 Prompt） | ✗（须传参考图） |
| **单图生 3D** | ✓ | ✓ | ✓ |
| **多图 / 多视图生 3D** | ✗ | ✓ | ✓ |
| **输出文件格式** | `glb`（默认）/ `obj` / `usd` / `usdz` | `glb`（默认）/ `obj` / `fbx` / `usdz` 等 | `1=obj`（默认）/ `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **结算方式** | `usage.completion_tokens`（失败/排队取消退费） | 同左 | 同左 |

## 调用场景与请求示例

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D 单图生 3D（`doubao-seed3d-2-0-260328`）
> **提示**：仅支持单图输入，不支持纯文本生 3D 与多图。

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. 影眸 Hyper3D 文生 / 图生 3D（`hyper3d-gen2-260112`）
> **提示**：仅支持英文 Prompt，可按需附加单/多张 `images`；OpenAI 入口直接传顶层控制字段即可。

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

### C. 数美 Hitem3D 多视图生 3D（`hitem3d-2-0-251223`）
> **提示**：支持单图与多视图；OpenAI 入口直接传顶层参数，`"glb"` 等格式字符串自动转为上游整型码 `1..5`。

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

### D. 火山原生协议透传（`/api/v3/contents/generations/tasks`）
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
* **查询**：`GET /api/v3/contents/generations/tasks/{task_id}` · **取消**：`DELETE /api/v3/contents/generations/tasks/{task_id}` · **列表**：`GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## 轮询与响应示例

### OpenAI 兼容响应（`GET /v1/3d/generations/{id}`）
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

### 火山原生响应（`GET /api/v3/contents/generations/tasks/{id}`）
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
> 产物链接有效期有限，任务完成后请及时下载保存；开启对象存储持久化后会自动转为站点永久链接。

## 完整参数字典

| 参数 | 类型 | 适用 | 说明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 通用 | 必填，模型 ID（兼容自定义别名与方舟 `ep-xxx` 接入点） |
| `prompt` | `string` | Hyper3D | 英文提示词 |
| `images` / `image_urls` | `array` | 通用 | 参考图 URL 或 Base64 数组；Seed3D 限 1 张，Hyper3D/Hitem3D 支持多张 |
| `file_format` | `string \| integer` | 通用 | Seed3D：`glb`(默认)/`obj`/`usd`/`usdz`；Hyper3D：`glb`(默认)等（兼容 `fileformat`/`ff`）；Hitem3D：`1=obj`(默认)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz`，传字符串自动转码 |
| `subdivision_level` | `string` | Seed3D / Hyper3D | 面数等级：`low` / `medium`(默认) / `high`（Hyper3D 兼容 `subdivisionlevel`/`sl`） |
| `seed` | `integer` | Hyper3D | 随机种子 |
| `material` | `string` | Hyper3D | 材质类型，默认 `"PBR"`（可选 `Shaded` / `All` 等） |
| `mesh_mode` | `string` | Hyper3D | 网格形状，默认 `"Quad"`（可选 `Raw` 等） |
| `quality_override` | `number` | Hyper3D | 自定义多边形面数上限 |
| `addons` | `string` | Hyper3D | 纹理增强选项，如 `"HighPack"` |
| `use_original_alpha` | `boolean` | Hyper3D | 透明通道处理，默认 `false` |
| `bbox_condition` | `integer[]` | Hyper3D | 模型边界框比例，如 `[100, 100, 100]` |
| `TAPose` | `boolean` | Hyper3D | 标准 A/T-Pose 绑定姿态，默认 `false` |
| `hd_texture` | `boolean` | Hyper3D | 高清纹理开关，默认 `false` |
| `resolution` | `string` | Hitem3D | 分辨率档位，默认 `"1536"`（如 `"512"`/`"1024"`/`"1536"`/`"1536pro"`） |
| `face` | `integer` | Hitem3D | 目标面数，如 `2000000` |
| `request_type` | `integer` | Hitem3D | 生成类型，默认 `3` |
| `multi_images_bit` | `string` | Hitem3D | 多视图方位位图标识 |
| `callback_url` | `string` | 通用 | 异步终态通知回调地址，须公网 HTTPS |
| `content` | `array` | 火山原生 | 原生 `/api/v3/contents/generations/tasks` 多模态数组 |

> OpenAI 入口直接传顶层参数即可；火山原生入口按官方文档将 Hyper3D / Hitem3D 控制项以 `--<参数> <值>` 写入 `content.text`。
