# Kling AI Native Protocol Guide

Kling official native protocol paths. Call using your platform API key. [Image Generation API](https://klingai.com/document-api/apiReference/model/OmniImage) | [Video Generation API](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. Video Model Endpoints (Official Native)
* **Text-to-Video**: `/text-to-video/{model_id}` (`POST`)
* **Image-to-Video**: `/image-to-video/{model_id}` (`POST`)
* **Omni Video-to-Video Reference**: `/omni-video/{model_id}` (`POST`)
* **Draft-to-Video Upscale**: `/draft-to-video/{model_id}` (`POST`)
* **Task Status Query**: `/tasks?task_ids={task_id}` (`GET`)

*Note: The query endpoint supports querying single or batch task statuses via the URL query parameter `task_ids`.*

### 2. Kling 4.5 (`kling-4.5`) Native Examples
Supports text-to-video, first/start-end frames, and draft-to-video (`1080p` final, `480p` draft without needing `draft` param, `4`–`45`s, ratios `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`; reference images/videos/audio unsupported). For OpenAI `/v1/video/generations`, see [Kling Video Generation]({{doc:kling-video}}).

* **Text-to-Video** (`POST /text-to-video/kling-4.5`; set `resolution: "480p"` for a draft):
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **Image-to-Video / Start-End Frames** (`POST /image-to-video/kling-4.5`; `prompt` inside `contents`, without `aspect_ratio`):
```bash
curl -X POST https://{{domain}}/image-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      { "type": "prompt", "text": "A person walks naturally into a garden with soft light" },
      { "type": "first_frame", "url": "https://example.com/first.png" },
      { "type": "last_frame", "url": "https://example.com/last.png" }
    ],
    "settings": { "duration": 5, "resolution": "1080p" }
  }'
```

* **Draft-to-Video Upscale** (`POST /draft-to-video/kling-4.5`; `draft_id` comes from the 480p `/tasks` `data[0].outputs[0].id` or task `id`):
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **Query Task Status** (`GET /tasks?task_ids={task_id}`, returns Kling format `code: 0`, `data[0].outputs[]`, `usage.output_duration`):
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. Image Model Endpoints
* **Standard Text/Image-to-Image**: `/v1/images/generations` (`POST`)
* **Multi-Image-to-Image**: `/v1/images/multi-image2image` (`POST`)
* **Omni Image Generation**: `/v1/images/omni-image` (`POST`)
* **Task Status Query**: `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. Kling Official Documentation References
For detailed request payload schemas (such as `camera_control`, `aspect_ratio`, start/end frame images, etc.), please refer to the official specifications. Jump to the official docs here:
* [Kling 4.5 Text-to-Video Spec](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [Kling 4.5 Image-to-Video Spec](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [Kling 4.5 Draft-to-Video Spec](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [Kling OmniVideo Official Spec](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [Kling OmniImage Official Spec](https://klingai.com/document-api/apiReference/model/OmniImage)