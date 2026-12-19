# 火山引擎(方舟) (Volcengine) 原生接口说明

若客户端已使用火山引擎(方舟)请求路径，将 Base URL 指向本平台并使用本平台 API 密钥即可，无需改写为 OpenAI 格式。

### 1. 原生聊天与对话 (Chat & Responses)
* **对话端点**: `/api/v3/chat/completions`
* **原生响应端点**: `/api/v3/responses`
* **请求方式**: `POST`

支持火山引擎(方舟) Request Payload。参数规范见 [火山引擎(方舟)官方文档](https://www.volcengine.com/docs/82379/1298454)。[聊天与响应 API](https://www.volcengine.com/docs/82379/1298454)

### 2. 原生生图接口 (Image Generations)
* **端点**: `/api/v3/images/generations`
* **请求方式**: `POST`

推荐极速版 `doubao-seedream-5-0-flash-260915` 或精细版 `doubao-seedream-5-0-pro-260628`（均支持单图高精度、图层拆分 `layer_decomposition`、透明通道 `background`）。**注意：Flash 与 Pro 均仅支持单图，不支持组图与 `sequential_image_generation`（严禁配置，否则报错）**；组图需求请使用 `doubao-seedream-5-0-260128`。场景 Body 见「doubao-seedream 图像生成」。[图片生成 API](https://www.volcengine.com/docs/82379/1541523)

### 3. 原生视频生成任务 (Video Studio)
* **提交任务**: `/api/v3/contents/generations/tasks` (`POST`)
* **任务状态查询**: `/api/v3/contents/generations/tasks/{task_id}` (`GET`)
* **取消/删除任务**: `/api/v3/contents/generations/tasks/{task_id}` (`DELETE`)
* **列出任务历史**: `/api/v3/contents/generations/tasks` (`GET`)

推荐 `doubao-seedance-2-5`。`content` 的 `role`：`first_frame` / `last_frame` / `reference_image` / `reference_video` / `reference_audio`。[视频生成 API](https://www.volcengine.com/docs/82379/1520757)

2.5：时长 `4`–`30` 或 `-1`；全模态用 `omni_reference_task_type`（`auto`/`edit`/`extend`）；`output_format` 为 `mp4`/`mov`。编辑须 `ratio=adaptive` 且 `duration=-1`；首帧/延长须 `ratio=adaptive`。各场景 Body 见「Seedance 视频生成」。2.0 等旧模型见该文文末。

```json
{
  "model": "doubao-seedance-2-5",
  "content": [
    {"type": "text", "text": "参考图中角色走在雨后街道"},
    {"type": "image_url", "image_url": {"url": "https://example.com/ref.png"}, "role": "reference_image"}
  ],
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```

### 4. 语音合成与音频生成 (TTS & Audio)
* **音频生成 1.5（同步）**: `/api/v3/contents/generations` (`POST`) — `doubao-seed-audio-1-5-261128`，Bearer 鉴权；支持文生、音/图/视频参考、分轨（`separate_audio`）与 30 语种翻配（`dubbing_video`），按 `usage.duration_ms` 4 档/分计费（失败免费）。
* **语音合成 3.0（JSONL 流）**: `/api/v3/text-to-speech/{voice_id}/streaming` (`POST`) — `doubao-seed-tts-3.0`，`X-Api-Key` / Bearer；路径指定 3.0 音色，支持 `instructions` 与字幕时间戳，按字符计费（汉字=2，其余=1）。
* **语音合成 2.0（SSE / Chunked）**: `/api/v3/tts/unidirectional/sse` · `/api/v3/tts/unidirectional` (`POST`) — `X-Api-Key` 鉴权，`X-Api-Resource-Id` 或 `model` 指定模型，返回 Base64 JSON 帧。
* **音频生成 1.0（同步）**: `/api/v3/tts/create` (`POST`) — `seed-audio-1.0`，`X-Api-Key` / Bearer；`references` 中的音色/音频须按顺序在 `text_prompt` 以 `@音频1`–`@音频3` 引用，图与音互斥，按 `original_duration` 秒计费。

> [!TIP]
> 直取二进制音频可调 `/v1/audio/speech`；完整 `curl` 示例、参数字典及多角色 `@音频N` 规则见 **[豆包语音与音频]({{doc:volc-audio}})**。

### 5. 多模态向量化接口 (Multimodal Embeddings)
* **端点**: `/api/v3/embeddings/multimodal` (`POST`)

兼容火山引擎(方舟)原生 Request Payload，支持图文多模态特征向量提取，网关对多模态 token 分布（文本 token 与图片 token）进行高精度独立计费。

### 6. 原生 3D 生成任务 (3D Generation)
* **提交 / 查询 / 取消**：原生端点 `/api/v3/contents/generations/tasks`（`POST`）与 `/api/v3/contents/generations/tasks/{task_id}`（`GET`/`DELETE`）依据模型类别自动路由；OpenAI 兼容统一入口为 `/v1/3d/generations` 与 `/v1/3d/generations/{task_id}`。
* **支持模型**：`doubao-seed3d-2-0-260328`（单图生 3D）、`hyper3d-gen2-260112`（文生 / 图生 3D）、`hitem3d-2-0-251223`（图生 / 多视图 3D）。
* **常用参数**：`file_format`（`glb` / `obj` / `usd` / `usdz`）、`subdivision_level`（`low` / `medium` / `high`）、`seed`、`callback_url`；完成产物返回在 `content.file_url`，按 `usage.completion_tokens` 结算。

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "content": [
    {"type": "image_url", "image_url": {"url": "https://example.com/object.png"}}
  ],
  "subdivision_level": "medium",
  "file_format": "glb"
}
```

> [!TIP]
> 完整 OpenAI 兼容端点规范见 **[3D 生成 (3D)]({{doc:3d}})**；Seed3D、影眸 Hyper3D 与数美 Hitem3D 场景示例及完整参数表见 **[火山方舟 3D 生成]({{doc:volc-3d}})**。
