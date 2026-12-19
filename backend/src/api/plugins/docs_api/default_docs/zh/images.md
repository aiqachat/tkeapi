# 图像生成与编辑接口

OpenAI 兼容生图接口。按下方参数与示例调用即可。

### 1. 图像生成 (Image Generations)
* **路径**: `/v1/images/generations`
* **请求方式**: `POST`

#### 主要请求参数说明
| 参数名 | 类型 | 必填 | 说明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 是 | 图像生成模型名，如 `gpt-image-2.5-flare` (OpenAI), `doubao-seedream-5-0-flash-260915` (火山引擎), `qwen-image-3.0-pro` (阿里千问) |
| `prompt` | `string` | 是 | 描述画面的文本提示词 |
| `n` | `integer` | 否 | 生成张数（默认 `1`。注：火山 Seedream 5.0 Flash / Pro 仅支持单图 `n=1`，组图需使用 `seedream-5.0-lite` 或 4.5） |
| `size` | `string` | 否 | 像素尺寸（如 `1024x1024`、`1536x1024`、`1024x1536`、`auto`），与 `resolution` 二选一 |
| `resolution` | `string` | 否 | 清晰度档位：`1k` / `2k` / `4k`（按模型支持），与 `size` 二选一 |
| `response_format` | `string` | 否 | `url`（默认，图片链接）或 `b64_json`（Base64 编码数据） |
| `output_format` | `string` | 否 | 图片格式：`png` / `jpeg` / `webp` |
| `watermark` | `boolean` | 否 | `true` 加水印 / `false` 不加水印（不传按模型默认） |
| `web_search` | `boolean` | 否 | `true` 开启 / `false` 关闭联网搜索（默认 `false`；火山/Gemini 等生效） |
| `ratio` | `string` | 否 | 宽高比：`1:1` / `16:9` / `9:16` / `4:3` / `3:4` / `3:2` / `2:3` / `21:9`（Gemini/可灵等生效） |
| `image` | `string / array` | 否 | 图生图参考图 URL 或 URL 数组 (OpenAI 协议扩展，可传入网络图片链接，支持单张或多张) |
| `image_urls` | `array` | 否 | 图生图参考图 URL 数组。用于指定多个参考图时使用，必须为数组格式 |

> 阿里千问图像（`qwen-image-3.0-pro`）详见 **[Qwen图片生成]({{doc:wan-image}})**。

#### Curl 生图调用示例 (文生图)
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "一只在太空中漂浮的宇航员猫，写实赛博朋克风格",
    "size": "1024x1024",
    "n": 1
  }'
```

#### 返回示例 (直接返回图片 URL)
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

### 2. 图像编辑与局部重绘 (Image Edits)
* **路径**: `/v1/images/edits`
* **请求方式**: `POST`

支持传入底图（Image）与遮罩蒙版（Mask），配合提示词进行局部擦除与重绘。兼容以下两种传参方式：

#### A. 极简 JSON 传参方式 (直接传网络图片 URL)
这是网关为简化开发额外扩展的特性。您不需要处理繁琐的 multipart 文件流上传，可以直接在 JSON Payload 中传入图片的网络 URL。
*调用示例：*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/base_image.png",
    "mask": "https://example.com/assets/mask_image.png",
    "prompt": "在遮罩涂抹的区域加上一顶红色针织帽，并保持与背景环境光影一致",
    "size": "1024x1024",
    "n": 1
  }'
```

#### B. OpenAI 标准 Form-Data 传参方式 (上传本地二进制文件)
完全兼容 OpenAI 官方原生规范，适用于客户端直接上传本地图片的场景。
*调用示例：*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/base_image.png" \
  -F "mask=@/path/to/mask_image.png" \
  -F "prompt=在遮罩涂抹的区域加上一顶红色针织帽，并保持与背景环境光影一致" \
  -F "size=1024x1024" \
  -F "n=1"
```

### 3. 图生图 (Image-to-Image) 与多图参考生图
可通过 `image` 或 `image_urls` 传入参考图做图生图 / 多图参考（`role` 与 `type` 等价）：

* **单图图生图**（仅传入 1 张图片）：
  作为单图参考进行图生图。
  *调用示例：*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "将这只猫的毛发颜色变成金黄色，写实风格",
    "image": "https://example.com/assets/cat.png"
  }
  ```

* **多图/主体参考生图**（传入多张图片）：
  作为多图参考 / 主体参考。
  *调用示例：*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "将图一中的角色融入到图二的赛博朋克街景中",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/background.png"
    ]
  }
  ```

* **显式图片角色声明 (可选)**：
  如果您想精准指明图片用途，可将元素传入为带 `role` 或等价的 `type` 字段的对象：
  *调用示例：*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "参考图一人物重绘画面",
    "image_urls": [
      {
        "url": "https://example.com/character.png",
        "type": "reference_image"
      }
    ]
  }
  ```
