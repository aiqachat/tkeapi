# HappyWan 视频生成

阿里百炼全能视频模型 `happywan`（标准版）与 `happywan-prime`（优速版），支持 `480P`–`1080P`、最长 `45s` 有声视频、文生/首尾帧/全模态参考/编辑/延长。官方参考：[HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference)。

- **OpenAI 兼容（推荐）**：提交 `POST /v1/video/generations`，轮询 `GET /v1/video/generations/{task_id}`（或 `/v1/tasks/{task_id}`）
- **百炼原生直通**：提交 `POST /api/v1/services/aigc/video-generation/video-synthesis`（需带 `X-DashScope-Async: enable`），轮询 `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **默认规格与上限**：默认 `1080P`、`duration: -1`（智能时长，或传 `2`–`45`）、`ratio: "adaptive"`、`audio: true`（开关同价）、`output_format: "mp4"`；单次上限图 `≤ 50`、视 `≤ 10`、音 `≤ 10`。
> - **模式互斥与单图映射**：首尾帧（`first_frame` / `last_frame`）不可与参考素材（`reference_*`）混用；传入视/音或 `reference_task_type`（`reference` / `edit` / `extend`）时，单图自动映射为 `reference_image`。

---

## 1. OpenAI 兼容接入 (POST)

### A. 文生视频
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "一只小猫在月光下的屋顶上奔跑，城市霓虹在远处闪烁，电影级运镜",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. 首尾帧图生视频（支持返回尾帧）
> 1 张纯 URL 默认 `first_frame`，2+ 张默认 `reference_image`；首尾帧需显式传 `role`。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "镜头从清晨花海缓缓推近至山顶日落云海，光影自然过渡",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. 多模态参考（图 + 视频 + 音频）
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "参考视频1动作与图1人物、图2背景，配合音频1节奏生成自然交互镜头",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. 视频编辑与延长
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "将视频1画面转为定格黏土风格，保留人物动作与背景原声",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **视频延长**：将 `reference_task_type` 改为 `"extend"`，保持 `ratio: "adaptive"` 且仅传 `videos`。

---

## 2. 轮询结果 (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 参数字典

| 参数 | 类型 | 必填 | 默认值 | 说明 |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **是** | - | `happywan`（标准）或 `happywan-prime`（优速） |
| `prompt` | `string` | 否 | - | 文本描述（无 `media` 时必填） |
| `images` / `image_urls` | `array` | 否 | - | URL 或 `{url, role}` 数组（≤ 50；1 张默认 `first_frame`，2+ 张默认 `reference_image`） |
| `videos` / `audios` | `array` | 否 | - | 参考视频 / 音频 URL（各 ≤ 10，默认 `reference_video` / `reference_audio`） |
| `reference_task_type` | `string` | 否 | `"auto"` | `auto`、`reference`、`edit`（须 `duration=-1`, `ratio="adaptive"`）、`extend`（须 `ratio="adaptive"`，仅 `videos`） |
| `resolution` / `size` | `string` | 否 | `"1080P"` | `480P`、`720P`、`1080P` |
| `ratio` | `string` | 否 | `"adaptive"` | `adaptive`、`16:9`、`9:16`、`4:3`、`3:4`、`1:1`、`21:9` |
| `duration` | `integer` | 否 | `-1` | `-1`（智能时长）或 `2`–`45` 整数秒 |
| `audio` / `generate_audio` | `boolean` | 否 | `true` | `true` 生成音轨 / `false` 静音（开关同价） |
| `output_format` | `string` | 否 | `"mp4"` | `mp4` 或 `mov` |
| `return_last_frame` | `boolean` | 否 | `false` | `true` 返回尾帧 JPEG 直链 / `false` 不返回 |
| `watermark` / `seed` | `bool/int` | 否 | `false/-` | `watermark`：`true` 加水印 / `false` 不加；`seed`：随机种子整数 |

---

## 4. 百炼原生直通（SDK 快速迁移）

DashScope SDK **仅需将 Base URL 改为 `https://{{domain}}` 并使用本站令牌**即可原样调用（`GET /api/v1/tasks/{task_id}` 轮询）：

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "参考图1角色与视频1动作生成街舞镜头",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. 返回示例

**提交**：`{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**完成**：
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

异步轮询 HTTP 200 时也可能出现 `"status": "failed"`，详见 [网关常见错误码与排查]({{error_codes_href}})。
