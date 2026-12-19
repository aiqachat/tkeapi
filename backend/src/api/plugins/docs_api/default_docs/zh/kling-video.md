# Kling视频生成

OpenAI 兼容：`POST /v1/video/generations`。原生四轨（3.0 / 4.0 / 4.5 / Omni）：`POST /text-to-video/${model_id}`、`POST /image-to-video/${model_id}`、`POST /omni-video/${model_id}`、`POST /draft-to-video/${model_id}`（详见 [可灵原生协议文档]({{doc:kling-ai}})）。

* **提交**：`POST /v1/video/generations` 或原生路由 `POST /text-to-video/${model_id}`、`POST /image-to-video/${model_id}`、`POST /omni-video/${model_id}`、`POST /draft-to-video/${model_id}`
* **查询**：兼容路由 `GET /v1/video/generations/{task_id}` 或 `/v1/tasks/{task_id}`；原生路由 `GET /tasks?task_ids=${task_id}`

---

## 1. 提交视频生成任务代码示例 (POST)

* **HTTP Method**: `POST`
* **请求路径**: `https://{{domain}}/v1/video/generations`
* **鉴权头部**: `Authorization: Bearer sk-your_token`

### A. 经典文生视频
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "繁华都市霓虹灯下的雨夜，一个打着雨伞的行人在积水的路面上缓慢行走，写实电影风格，光影斑驳",
    "negative_prompt": "画面模糊，低画质，崩坏肢体，水印",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. 经典图生视频 (首尾帧控制)
传入 2 张图片 URL：第一张为首帧、第二张为尾帧，生成两者之间的平滑过渡。
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "画面由第一张图片的人物微笑平滑过渡到第二张图片的惊讶表情，动作写实自然",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### C. 多图融合参考 (Kling-v3-omni 独有)
`kling-v3-omni` 支持多图参考。可用对象形式为每张图指定 `role`（如 `first_frame`、`reference_image`）。
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "参考图片一中的女主角和图片二的复古咖啡馆场景，绘制一段平稳摇臂运镜的画面",
    "images": [
      {
        "url": "https://example.com/character.png",
        "role": "first_frame"
      },
      {
        "url": "https://example.com/coffee_shop.png",
        "role": "reference_image"
      }
    ],
    "duration": 5
  }'
```

### D. 图像参考 + 视频参考多模态混合生成 (Kling-v3-omni 独有)
可同时传入图片与视频作为参考。使用 `role`（或等价的 `type`）可更精确指定图片用途。
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "图一中的人物作为主角，完美复刻视频二中的太极招式动作，动作流畅，画风高清写实",
    "images": [
      {
        "url": "https://example.com/my_character.png",
        "role": "reference_image"
      }
    ],
    "videos": [
      "https://example.com/taichi_motion.mp4"
    ],
    "duration": 5
  }'
```

### E. 可灵 4.5 (kling-4.5)
支持文生、首帧/首尾帧、`480p` 样片与转 `1080p` 正片（`4`–`45`s；不支持参考图/视频/音频）：

* **文生 / 首尾帧正片**（`1080p`；文生省略 `images`，1 图=首帧，2 图=首尾帧）：
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "海边日落，镜头缓慢推近，电影质感",
    "images": ["https://example.com/first.png", "https://example.com/last.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

* **样片快审与转 `1080p` 正片**（`resolution: "480p"` 网关自动附加 `draft: true`，显式传 `draft: true` 仍兼容；转正片传 `draft_id` 或 `draft_task_id`，支持任务 `id` 或 `/tasks` 的 `outputs[0].id`）：
```bash
# 1) 生成 480p 样片（只需 resolution: "480p"）
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "海边日落，镜头缓慢推近",
    "resolution": "480p",
    "ratio": "16:9",
    "duration": 5
  }'

# 2) 基于样片 draft_id 转 1080p 正片（同时兼容 draft_task_id）
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "draft_id": "video_task_xyz789",
    "resolution": "1080p"
  }'
```

---

## 2. 轮询获取任务结果 (GET)

* **请求路径**: `/v1/video/generations/{task_id}` 或 `/v1/tasks/{task_id}`
* **调用示例**：
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 完整参数字典说明

| OpenAI 兼容参数名 | 类型 | 必填 | 默认值 | 描述与限制 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **是** | - | 视频生成模型名，如 `kling-v3-omni`、`kling-4.5`。 |
| `prompt` | `string` | **是** | - | 画面动作描述，字数上限 2000 字符。 |
| `negative_prompt` | `string` | 否 | - | 负向提示词，用于规避不需要的画面元素或质量缺陷。 |
| `images` / `image_urls` | `array` | 否 | - | 图片链接或对象 `{url, role/type}` 数组（1 张=首帧，2 张=首尾帧）。v3 支持 `first_frame` / `middle_frame` / `last_frame` / `refer_image`；`kling-4.5` 仅首帧/首尾帧，不支持参考图。 |
| `videos` | `array` | 否 | - | **（v3-omni 独有）** 视频参考链接/对象数组。 |
| `resolution` | `string` | 否 | `"720p"` | 分辨率。v3 可选 `"720p"`、`"1080p"`、`"4k"`；`kling-4.5` 正片 `"1080p"`，`"480p"` 自动生成样片。 |
| `ratio` | `string` | 否 | `"16:9"` | 视频比例。可选 `"16:9"`、`"9:16"`、`"1:1"`（`kling-4.5` 另支持 `"21:9"`、`"4:3"`、`"3:4"`）。 |
| `duration` | `integer` | 否 | `5` | 生成时长（整数秒，v3 支持 `3`–`15`，`kling-4.5` 支持 `4`–`45`）。 |
| `draft` | `boolean` | 否 | `false` | **（kling-4.5 可选）** 设为 `480p` 时网关自动开启，`true` 仍兼容；转正片勿传。 |
| `draft_id` / `draft_task_id` | `string` | 否 | - | **（kling-4.5）** 转 `1080p` 正片时的样片 ID（`draft_id` 为官方字段、兼容 `draft_task_id`，支持填任务 `id` 或 `/tasks` 的 `outputs[0].id`；禁传 `duration`、`ratio`、`draft`、`generate_audio`）。 |
| `generate_audio` | `boolean` | 否 | `false` | `true` 生成配套音效 / `false` 静音。 |
| `camera_control` | `object` | 否 | - | 镜头控制。可含 `pan`、`tilt`、`zoom`、`roll` 等。 |

---

## 4. 返回结果示例 (200 OK)

* **提交任务响应**：
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **查询结果响应（已完成）**：
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```
