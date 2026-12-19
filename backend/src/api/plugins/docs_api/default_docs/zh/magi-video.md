# MAGI-2 视频生成

Sand.ai 音画同出视频模型 `magi-2` 原生支持 **1080p 高清画质、4–30 秒整数时长与默认同步音频**，覆盖文生视频、首帧/首尾帧及图/视/音多模态参考生成。

* **OpenAI 兼容协议**：提交 `POST /v1/video/generations`，查询 `GET /v1/video/generations/{task_id}`（或 `/v1/tasks/{task_id}`）
* **Sand.ai 官方原生协议**：提交 `POST /v2/generations`，查询 `GET /v2/generations/{id}`
* **Sand.ai Ark 兼容协议**：提交 `POST /compatible/ark/api/v3/contents/generations/tasks`，查询 `GET /compatible/ark/api/v3/contents/generations/tasks/{id}`（原生与 Ark 请求示例见 **[MAGI-2 原生接口]({{doc:magi-native}})**）

> [!NOTE]
> * **规格默认值**：分辨率固定 `1080p`（按等效总像素 ≈ `1920×1080` 依比例折算宽高）；时长 `4`–`30` 秒整数或 `-1` 自适应（默认 `5`）；`generate_audio` / `generateAudio` 默认 `true`。
> * **素材要求**：参考图/视/音须为公网 `https://` 直链（图片 ≤ 10 张，视频 ≤ 5 段且总长 ≤ 30s，音频 ≤ 5 段且总长 ≤ 30s）。
> * **控帧与多参区分**：`images` 传单张图片或指定 `role: "first_frame"` / `"last_frame"` 按首帧/首尾帧生成；传 2 张及以上纯 URL（或 `role: "reference_image"`）按多图参考处理。
> * **禁传 `watermark`**：官方协议禁传 `watermark` 字段；查询成功均返回可直接访问的免鉴权直链。

---

## 1. 提交视频生成任务 (POST)

* **请求路径**: `https://{{domain}}/v1/video/generations`
* **鉴权头部**: `Authorization: Bearer sk-your_token_here`

### A. 文生视频
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "雨夜赛博朋克街头，霓虹倒映在潮湿路面，镜头缓推，伴随细雨与远处车流声",
    "duration": 5,
    "ratio": "16:9",
    "resolution": "1080p",
    "generate_audio": true
  }'
```

### B. 首帧 / 首尾帧图生视频
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "画面从清晨雪山平滑过渡到金色日落云海，镜头缓升，风声渐起",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "duration": 8,
    "ratio": "16:9"
  }'
```

### C. 多模态参考生视频（图片 / 视频 / 音频）
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "保持参考图角色与参考视频运镜，在海边木栈道缓步前行，融合参考音频旋律",
    "images": ["https://example.com/char.png", "https://example.com/scene.png"],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "duration": 10,
    "ratio": "16:9"
  }'
```

---

## 2. 轮询任务结果 (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/task_01jxyz... \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 参数字典说明

| OpenAI 兼容参数 | Sand.ai 原生 (`/v2/generations`) | Ark 兼容 (`/compatible/ark/...`) | 类型 | 必填 | 默认值 | 说明 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `model` | `string` | **是** | - | 模型 ID，如 `magi-2`。 |
| `prompt` | `parts[type="text"].text` | `content[type="text"].text` | `string` | 条件 | - | 提示词文本（≤ 15,000 字符；纯文生必填，含首帧/参考素材时官方 Ark 可选，部分中转渠道仍要求非空）。 |
| `images` / `image_urls` | `parts[type="reference_image"].image.url` | `content[type="image_url"]` (`role: "first_frame" \| "last_frame" \| "reference_image"`) | `array` | 否 | - | 图片 URL 或 `{url, role}` 数组（≤ 10 张；单张默认首帧，可指定 `first_frame` / `last_frame` / `reference_image`，2+ 张纯 URL 默认多图参考）。 |
| `videos` | `parts[type="reference_video"].video.url` | `content[type="video_url"].video_url.url` | `array` | 否 | - | 参考视频 URL 列表（≤ 5 段，总长 ≤ 30s）。 |
| `audios` | `parts[type="reference_audio"].audio.url` | `content[type="audio_url"].audio_url.url` | `array` | 否 | - | 参考音频 URL 列表（≤ 5 段，总长 ≤ 30s）。 |
| `duration` | `duration` | `duration` | `integer` | 否 | `5` | 生成时长（秒），支持 `4`–`30` 整数或 `-1`（模型自适应）。 |
| `ratio` | `aspectRatio` | `ratio` | `string` | 否 | `"16:9"` | 比例：`"21:9"`、`"16:9"`、`"4:3"`、`"1:1"`、`"3:4"`、`"9:16"` 或 `"adaptive"`（原生亦支持 `w:h`）。 |
| `resolution` | `resolution` | `resolution` | `string` | 否 | `"1080p"` | 分辨率，仅 `"1080p"`（按等效总像素折算宽高，如 `21:9` 约 `2206×946`）。 |
| `generate_audio` | `generateAudio` | `generate_audio` | `boolean` | 否 | `true` | `true` 生成音频 / `false` 静音。 |
| `enhance_prompt` | `enhancePrompt` | `enhance_prompt` | `boolean` | 否 | `false` | `true` 开启 / `false` 关闭提示词增强。 |
| `seed` | `seed` | `seed` | `integer` | 否 | `-1` | 随机种子（`-1` 随机，或 `0`–`4294967295`）。 |
| - | - | `omni_reference_task_type` | `string` | 否 | - | 多模态参考任务模式（Ark 可选，如 `"auto"`）。 |
| `safety_identifier` | `safetyIdentifier` | `safety_identifier` | `string` | 否 | - | 终端用户安全追踪标识（1–64 位无空白可见 ASCII，查单原样回显）。 |

---

## 4. 返回结果示例

```json
{
  "id": "task_01jxyz1234567890",
  "object": "video.generation",
  "status": "completed",
  "created": 1796378400,
  "data": [{ "url": "https://cdn.example.com/videos/magi2_output.mp4" }]
}
```
