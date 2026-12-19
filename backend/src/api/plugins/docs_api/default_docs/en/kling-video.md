# Kling Video Generation

OpenAI compatible: `POST /v1/video/generations`. Native routes (3.0 / 4.0 / 4.5 / Omni): `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}` (see [Kling Native Protocol Guide]({{doc:kling-ai}})).

* **Submit**: `POST /v1/video/generations` or native routes `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}`
* **Query**: Compatible routes `GET /v1/video/generations/{task_id}` or `/v1/tasks/{task_id}`; native route `GET /tasks?task_ids=${task_id}`

---

## 1. Video Generation Task Request Examples (POST)

* **HTTP Method**: `POST`
* **Request Path**: `https://{{domain}}/v1/video/generations`
* **Auth Header**: `Authorization: Bearer sk-your_token`

### A. Classic Text-to-Video
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Rainy night under bustling city neon lights, a pedestrian holding an umbrella walking slowly along wet streets, realistic cinematic style, dappled light and shadow",
    "negative_prompt": "blurry frame, low quality, distorted limbs, watermark",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Classic Image-to-Video (Start & End Frame Control)
Pass 2 image URLs: the first as the start frame and the second as the end frame, generating a smooth transition between them.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Smoothly transition from the smiling person in the first image to the surprised expression in the second image, realistic and natural motion",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### C. Multi-Image Blended Reference (Exclusive to Kling-v3-omni)
`kling-v3-omni` supports multi-image reference. Use objects to specify a `role` for each image (such as `first_frame`, `reference_image`).
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Using the female lead from image 1 and the vintage cafe scene from image 2, generate a smooth crane camera shot",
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

### D. Image Reference + Video Reference Multimodal Generation (Exclusive to Kling-v3-omni)
Pass both images and videos as references simultaneously. Use `role` (or equivalent `type`) to precisely specify each image's purpose.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Use the person in image 1 as the main subject, accurately replicating the Tai Chi movements from video 2, fluid motion, HD realistic style",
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

### E. Kling 4.5 (`kling-4.5`)
Supports text-to-video, first/start-end frames, `480p` drafts, and `1080p` upscaling (`4`–`45`s; reference images/videos/audio unsupported):

* **Text / Start-End Frame (`1080p`; omit `images` for T2V; 1 image = first frame, 2 = start & end)**:
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "images": ["https://example.com/first.png", "https://example.com/last.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

* **`480p` Draft & Upscale to `1080p`** (`resolution: "480p"` automatically enables `draft: true`, explicit `draft: true` stays compatible; pass `draft_id` or `draft_task_id` when upscaling, supporting task `id` or `/tasks` `outputs[0].id`):
```bash
# 1) Generate a 480p draft (only resolution: "480p" needed)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in",
    "resolution": "480p",
    "ratio": "16:9",
    "duration": 5
  }'

# 2) Upscale draft_id to 1080p (also accepts draft_task_id)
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

## 2. Polling Task Results (GET)

* **Request Path**: `/v1/video/generations/{task_id}` or `/v1/tasks/{task_id}`
* **Request Example**:
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Parameter Dictionary

| OpenAI Param | Type | Required | Default | Description & Constraints |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Yes** | - | Video generation model name, e.g. `kling-v3-omni`, `kling-4.5`. |
| `prompt` | `string` | **Yes** | - | Scene motion description, up to 2,000 characters. |
| `negative_prompt` | `string` | No | - | Negative prompt to exclude unwanted visual elements or quality artifacts. |
| `images` / `image_urls` | `array` | No | - | Array of image URLs or `{url, role/type}` objects (1 = first frame, 2 = start & end). v3 supports `first_frame` / `middle_frame` / `last_frame` / `refer_image`; `kling-4.5` supports only first/last frames (no reference images). |
| `videos` | `array` | No | - | **(Exclusive to v3-omni)** Array of video reference URLs or objects. |
| `resolution` | `string` | No | `"720p"` | Resolution: `"720p"`, `"1080p"`, `"4k"` for v3; `"1080p"` for `kling-4.5` final, `"480p"` auto-enables draft mode. |
| `ratio` | `string` | No | `"16:9"` | Aspect ratio: `"16:9"`, `"9:16"`, `"1:1"` (`kling-4.5` also supports `"21:9"`, `"4:3"`, `"3:4"`). |
| `duration` | `integer` | No | `5` | Duration in integer seconds (`3`–`15` for v3, `4`–`45` for `kling-4.5`). |
| `draft` | `boolean` | No | `false` | **(kling-4.5 optional)** Auto-enabled when `resolution` is `"480p"`, explicit `true` still works; omit when upscaling. |
| `draft_id` / `draft_task_id` | `string` | No | - | **(kling-4.5)** Draft ID for `1080p` upscale (`draft_id` is official and `draft_task_id` is accepted; takes task `id` or `/tasks` `outputs[0].id`; omit `duration`, `ratio`, `draft`, `generate_audio`). |
| `generate_audio` | `boolean` | No | `false` | `true` generate sound effects / `false` mute. |
| `camera_control` | `object` | No | - | Camera movement control. Can include `pan`, `tilt`, `zoom`, `roll`, etc. |

---

## 4. Response Examples (200 OK)

* **Submit Task Response**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Query Result Response (Completed)**:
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
