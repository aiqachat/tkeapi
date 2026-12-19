# HappyWan Video Generation

Alibaba Bailian's all-in-one video models `happywan` (standard) and `happywan-prime` (fast) support `480P`–`1080P`, up to `45s` video with audio, covering T2V, keyframe, multimodal reference, editing, and extension. Official ref: [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference).

- **OpenAI-Compatible (Recommended)**: Submit `POST /v1/video/generations`; poll `GET /v1/video/generations/{task_id}` (or `/v1/tasks/{task_id}`)
- **Native Bailian Passthrough**: Submit `POST /api/v1/services/aigc/video-generation/video-synthesis` (header `X-DashScope-Async: enable`); poll `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **Defaults & Limits**: `1080P`, `duration: -1` (adaptive, or `2`–`45`), `ratio: "adaptive"`, `audio: true` (same price on/off), `output_format: "mp4"`; max per call: images ≤ 50, videos ≤ 10, audios ≤ 10.
> - **Exclusivity & Single-Image Mapping**: Keyframes (`first_frame` / `last_frame`) cannot mix with references (`reference_*`). When videos/audios or `reference_task_type` (`reference` / `edit` / `extend`) are present, a single image maps to `reference_image`.

---

## 1. OpenAI-Compatible Quick Integration (POST)

### A. Text-to-Video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "A kitten running across a moonlit rooftop with distant neon lights flickering, cinematic shot",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. Keyframe Image-to-Video (with Last Frame)
> 1 plain URL = `first_frame`; 2+ plain URLs = `reference_image`; pass explicit `role` for start/end frames.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Camera pushes smoothly from morning flowers to golden sunset above mountain clouds",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. Multimodal Reference (Image + Video + Audio)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Use video 1 motion with image 1 character and image 2 scene, synced to audio 1",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. Video Editing & Extension
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Transform video 1 into stop-motion clay animation keeping motion and original audio",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **Extension**: set `reference_task_type` to `"extend"`, keep `ratio: "adaptive"`, and pass `videos` only.

---

## 2. Polling Result (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Parameter Reference

| Parameter | Type | Required | Default | Description |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Yes** | - | `happywan` (standard) or `happywan-prime` (fast) |
| `prompt` | `string` | No | - | Text prompt (required when `media` omitted) |
| `images` / `image_urls` | `array` | No | - | URL or `{url, role}` array (≤ 50; 1 URL = `first_frame`, 2+ = `reference_image`) |
| `videos` / `audios` | `array` | No | - | Reference video / audio URLs (≤ 10 each; `reference_video` / `reference_audio`) |
| `reference_task_type` | `string` | No | `"auto"` | `auto`, `reference`, `edit` (`duration=-1`, `ratio="adaptive"`), `extend` (`ratio="adaptive"`, `videos` only) |
| `resolution` / `size` | `string` | No | `"1080P"` | `480P`, `720P`, `1080P` |
| `ratio` | `string` | No | `"adaptive"` | `adaptive`, `16:9`, `9:16`, `4:3`, `3:4`, `1:1`, `21:9` |
| `duration` | `integer` | No | `-1` | `-1` (adaptive) or `2`–`45` integer seconds |
| `audio` / `generate_audio` | `boolean` | No | `true` | `true` generate audio / `false` mute (same price) |
| `output_format` | `string` | No | `"mp4"` | `mp4` or `mov` |
| `return_last_frame` | `boolean` | No | `false` | `true` return last frame JPEG URL / `false` omit |
| `watermark` / `seed` | `bool/int` | No | `false/-` | `watermark`: `true` add / `false` none; `seed`: integer random seed |

---

## 4. Native Bailian Passthrough (SDK Migration)

DashScope SDK users **only need to set Base URL to `https://{{domain}}` with your API token** (poll via `GET /api/v1/tasks/{task_id}`):

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "Street-dance shot combining image 1 character and video 1 motion",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. Response Examples

**Submit**: `{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**Completed**:
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

Async polling may return `"status": "failed"` even with HTTP 200; see [Gateway Error Codes & Troubleshooting]({{error_codes_href}}).
