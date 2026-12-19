# 火山 MediaKit 媒体处理接口

集成火山引擎 AI MediaKit，提供视频画质增强、字幕擦除、视频插帧、深度动作捕捉（异步）及图像增强、背景移除（同步）能力。参数详情以[火山引擎官方文档](https://docs.volcengine.com/docs/6448/2279230?lang=zh)为准。

### 1. 开放端点一览

| 能力 | 路径 | 方式 | 模式 |
|---|---|---|---|
| 视频画质增强 (标准/专业版) | `/api/v1/tools/enhance-video` | `POST` | 异步 |
| 视频画质增强 (极速版) | `/api/v1/tools/enhance-video-fast` | `POST` | 异步 |
| 视频画质增强 (大模型版) | `/api/v1/tools/enhance-video-generative` | `POST` | 异步 |
| 视频字幕擦除 (标准版) | `/api/v1/tools/erase-video-subtitle` | `POST` | 异步 |
| 视频字幕擦除 (精细版) | `/api/v1/tools/erase-video-subtitle-pro` | `POST` | 异步 |
| 视频插帧 | `/api/v1/tools/video-frame-interpolation` | `POST` | 异步 |
| 深度动作捕捉 | `/api/v1/tools/video-depth` | `POST` | 异步 |
| 图像画质增强 | `/api/v1/tools-sync/enhance-image` | `POST` | 同步 |
| 图像背景移除 | `/api/v1/tools-sync/remove-image-background` | `POST` | 同步 |
| 异步任务查询 (通用) | `/api/v1/tasks/{task_id}` | `GET` | 轮询 |

### 2. 常用提交示例

**视频画质增强** (`POST /api/v1/tools/enhance-video`)
```json
{
  "video_url": "https://example.com/input.mp4",
  "tool_version": "standard",
  "scene": "aigc",
  "enhance_style": "clear",
  "resolution": "1080p",
  "fps": 60,
  "bitrate_level": "medium"
}
```
> **进阶参数**：标准/专业版支持 `enhance_style`；专业版 (`professional`) 另支持 `color_style`、`skin_smoothing`、`face_sharpness`、`glare_suppression`、`dynamic_range`（`sdr`/`hdr`）、精确码率 `bitrate` 及 `bit_depth` / `codec` / `pix_fmt`（直接透传上游官方参数）。

**视频字幕擦除 (精细版)** (`POST /api/v1/tools/erase-video-subtitle-pro`)
```json
{
  "video_url": "https://example.com/input.mp4",
  "mode": "Subtitle",
  "model_version": "v5.6",
  "output_encode_mode": "Quality",
  "output_format": "mp4",
  "time_segment_filter": {
    "mode": "selected",
    "segments": [{ "start_time": 2, "end_time": 8 }]
  },
  "subtitle_filter": {
    "center_offset_ratio": 0.08,
    "max_text_height_ratio": 0.1
  }
}
```

**视频插帧** (`POST /api/v1/tools/video-frame-interpolation`)
```json
{
  "video_url": "https://example.com/input.mp4",
  "fps": 60,
  "align_source_spec": false
}
```

**深度动作捕捉** (`POST /api/v1/tools/video-depth`)
```json
{
  "video_url": "https://example.com/dance.mp4",
  "model": "standard"
}
```

**图像画质增强 (同步)** (`POST /api/v1/tools-sync/enhance-image`)
```json
{
  "image_url": "https://example.com/input.jpg",
  "tool_version": "professional",
  "multiple": 2,
  "generative_enhance_mode": "generative_first",
  "enable_correct_color": true
}
```
> 兼容传入 `image` / `image_url` / `image_urls[0]`；未传 `multiple` 与目标宽高（`target_width` / `target_height`）时默认 `multiple=1`；开放全量官方参数：`tool_version`（`standard` 标准版 / `professional` 专业版 / `max` 大模型增强版，缺省 `standard`）、`multiple`、`target_width`、`target_height`、`enable_correct_color`（仅 `max` 生效）、`generative_enhance_mode`（`fidelity_first` / `generative_first`，仅 `professional` / `max` 生效）、`queue_id`。

**图像背景移除 (同步)** (`POST /api/v1/tools-sync/remove-image-background`)
```json
{
  "image_url": "https://example.com/portrait.jpg",
  "scene": "human",
  "need_contour": true,
  "contour_color": "#FFFFFF",
  "contour_size": 5,
  "need_crop_background": false,
  "output_format": "png"
}
```
> **通用可选参数**：异步视频接口支持 `media_output_destination`（`vod://...` / `tos://...`）、`client_token`、`callback_args`、`callback_url`、`queue_id`；同步图像接口支持 `queue_id`。

提交成功返回 `task_id`：
```json
{
  "success": true,
  "task_id": "amk-tool-video-frame-interpolation-123456789",
  "request_id": "20261128100000ABCDEFG12345"
}
```

### 3. 轮询查询结果 (`GET /api/v1/tasks/{task_id}`)

```json
{
  "success": true,
  "task_id": "amk-tool-video-frame-interpolation-123456789",
  "status": "completed",
  "result": {
    "video_url": "https://example.com/output.mp4",
    "duration": 16.0,
    "resolution": "1080p",
    "fps": 60
  }
}
```

### 4. 计费说明

* **视频异步工具**：提交时按模型预扣冻结，任务达到终态（`status = "completed"`）时按实际输出时长与分辨率/帧率阶梯（`≤30` / `30~60` / `>60fps`）精准多退少补，失败全额退还。
* **图像同步工具**：请求成功后按次结算；图像画质增强按 `tool_version` 分档按千次计价（标准版 6 元/千次、专业版 36 元/千次、大模型增强版 240 元/千次），后台停用某档位时前置拦截请求。
