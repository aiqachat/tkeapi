# 可灵 AI (Kling) 原生协议说明

可灵官方原生协议路径。使用本平台 API 密钥调用即可。[图片生成 API](https://klingai.com/document-api/apiReference/model/OmniImage) | [视频生成 API](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. 视频模型接口 (官方原生)
* **文生视频**: `/text-to-video/{model_id}` (`POST`)
* **图生视频**: `/image-to-video/{model_id}` (`POST`)
* **Omni 视频参考生视频**: `/omni-video/{model_id}` (`POST`)
* **样片生正片**: `/draft-to-video/{model_id}` (`POST`)
* **任务状态查询**: `/tasks?task_ids={task_id}` (`GET`)

*注：查询接口支持通过 URL query 参数 `task_ids` 批量或单个查询任务状态。*

### 2. 可灵 4.5 (kling-4.5) 原生示例
支持文生、首帧/首尾帧与样片生正片（正片 `1080p`，`480p` 即样片无需额外 `draft` 参数，`4`–`45`s，比例 `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`；不支持参考图/视/音）。OpenAI 入口用法见 [Kling 视频生成]({{doc:kling-video}})。

* **文生视频** (`POST /text-to-video/kling-4.5`，`resolution` 设为 `480p` 即输出样片)：
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "海边日落，镜头缓慢推近，电影质感",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **图生视频 / 首尾帧** (`POST /image-to-video/kling-4.5`，`prompt` 放于 `contents` 内，不含 `aspect_ratio`)：
```bash
curl -X POST https://{{domain}}/image-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      { "type": "prompt", "text": "人物自然走入花园，光影柔和" },
      { "type": "first_frame", "url": "https://example.com/first.png" },
      { "type": "last_frame", "url": "https://example.com/last.png" }
    ],
    "settings": { "duration": 5, "resolution": "1080p" }
  }'
```

* **样片生正片** (`POST /draft-to-video/kling-4.5`，`draft_id` 取自 480p 样片查询 `data[0].outputs[0].id` 或任务 `id`)：
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **查询任务结果** (`GET /tasks?task_ids={task_id}`，返回可灵官方 `code: 0`、`data[0].outputs[]`、`usage.output_duration`)：
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. 图像模型接口
* **标准文/图生图**: `/v1/images/generations` (`POST`)
* **多图生图**: `/v1/images/multi-image2image` (`POST`)
* **Omni 生图**: `/v1/images/omni-image` (`POST`)
* **任务状态查询**: `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. 可灵官方文档参考
详细的请求载荷结构（例如 `camera_control` 镜头控制、`aspect_ratio` 比例控制、首尾帧图片等）请对照官方标准。您可以从这里跳转官方文档说明：
* [可灵 4.5 文生视频官方规范](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [可灵 4.5 图生视频官方规范](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [可灵 4.5 样片生正片官方规范](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [可灵 OmniVideo 官方规范](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [可灵 OmniImage 官方规范](https://klingai.com/document-api/apiReference/model/OmniImage)