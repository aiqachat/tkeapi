# PixVerse V7 Video Generation

The PixVerse V7 video model (`pixverse-v7-jm`) supports text-to-video, first-frame image-to-video, and multimodal reference generation (image / video / audio) via the OpenAI-compatible async protocol.

- **OpenAI-Compatible**: Submit via `POST /v1/video/generations`, poll via `GET /v1/video/generations/{task_id}` (or `GET /v1/tasks/{task_id}`)

> [!NOTE]
> - **Default Specs & Supported Ranges**: Defaults to `resolution: "720p"` (`480p`, `720p`, `1080p`, `2k`; **`4k` is not supported**), `ratio: "16:9"` (`16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3`; **`adaptive` is not supported**), and `duration: 5` (`4`–`60` integer seconds).
> - **Mode & Media Constraints**: **End frames (`last_frame`) are not supported**. First-frame mode allows only 1 image and cannot be mixed with reference media. In `images`, 1 plain URL defaults to `first_frame`, while 2+ plain URLs or requests with `videos`/`audios` default to `reference_image` (for a single reference image without video/audio, pass `{ "url": "...", "role": "reference_image" }` explicitly). Total reference assets ≤ 40 (images ≤ 30, videos ≤ 5 at 3–30s each and ≤ 30s total, audios ≤ 5 at 3–30s each and < 30s total; audio cannot be used alone). Public URLs must allow direct download without authentication.
> - **Billing & Retention**: Billed by `(output duration + total reference video duration) × resolution rate` (first-frame, reference images, and reference audio are free). When `videos` are supplied, completed `usage` includes `input_video_duration`, `output_video_duration`, and total billed `duration`. Generated result URLs remain valid for up to 72 hours; download promptly.

---

## 1. Submit Video Generation Task (POST)

### A. Text-to-Video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Sunset by the sea as waves crash against coastal rocks, slow camera pan, cinematic lighting",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. First-Frame Image-to-Video
> Supports only 1 first-frame image and cannot mix with reference images, videos, or audio (`last_frame` is not supported).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "The character turns and walks toward the camera in natural daylight",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. Multimodal Reference-to-Video (Image + Video + Audio)
> Audio cannot be passed alone and must be paired with `images` or `videos`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Use the character from the reference image, follow the camera motion from the reference video and rhythm from the audio on a rainy neon street",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. Poll Task Result (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Parameter Reference

| Parameter | Type | Required | Default | Description |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Yes** | - | Model ID, e.g., `pixverse-v7-jm` |
| `prompt` | `string` | **Yes** | - | Prompt text, up to 20,000 characters |
| `images` / `image_urls` | `array` | No | - | First frame (1) or reference images (≤ 30, public URL or Base64); 1 plain URL defaults to `first_frame`, 2+ or with `videos`/`audios` default to `reference_image`; pass explicit `role: "reference_image"` for a single standalone reference image; `last_frame` is not supported |
| `videos` | `array` | No | - | Public HTTP/HTTPS URLs of reference videos (≤ 5 clips, 3–30s each, ≤ 30s total) |
| `audios` | `array` | No | - | Public HTTP/HTTPS URLs of reference audio (≤ 5 tracks, 3–30s each, < 30s total; must be paired with `images` or `videos`, not billed) |
| `resolution` | `string` | No | `"720p"` | Resolution: `480p`, `720p`, `1080p`, `2k` (`4k` not supported) |
| `ratio` | `string` | No | `"16:9"` | Aspect ratio: `16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3` (`adaptive` not supported) |
| `duration` | `integer` | No | `5` | Output duration in integer seconds (`4`–`60`) |
| `callback_url` | `string` | No | - | Async completion callback URL (publicly reachable HTTPS) |

---

## 4. Response Examples

**Submit**: `{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**Completed** (e.g., 8s output + 6s reference video):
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

Async polling may return `"status": "failed"` even with HTTP 200; see [Gateway Error Codes & Troubleshooting]({{error_codes_href}}).