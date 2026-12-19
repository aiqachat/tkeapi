# Seedream图像生成

OpenAI 兼容：`POST /v1/images/generations`。原生路径：`/api/v3/images/generations`。[Seedream 5.5 官方文档](https://docs.volcengine.com/docs/ark/seedream-5-5?lang=zh) · [Image Generation API](https://www.volcengine.com/docs/82379/1541523)

> [!IMPORTANT]
> **模型能力核心差异**：
> * **Seedream 5.5 (`doubao-seedream-5-5-261028`)**【最新旗舰】：全面升级**多轮编辑一致性**、**文生 / 多图原生 RGBA 透明图片**（最多 10 张普通参考图，无需带透明通道）、**精细图层拆分**（1 底图 + 最多 **99** 图层，支持 `layer_decomposition_options.max_images` 控数）及**富文本 OCR**（`text_recognition: true`）；默认 `output_format: "png"`、`background: "auto"`。**不支持组图（单图 `n=1`）、联网搜索与流式**。
> * **Seedream 5.0 Flash (`doubao-seedream-5-0-flash-260915`)**【极速首选】 / **5.0 Pro (`doubao-seedream-5-0-pro-260628`)**：支持单图、交互编辑、图层拆分（1 底图 + 最多 16 图层）与单图透明背景（输入图须为带透明通道 PNG）；默认 `output_format: "jpeg"`、`background: "opaque"`。**不支持组图（`n=1`）、富文本 OCR、联网搜索与流式**。
> * **Seedream 5.0 Lite (`doubao-seedream-5-0-260128`) / 4.5 (`doubao-seedream-4-5-251128`)**【组图首选】：支持**组图生成（`n: 2~15`）**、联网搜索（仅 5.0 Lite）与流式输出；不支持图层拆分、透明背景、富文本 OCR 与交互编辑。

---

## 1. 提交示例 (POST)

* **路径**: `https://{{domain}}/v1/images/generations`
* **鉴权**: `Authorization: Bearer sk-your_token`

### A. 文生单图（推荐 Seedream 5.5 / 5.0 Flash）

单图生成，`n` 必须为 `1` 或省略。旗舰推荐 5.5，极速高性价比推荐 5.0 Flash。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "一只穿着红色唐装的小柴犬，坐在大门红灯笼下拜年，国潮插画风格，喜庆温馨",
    "size": "2K",
    "watermark": false
  }'
```

### B. 文生组图（仅 5.0 Lite / 4.5 支持）

一次生成一组连贯图片。直接传 OpenAI 标准参数 `n`（2–15），网关自动转换为官方 `sequential_image_generation: "auto"` 与 `sequential_image_generation_options: {"max_images": n}`（亦可直接传官方原生参数）。**5.5 / 5.0 Flash / 5.0 Pro 均不支持组图**。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-0-260128",
    "prompt": "一组四格连环漫画，讲述小猫探索奇幻森林的冒险旅程，治愈温暖插画风格",
    "size": "2K",
    "n": 4,
    "watermark": false
  }'
```

### C. 图生图 / 多图参考与多轮一致性编辑

5.5 / 5.0 Flash / 5.0 Pro 支持 1–10 张参考图（单图输出，支持 `<bbox>x1 y1 x2 y2</bbox>` 坐标交互重绘）；5.0 Lite / 4.5 支持 1–14 张参考图（可组图输出）。**Seedream 5.5 重点强化多轮编辑一致性**：每轮以上一轮输出图作为 `image`，建议基于 RGB 图并设 `background: "opaque"` 以保持主体与未编辑区域稳定。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "让人物戴上一副复古圆框太阳镜，保持人物面部特征、发型、服装、背景和画面构图不变",
    "image": [
      "https://example.com/assets/portrait_round1.png"
    ],
    "size": "2K",
    "output_format": "png",
    "background": "opaque",
    "watermark": false
  }'
```

### D. 原生 RGBA 透明背景图片（`background: "transparent"`）

* **Seedream 5.5**：支持**文生图直接生成 RGBA**，以及**图生图（1–10 张普通参考图，无需带透明通道）**，适用于贴纸、图标、商品素材等场景。
* **Seedream 5.0 Flash / Pro**：仅支持图生图且限输入 1 张带透明通道的 PNG 图片。
* 设 `background: "transparent"` 时，`output_format` **必须为 `png`**（传 `jpeg` 会报错）。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "透明亚克力立牌，圣诞主题手账拼贴风，四周白色细描边，设为透明背景",
    "size": "2K",
    "output_format": "png",
    "background": "transparent",
    "watermark": false
  }'
```

### E. 精细图层拆分与富文本 OCR（`layer_decomposition`）

* **Seedream 5.5**：输入 1 张图，最多输出 **1 张底图（`z_index=0`）+ 99 个透明 PNG 图层**；可通过 `layer_decomposition_options.max_images`（`2–100`，默认 `30`）控制输出上限与精细度，并开启 `text_recognition: true` 提取规整文字图层的富文本 OCR（内容、逐行坐标与样式）。
* **Seedream 5.0 Flash / Pro**：最多输出 1 张底图 + 16 个透明 PNG 图层，不支持 `layer_decomposition_options` 与富文本 OCR。
* 注意：图层拆分场景**不可传入 `background`**（传入报错）；`output_format` 仅控制底图格式，图层恒为透明 PNG；`size` 默认 `auto`。

```json
{
  "model": "doubao-seedream-5-5-261028",
  "prompt": "将海报中的标题文字、主体插画和装饰元素分别拆分为独立图层，底图自然补全",
  "image": "https://example.com/poster.png",
  "layer_decomposition": true,
  "layer_decomposition_options": {
    "max_images": 30,
    "text_recognition": true
  },
  "size": "auto",
  "output_format": "png",
  "watermark": false
}
```

---

## 2. 完整参数字典

| 参数 | 类型 | 必填 | 默认值 | 描述与取值范围 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | string | **是** | - | `doubao-seedream-5-5-261028`（最新旗舰）、`doubao-seedream-5-0-flash-260915`（极速）、`doubao-seedream-5-0-pro-260628`（5.0 高精）或 `doubao-seedream-5-0-260128`（组图/联网） |
| `prompt` | string | 条件 | - | 画面描述或编辑指令（支持中英等多语言；图层拆分可留空自动全图拆分） |
| `image` / `image_urls` | string / array | 否 | - | 参考图 URL 或小写格式 Base64（`data:image/png;base64,...`）。5.5 / 5.0 Flash / Pro 图片生成支持 1–10 张（≤30 MB，宽高比 `[1/16, 16]`，总像素 `[196, 6000×6000]`）；图层拆分仅限单张 `png/jpeg`（总像素 `[512×512, 6000×6000]`）；Lite/4.5 支持 1–14 张 |
| `size` / `resolution` | string | 否 | `"2K"`（拆层 `"auto"`） | 两种方式不可混用：①档位：5.5 / 5.0 Flash / Pro 生图支持 `1K` / `1.5K` / `2K`，拆层支持 `1K` / `1.5K` / `2K` / `auto`；Lite 支持 `2K` / `3K` / `4K`。②精确像素 `宽x高`（仅生图，如 `"2880x1440"`）：5.5 / 5.0 Flash / Pro 总像素 `[1280×720, 2048×2048×1.1025]`（`921600`–`4624220`），宽高比 `[1/16, 16]` |
| `n` | integer | 否 | `1` | 生成张数（1–15）。传 `n > 1` 时网关自动转为官方组图参数 `sequential_image_generation: "auto"` 与 `max_images: n`。**仅 5.0 Lite / 4.5 支持组图；5.5 / 5.0 Flash / Pro 仅支持 `n=1`** |
| `sequential_image_generation` | string | 否 | `"disabled"` | 官方组图开关：`"auto"` / `"disabled"`（与 `n` 等价，仅 Lite / 4.5 支持；5.5 / 5.0 Flash / Pro 严禁配置） |
| `sequential_image_generation_options` | object | 否 | - | 官方组图选项，如 `{"max_images": 4}`（仅 Lite / 4.5 支持；5.5 / 5.0 Flash / Pro 严禁配置） |
| `layer_decomposition` | boolean | 否 | `false` | `true` 开启图层拆分 / `false` 普通生图（5.5 输出 1 底图 + ≤99 图层；5.0 Flash / Pro 输出 ≤16 图层） |
| `layer_decomposition_options` | object | 否 | - | **仅 Seedream 5.5 支持**。`max_images`（integer，`[2, 100]`，默认 `30`，含底图与图层）；`text_recognition`（boolean：`true` 开启 / `false` 关闭富文本 OCR，默认 `false`） |
| `background` | string | 否 | 5.5:`"auto"`<br>5.0:`"opaque"` | 透明背景控制：`auto`（5.5 自动判断）/ `transparent`（RGBA）/ `opaque`（RGB）。**仅图片生成场景有效**（图层拆分传入报错）；`transparent` 须搭配 `output_format: "png"` |
| `output_format` | string | 否 | 5.5:`"png"`<br>5.0:`"jpeg"` | 输出格式：`png` / `jpeg`。图层拆分时仅控制底图格式，图层恒为透明 PNG |
| `response_format` | string | 否 | `"url"` | 返回方式：`url`（链接 24 小时有效，请及时转存） / `b64_json`（Base64 数据） |
| `watermark` | boolean | 否 | `true` | `true` 添加右下角“AI 生成”水印 / `false` 不加水印 |
| `web_search` | boolean | 否 | `false` | `true` 开启 / `false` 关闭联网搜索（**仅 5.0 Lite 支持**；5.5 / 5.0 Flash / Pro 不支持） |
| `stream` | boolean | 否 | `false` | `true` 流式输出 / `false` 一次性返回（仅 5.0 Lite / 4.5 支持；5.5 / 5.0 Flash / Pro 不支持） |
| `seed` | integer | 否 | - | 随机种子整数（不传为随机，相同值可复现） |

---

## 3. 返回结果与富文本 OCR 说明

* **普通生图**：返回 `data[].url`（24 小时有效）或 `data[].b64_json`。
* **图层拆分**：返回按 `z_index` 从底层到顶层排列的数组，`z_index=0` 为补全底图，其余为透明 PNG 图层，附带 `bounding_box`（含 `absolute` 绝对像素 `[left, top, right, bottom]` 与 `normalized` `[0, 1000]` 归一化坐标）。
* **富文本 OCR（Seedream 5.5 独占）**：当 `layer_decomposition: true` 且 `layer_decomposition_options.text_recognition: true` 时，**规整文字图层**会额外返回 `data[].text_recognition`（底图、非文字图层及艺术字/手写体不返回）：
  * `text`：当前图层完整纯文本（行间 `\n` 分隔）；
  * `lines[]`：逐行文字列表，含 `bounding_box`（`absolute` / `normalized`）与 `runs[]` 样式片段；
  * `runs[].style`：8 项近似视觉样式——`similar_font_family`（最相似字体，无法识别返回 `unknown`）、`foreground_color`（`#RRGGBB`）、`bold`、`italic`、`underline`、`strikethrough`、`shadow`、`translucent`。

```json
{
  "size": "1166x899",
  "z_index": 6,
  "bounding_box": {
    "absolute": [1142, 528, 1474, 784],
    "normalized": [643, 529, 830, 786]
  },
  "text_recognition": {
    "text": "Presented By :\nAnna Katrina Marchesi",
    "lines": [
      {
        "bounding_box": {
          "absolute": [1196, 629, 1358, 658],
          "normalized": [673, 630, 765, 659]
        },
        "runs": [
          {
            "text": "Presented By :",
            "style": {
              "similar_font_family": "Helvetica Neue",
              "foreground_color": "#193366",
              "bold": true,
              "italic": false,
              "underline": false,
              "strikethrough": false,
              "shadow": false,
              "translucent": false
            }
          }
        ]
      }
    ]
  },
  "background": "transparent"
}
```

---

## 4. 模型特性对比矩阵

| 特性 / 能力 | Seedream 5.5 (最新旗舰) | Seedream 5.0 Flash (极速) | Seedream 5.0 Pro | Seedream 5.0 Lite | Seedream 4.5 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **推荐 Model ID** | `doubao-seedream-5-5-261028` | `doubao-seedream-5-0-flash-260915` | `doubao-seedream-5-0-pro-260628` | `doubao-seedream-5-0-260128` | `doubao-seedream-4-5-251128` |
| **核心定位** | **多轮一致 / 文生 RGBA / 99 层拆解 + OCR** | 极速低延时 / 高性价比 | 商业高精画质 | 连贯组图 / 实时联网 | 经典稳定版 |
| **文生 / 图生单图** | ✅ 支持 | ✅ 支持 | ✅ 支持 | ✅ 支持 | ✅ 支持 |
| **生成组图 (`n > 1`)** | ❌ **不支持（n=1）** | ❌ **不支持（n=1）** | ❌ **不支持（n=1）** | ✅ **支持（≤15 张）** | ✅ 支持（≤15 张） |
| **参考图上限** | 1–10 张 | 1–10 张 | 1–10 张 | 1–14 张 | 1–14 张 |
| **原生 RGBA（文生图）** | ✅ **支持** | ❌ 不支持 | ❌ 不支持 | ❌ 不支持 | ❌ 不支持 |
| **原生 RGBA（图生图）** | ✅ **≤10 张（无需透明底）** | ⚠️ 仅 1 张透明 PNG | ⚠️ 仅 1 张透明 PNG | ❌ 不支持 | ❌ 不支持 |
| **图层拆分 (`layer_decomposition`)** | ✅ **1 底图 + ≤99 图层** | ✅ 1 底图 + ≤16 图层 | ✅ 1 底图 + ≤16 图层 | ❌ 不支持 | ❌ 不支持 |
| **拆层控数 (`max_images`)** | ✅ **支持（2–100，默认 30）** | ❌ 不支持 | ❌ 不支持 | ❌ 不支持 | ❌ 不支持 |
| **富文本 OCR (`text_recognition`)** | ✅ **支持（规整文字图层）** | ❌ 不支持 | ❌ 不支持 | ❌ 不支持 | ❌ 不支持 |
| **交互编辑 (`<bbox>`)** | ✅ 支持 | ✅ 支持 | ✅ 支持 | ❌ 不支持 | ❌ 不支持 |
| **联网搜索 (`web_search`)** | ❌ 不支持 | ❌ 不支持 | ❌ 不支持 | ✅ **支持** | ❌ 不支持 |
| **流式输出 (`stream`)** | ❌ 不支持 | ❌ 不支持 | ❌ 不支持 | ✅ 支持 | ✅ 支持 |
| **分辨率范围** | `1K`/`1.5K`/`2K`（拆层 `auto`）或像素 | `1K`/`1.5K`/`2K`（拆层 `auto`）或像素 | `1K`/`1.5K`/`2K`（拆层 `auto`）或像素 | `2K`/`3K`/`4K` | `2K`/`4K` |
| **默认格式 / 默认背景** | `png` / `auto` | `jpeg` / `opaque` | `jpeg` / `opaque` | `jpeg` / — | `jpeg` / — |
