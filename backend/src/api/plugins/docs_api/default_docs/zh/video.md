# 视频生成接口

OpenAI 兼容异步视频接口 `/v1/video/generations`。多数视频模型为异步：先**提交任务**，再**轮询结果**。

### 1. 提交视频任务
* **路径**: `/v1/video/generations`
* **请求方式**: `POST`

#### 核心参数说明
| 参数名 | 类型 | 必填 | 说明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 是 | 视频生成模型名称，如 `doubao-seedance-2-5`, `kling-v3-omni`, `happywan-prime`, `pixverse-v7-jm`, `wan3.0-video` (阿里百炼) |
| `prompt` | `string` | 是 | 描述视频 motion 与画面的提示词文本 |
| `negative_prompt` | `string` | 否 | 负向提示词，用于规避不需要的画面元素 |
| `images` / `image_urls` | `array` | 否 | 参考底图对象/链接数组（`image_urls` 与 `images` 效果完全相同）。支持 HTTP URL 或 Base64。单张通常作为首帧，双张支持指定首尾帧，三张及以上用于多图参考（可灵/火山等） |
| `videos` | `array` | 否 | 参考视频链接数组，用于视频生成视频或视频控制（如可灵 Omni 视频参考/Bytefor 视频参考） |
| `audios` | `array` | 否 | 参考音频链接数组，用于提供配乐或参考音频（如火山引擎(方舟)/Bytefor等） |
| `files` | `array` | 否 | 参考文件 URL（万相等；默认 role `file`） |
| `links` | `array` | 否 | 参考网页 URL（万相等；默认 role `link`） |
| `resolution` | `string` | 否 | 分辨率档位：`480p` / `720p` / `1080p` / `2k` / `4k`（自动适配厂商规格） |
| `ratio` | `string` | 否 | 宽高比：`16:9` / `9:16` / `1:1` / `4:3` / `3:4` / `21:9` / `adaptive`（自适应；Seedance 2.5 首帧/编辑/延长须 `adaptive`） |
| `duration` | `integer` | 否 | 时长（整数秒，如 `5`、`10`；Seedance 2.5 支持 `4`–`30` 或 `-1` 智能时长，2.0 为 `4`–`15` 或 `-1`） |
| `generate_audio` | `boolean` | 否 | `true` 生成音效配音 / `false` 静音（不传按模型默认） |
| `watermark` | `boolean` | 否 | `true` 加水印 / `false` 不加水印（默认 `false`；火山/百炼/可灵/MiniMax 等生效） |
| `web_search` | `boolean` | 否 | `true` 开启 / `false` 关闭联网搜索（默认 `false`；火山等生效） |
| `seed` | `integer` | 否 | 随机种子整数（如 `12345`，相同值可复现相近画面；`-1` 或不传为随机） |

> 阿里万相视频（`wan3.0-video`）及 `files`/`links` 详见 **「万相 视频生成」**；最新 **[HappyWan]({{doc:happywan-video}})**（`happywan` / `happywan-prime`）详见 **「HappyWan 视频生成」** 文档；**[PixVerse V7]({{doc:pixverse-video}})**（`pixverse-v7-jm`）详见 **「PixVerse视频生成」**。

#### 提交任务示例
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedance-2-5-260628",
    "prompt": "推开欧式古典大门，展现眼前的奇幻云海城堡，航拍视角，4k 级细节",
    "resolution": "1080p",
    "duration": 5
  }'
```

#### 提交响应 (获取 Task ID)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

### 2. 轮询获取任务结果
* **路径**: `/v1/video/generations/{task_id}` 或 `/v1/tasks/{task_id}`
* **请求方式**: `GET`

#### 查询响应示例 (生成成功)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```

### 3. 取消视频任务
* **路径**: `/v1/video/generations/{task_id}` 或 `/v1/tasks/{task_id}`
* **请求方式**: `DELETE`
* **说明**: 取消尚未完成的任务。本站 ComfyUI：须节点确认已停掉且尚未出片才会退还冻结预扣；若已经生成成功，取消失败并照常扣费。火山引擎(方舟)请使用原生 `DELETE /api/v3/contents/generations/tasks/{task_id}`

```bash
curl -X DELETE https://{{domain}}/v1/video/generations/video_task_abc123xyz789 \
  -H "Authorization: Bearer sk-your_token"
```

### 4. 多模态图片（images）指定图片类型说明
在进行「图生视频」或「多图参考视频」时，网关提供了极具弹性的 OpenAI 兼容多模态接口。您可以通过 `images`（或 `image_urls`）参数输入单张或多张图片，并支持以下两种方式来指定图片在视频生成中的角色（如首帧、尾帧、参考图）：

#### ① 智能数量推断模式（极简模式）
如果您只传入**纯图片 URL 字符串列表**，网关将根据您传入的图片数量，自动智能推断其类型：
* **仅传入 1 张图片**：系统自动将其识别为**视频首帧（First Frame / Start Frame）**。
* **正好传入 2 张图片**：第一张图自动识别为**视频首帧**，第二张图自动识别为**视频尾帧（Last Frame / End Frame）**。
* **传入 3 张及以上图片**：全部自动识别为**多图参考图（Reference Image）**。

*调用示例：*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "画面从第一张图平滑过渡到第二张图的古风场景",
  "images": [
    "https://example.com/first_frame.png",
    "https://example.com/last_frame.png"
  ]
}
```

#### ② 显式角色声明模式（高级模式）
如果您想精确控制图片的角色，或在只传入 1 张图片时将其指定为尾帧或参考图，可以将数组元素写为**带有 `role`（或 `type`）字段的对象**：
* **首帧指定**：`"role": "first_frame"` 或 `"role": "first"`
* **中间帧指定**：`"role": "middle_frame"`（多关键帧生成模式，如 Kling 4.0）
* **尾帧指定**：`"role": "last_frame"`, `"role": "last"` 或 `"role": "tail"`（首选 `"last_frame"`）
* **参考图指定**：`"role": "refer_image"` 或 `"role": "reference_image"`

*调用示例：*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "一只奔跑的哈士奇",
  "images": [
    {
      "url": "https://example.com/dog_reference.png",
      "role": "reference_image"
    }
  ]
}
```
按上方角色约定传入即可。