# PixVerse V7 视频生成

PixVerse V7 视频生成模型（`pixverse-v7-jm`）支持文生视频、首帧图生视频及图/视/音多模态参考生成，统一通过 OpenAI 兼容协议异步调用。

- **OpenAI 兼容协议**：提交 `POST /v1/video/generations`，轮询 `GET /v1/video/generations/{task_id}`（或 `GET /v1/tasks/{task_id}`）

> [!NOTE]
> - **默认规格与支持范围**：默认 `resolution: "720p"`（支持 `480p`、`720p`、`1080p`、`2k`，**不支持 `4k`**）、`ratio: "16:9"`（支持 `16:9`、`4:3`、`3:2`、`21:9`、`1:1`、`9:16`、`3:4`、`2:3`，**不支持 `adaptive`**）、`duration: 5`（支持 `4`–`60` 秒整数）。
> - **模式与素材限制**：**不支持尾帧（`last_frame`）**；首帧仅限 1 张且不可与参考素材混用；`images` 传 1 张纯 URL 默认识别为 `first_frame`，传 2+ 张纯 URL 或搭配 `videos`/`audios` 时自动识别为 `reference_image`（仅传 1 张参考图且无视/音时请显式传 `{ "url": "...", "role": "reference_image" }`）。三类参考素材总计 ≤ 40 个（图 ≤ 30、视频 ≤ 5 且单条 3–30s / 合计 ≤ 30s、音频 ≤ 5 且单段 3–30s / 合计 < 30s 且不可单独传音频），公网 URL 须可直接免鉴权下载。
> - **计费与时效**：按 `（输出时长 + 参考视频总时长）× 分辨率单价` 计费（首帧、参考图、参考音频不计费）；传入 `videos` 时，终态 `usage` 返回 `input_video_duration`、`output_video_duration` 与总计费时长 `duration`。生成链接最长保留 72 小时，完成后请及时下载转存。

---

## 1. 提交视频生成任务 (POST)

### A. 文生视频
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "海边日落，海浪拍打礁石，镜头缓慢横移，电影级光影",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. 首帧图生视频
> 仅支持单张首帧图且不可混入参考图、视频或音频（不支持 `last_frame`）。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "人物转身走向镜头，自然光影",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. 多模态参考生视频（图 + 视频 + 音频）
> 音频不可单独传入，须搭配 `images` 或 `videos` 使用。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "参考图中的角色，沿用参考视频的运镜与参考音频节奏，在雨夜街头奔跑",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. 轮询任务结果 (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 参数字典

| 参数 | 类型 | 必填 | 默认值 | 说明 |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **是** | - | 模型 ID，如 `pixverse-v7-jm` |
| `prompt` | `string` | **是** | - | 提示词文本，最长 20,000 字符 |
| `images` / `image_urls` | `array` | 否 | - | 首帧（1 张）或参考图（≤ 30 张，URL 或 Base64）；1 张纯 URL 默认 `first_frame`，2+ 张或含视/音默认 `reference_image`；仅 1 张作参考图需显式指定 `role: "reference_image"`；不支持 `last_frame` |
| `videos` | `array` | 否 | - | 参考视频公网 HTTP/HTTPS URL 数组（≤ 5 条，每条 3–30 秒，合计 ≤ 30 秒） |
| `audios` | `array` | 否 | - | 参考音频公网 HTTP/HTTPS URL 数组（≤ 5 段，每段 3–30 秒，合计 < 30 秒；须搭配图或视频，不计费） |
| `resolution` | `string` | 否 | `"720p"` | 分辨率：`480p`、`720p`、`1080p`、`2k`（不支持 `4k`） |
| `ratio` | `string` | 否 | `"16:9"` | 宽高比：`16:9`、`4:3`、`3:2`、`21:9`、`1:1`、`9:16`、`3:4`、`2:3`（不支持 `adaptive`） |
| `duration` | `integer` | 否 | `5` | 输出视频时长，`4`–`60` 秒整数 |
| `callback_url` | `string` | 否 | - | 异步终态回调地址（须为公网可访问 HTTPS） |

---

## 4. 返回示例

**提交**：`{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**完成**（如生成 8s 视频 + 6s 参考视频）：
```json
{
  "id": "vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b",
  "object": "video.generation",
  "status": "completed",
  "created": 1783819200,
  "data": [{ "url": "https://example.com/output/pixverse_v7.mp4" }],
  "usage": {
    "SR": 720,
    "ratio": "9:16",
    "input_video_duration": 6,
    "output_video_duration": 8,
    "duration": 14
  }
}
```

异步轮询 HTTP 200 时也可能出现 `"status": "failed"`，详见 [网关常见错误码与排查]({{error_codes_href}})。