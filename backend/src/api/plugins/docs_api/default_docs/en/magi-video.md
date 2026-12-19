# MAGI-2 Video Generation

Sand.ai's `magi-2` natively delivers **1080p HD output, 4–30s integer durations, and synchronized audio by default**, supporting text-to-video, first/last-frame control, and multi-modal omni-reference (images, videos, audio).

* **OpenAI-Compatible**: Submit `POST /v1/video/generations`, poll `GET /v1/video/generations/{task_id}` (or `/v1/tasks/{task_id}`)
* **Sand.ai Native**: Submit `POST /v2/generations`, poll `GET /v2/generations/{id}`
* **Sand.ai Ark-Compatible**: Submit `POST /compatible/ark/api/v3/contents/generations/tasks`, poll `GET /compatible/ark/api/v3/contents/generations/tasks/{id}` (see **[MAGI-2 Native]({{doc:magi-native}})** for native/Ark payloads)

> [!NOTE]
> * **Defaults**: Fixed `1080p` resolution (scaled by equivalent pixel area ≈ `1920×1080`); integer `duration` `4`–`30`s or `-1` adaptive (default `5`); `generate_audio` / `generateAudio` defaults to `true`.
> * **Media URLs**: Reference media must be public `https://` URLs (≤ 10 images, ≤ 5 videos totaling ≤ 30s, ≤ 5 audio clips totaling ≤ 30s).
> * **Frame Control vs. Multi-Image**: Pass 1 image or `{ "url", "role": "first_frame" | "last_frame" }` in `images` for frame control; passing ≥ 2 plain URLs (or `role: "reference_image"`) uses multi-image reference.
> * **No `watermark`**: Official endpoints reject `watermark`; completed tasks always return direct, auth-free video URLs.

---

## 1. Submit Task (POST)

* **Endpoint**: `https://{{domain}}/v1/video/generations`
* **Header**: `Authorization: Bearer sk-your_token_here`

### A. Text-to-Video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Rainy cyberpunk street at night, neon reflections on wet asphalt, slow push-in with rain and distant traffic audio",
    "duration": 5,
    "ratio": "16:9",
    "resolution": "1080p",
    "generate_audio": true
  }'
```

### B. First / Last Frame Image-to-Video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Smooth transition from snowy alpine dawn to golden sunset clouds with rising wind",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "duration": 8,
    "ratio": "16:9"
  }'
```

### C. Omni-Reference (Images / Video / Audio)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Keep character look and reference camera motion along a seaside boardwalk with the reference melody",
    "images": ["https://example.com/char.png", "https://example.com/scene.png"],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "duration": 10,
    "ratio": "16:9"
  }'
```

---

## 2. Poll Result (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/task_01jxyz... \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Parameter Reference

| OpenAI Param | Sand.ai Native (`/v2/generations`) | Ark-Compatible (`/compatible/ark/...`) | Type | Req | Default | Description |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `model` | `string` | **Yes** | - | Model ID, e.g. `magi-2`. |
| `prompt` | `parts[type="text"].text` | `content[type="text"].text` | `string` | Cond. | - | Prompt text (≤ 15,000 chars; required for text-to-video, optional on official Ark with media/frames, though some relays still require it). |
| `images` / `image_urls` | `parts[type="reference_image"].image.url` | `content[type="image_url"]` (`role: "first_frame" \| "last_frame" \| "reference_image"`) | `array` | No | - | Image URLs or `{url, role}` objects (≤ 10; 1 = first frame, supports `first_frame` / `last_frame` / `reference_image`, ≥ 2 plain URLs = reference). |
| `videos` | `parts[type="reference_video"].video.url` | `content[type="video_url"].video_url.url` | `array` | No | - | Reference video URLs (≤ 5 clips, ≤ 30s total). |
| `audios` | `parts[type="reference_audio"].audio.url` | `content[type="audio_url"].audio_url.url` | `array` | No | - | Reference audio URLs (≤ 5 clips, ≤ 30s total). |
| `duration` | `duration` | `duration` | `integer` | No | `5` | Duration in seconds (`4`–`30` integer, or `-1` for model adaptive). |
| `ratio` | `aspectRatio` | `ratio` | `string` | No | `"16:9"` | Aspect ratio: `"21:9"`, `"16:9"`, `"4:3"`, `"1:1"`, `"3:4"`, `"9:16"`, or `"adaptive"` (native also accepts `w:h`). |
| `resolution` | `resolution` | `resolution` | `string` | No | `"1080p"` | Resolution (`"1080p"` only; scaled by equivalent pixel area, e.g. `21:9` ≈ `2206×946`). |
| `generate_audio` | `generateAudio` | `generate_audio` | `boolean` | No | `true` | `true` generate audio / `false` mute. |
| `enhance_prompt` | `enhancePrompt` | `enhance_prompt` | `boolean` | No | `false` | `true` enable / `false` disable prompt enhancement. |
| `seed` | `seed` | `seed` | `integer` | No | `-1` | Random seed (`-1` or `0`–`4294967295`). |
| - | - | `omni_reference_task_type` | `string` | No | - | Omni-reference task mode (Ark optional, e.g. `"auto"`). |
| `safety_identifier` | `safetyIdentifier` | `safety_identifier` | `string` | No | - | End-user safety identifier (1–64 printable ASCII chars, no whitespace; echoed verbatim on retrieval). |

---

## 4. Response Example

```json
{
  "id": "task_01jxyz1234567890",
  "object": "video.generation",
  "status": "completed",
  "created": 1796378400,
  "data": [{ "url": "https://cdn.example.com/videos/magi2_output.mp4" }]
}
```
