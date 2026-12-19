# arts-image2-0901 模型接入与使用指南

`arts-image2-0901` 面向高品质概念场景、背景插画与艺术视觉创作，基于腾讯云媒体处理（MPS）高级场景生图引擎深度集成。支持标准 OpenAI 格式的文生图（Text-to-Image）与参考图生图（Image-to-Image），具备低延迟推理与高质量细节表现。

本文档详细介绍在 TokensByte 平台通过标准 `/v1/images/generations` 接口调用该模型的参数规范、转换机制与最佳实践。

---

## 1. 接口基本信息

* **接口端点**：`POST /v1/images/generations`
* **Content-Type**：`application/json`
* **认证方式**：`Authorization: Bearer <YOUR_API_KEY>`
* **模型标识**：`"model": "arts-image2-0901"`

---

## 2. 请求参数详解

| 参数名 | 类型 | 必填 | 默认值 | 支持取值与说明 |
| :--- | :---: | :---: | :---: | :--- |
| **`model`** | String | 是 | - | 模型名称，固定填写 `"arts-image2-0901"`。 |
| **`prompt`** | String | 是 | - | 正向提示词，描述画面主体、光影层次、艺术风格、环境细节等。 |
| **`resolution`** | String | 否 | `1K` | **输出分辨率**。<br>可选值：`"1K"`, `"2K"`, `"4K"`（大小写不敏感，如 `"1k"`、`"2k"` 均支持，系统自动规整为标准大写）。 |
| **`aspect_ratio`** | String | 否 | - | **画面宽高比**（推荐使用）。<br>可选值：`"1:1"`, `"16:9"`, `"9:16"`, `"4:3"`, `"3:4"`, `"21:9"` 等（注：亦支持简写别名 `ratio`）。 |
| **`size`** | String | 否 | - | **尺寸指定**（兼容器格式）：<br>1. **比例格式**：如 `"16:9"`，自动转换为 `aspect_ratio`；<br>2. **像素格式**：如 `"864x1152"`、`"1024x1024"`，系统根据短边自动判定分辨率档位（短边 $\le 1024$ 判定为 `1K`，$\le 2048$ 为 `2K`）。 |
| **`image`** / **`image_urls`** | String / Array | 否 | - | **参考图片**（用于图生图场景）。支持单张图片 URL 字符串，或图片 URL 数组。 |
| **`negative_prompt`** | String | 否 | - | 反向提示词，描述希望在画面中排除或抑制的元素。 |
| **`additional_parameters`** | Object | 否 | - | 高级扩展参数对象，平台将直接透传至底层引擎。 |

> [!CAUTION]
> **参数命名避坑指南**：
> 1. **键名区分大小写**：请严格使用蛇形命名 `aspect_ratio` 或小写 `resolution`。请**勿**使用无下划线的 `aspectratio` 或大驼峰 `AspectRatio`、`Resolution`，否则平台无法识别对应键并会回退为默认配置。
> 2. **分辨率与像素尺寸**：若同时指定像素 `size`（如 `864x1152`）与 `aspect_ratio`，建议直接指定 `aspect_ratio: "3:4"` 并搭配 `resolution: "1K"`，语义最清晰准确。

---

## 3. 调用示例

### 3.1 基础文生图（指定分辨率与比例）

```bash
curl -X POST "https://api.example.com/v1/images/generations" \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer $TOKENSBYTE_API_KEY" \
  -d '{
    "model": "arts-image2-0901",
    "prompt": "清晨薄雾中的森林古堡，水彩手绘插画风格，高透光影，宁静唯美",
    "resolution": "1K",
    "aspect_ratio": "16:9"
  }'
```

### 3.2 像素尺寸自适应（如 864x1152 竖版出图）

```bash
curl -X POST "https://api.example.com/v1/images/generations" \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer $TOKENSBYTE_API_KEY" \
  -d '{
    "model": "arts-image2-0901",
    "prompt": "赛博朋克街头雨夜霓虹，未来感少女特写，电影级光照",
    "size": "864x1152"
  }'
```

### 3.3 图生图 / 参考图生图

```bash
curl -X POST "https://api.example.com/v1/images/generations" \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer $TOKENSBYTE_API_KEY" \
  -d '{
    "model": "arts-image2-0901",
    "prompt": "保持主体构图不变，将日间场景转变为极光闪烁的雪山冬夜",
    "image": "https://example.com/source_scene.png",
    "resolution": "2K",
    "aspect_ratio": "16:9"
  }'
```

---

## 4. Python 代码示例

```python
import os
from openai import OpenAI

client = OpenAI(
    api_key=os.environ.get("TOKENSBYTE_API_KEY"),
    base_url="https://api.example.com/v1"
)

response = client.images.generate(
    model="arts-image2-0901",
    prompt="未来科技感悬浮列车穿梭于巨构建筑群之间，宏伟史诗感，8k壁纸画质",
    extra_body={
        "resolution": "2K",
        "aspect_ratio": "16:9"
    }
)

print("生成结果图片地址:", response.data[0].url)
```

---

## 5. 返回格式说明

平台返回符合 OpenAI 标准规范的 JSON 响应：

```json
{
  "created": 1729501234,
  "data": [
    {
      "url": "https://cos-mps-output.myqcloud.com/output/arts_image_result.png"
    }
  ]
}
```

---

## 6. 底层协议转换与映射机制

平台内部的转发适配器（[`backend/src/relay/forward/vendors/tencent.rs`](../backend/src/relay/forward/vendors/tencent.rs)）会自动完成以下转换：

1. **接口寻址**：将外部 `/v1/images/generations` 自动重写并路由至上游媒体处理 `ProcessImage` RPC 服务。
2. **分辨率归一化**：
   * 若传入 `resolution: "1k"` / `"1K"` $\to$ 转换为上游 `Resolution: "1K"`；
   * 若传入 `size: "864x1152"` $\to$ 提取短边 $864 \le 1024$ $\to$ 自动转换为 `Resolution: "1K"`。
3. **比例解析**：
   * 若传入 `aspect_ratio: "16:9"` 或 `ratio: "16:9"` $\to$ 转换为上游 `AspectRatio: "16:9"`。
4. **参考图打包**：
   * `image` / `image_urls` 自动转为上游 `AddOnParameter.ImageSet` 数组结构，支持安全稳定的异步/同步出图闭环。
