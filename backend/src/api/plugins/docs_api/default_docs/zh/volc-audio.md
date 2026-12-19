# 豆包语音与音频

支持 OpenAI 兼容（直返二进制音频）与火山原生（透传 JSONL/SSE/JSON）双入口。[音频 1.5 官方文档](https://docs.volcengine.com/docs/ark/generate-audio-api?lang=zh) · [TTS 3.0 官方文档](https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh) · [TTS 2.0 官方文档](https://www.volcengine.com/docs/6561/1598757)

## 模型与路由速查

| 模型 | 能力 | OpenAI 兼容（二进制） | 火山原生（透传） | 音色 / 格式 / 语速 | 计费 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `doubao-seed-audio-1-5-261128`（音频生成推荐） | 6 分钟音频生成、音/图/视频参考、音频分轨（≤6 轨）、30 语种视频翻配 | `POST /v1/audio/speech` | `POST /api/v3/contents/generations`（JSON） | 2.0 `speaker://`（≤6 音频）；`wav`/`mp3`/`pcm`/`ogg_opus`；`-50`–`100` | 上游 `usage.duration_ms` 按任务 4 档/分钟 |
| `doubao-seed-tts-3.0`（语音合成推荐） | 100+ 语种方言、情感标签、`instructions`、时间戳 | `POST /v1/audio/speech` | `POST /api/v3/text-to-speech/{voice_id}/streaming`（JSONL） | **仅 3.0 音色**；`mp3`/`ogg_opus`/`pcm`；`0.5`–`2.0` | 输入字符（汉字=2，其余=1） |
| `seed-tts-2.0` | 经典多语种、SSE/Chunked、`mix_speaker` | `POST /v1/audio/speech` | `POST /api/v3/tts/unidirectional/sse`（SSE）<br>`POST /api/v3/tts/unidirectional`（Chunked） | 2.0 音色；`mp3`/`wav`/`pcm`/`ogg_opus`；`-50`–`100` | 上游 `usage.text_words` |
| `seed-audio-1.0` | 对白/音效/环境音（≤120s），支持图/音参考 | `POST /v1/audio/speech` | `POST /api/v3/tts/create`（JSON） | 可选 2.0 `speaker`（须 `@音频N`）；同上 | 上游 `original_duration` 秒 |

> [!TIP]
> 直取音频文件用 `POST /v1/audio/speech`；多轨分轨、视频翻配、字幕/视频产物或火山 SDK 用 `/api/v3/...` 原生路径。鉴权支持 `Bearer`（2.0/3.0 原生另支持 `X-Api-Key`）。

---

## 1. 音频生成 1.5 (`doubao-seed-audio-1-5-261128`)

方舟同步接口，支持**文生音频、音/图/视频参考、音频分轨、30 语种视频翻配**（四类互斥，≤6 分钟 / ≤10,000 字）。

### OpenAI 兼容 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "input": "女声（@音频1，自然柔和）说道：[0.5s:5.0s]“欢迎体验音频生成 1.5。”轻柔钢琴铺底。",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "wav",
    "sample_rate": 44100,
    "watermark": false
  }'
```
* `voice` 可选（自动补 `speaker://`），支持平铺 `image_url`(≤1)、`audio_urls`(≤6)、`video_url`(≤1)、`speech_rate`/`loudness_rate`(`-50`–`100`)、`pitch_rate`(`-12`–`12`)、`watermark`（`true` 加水印 / `false` 不加，默认 `false`）；默认 `wav`/`44100`（无 `40000`，`ogg_opus` 仅 `48000`）。

### 方舟原生 (`POST /api/v3/contents/generations`)
透传完整 JSON（`content.audios[]` / `video_url` / `subtitles[]` / `usage.duration_ms`）；**分轨、翻配、字幕与视频产物须走本路径**：
```bash
# ① 文生 / 多模态参考（role: reference_audio / reference_image / reference_video；图不可与音/视频同传）
curl -X POST https://{{domain}}/api/v3/contents/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "content": [
      { "type": "text", "text": "用 @音频1 配音并搭配雨夜环境声：我们终于到了。" },
      { "type": "audio_url", "audio_url": { "url": "speaker://zh_female_vv_uranus_bigtts" }, "role": "reference_audio" },
      { "type": "video_url", "video_url": { "url": "https://example.com/scene.mp4" }, "role": "reference_video" }
    ],
    "output_format": "wav",
    "audio_config": { "sample_rate": 44100 },
    "include": ["video_url", "subtitles.srt"]
  }'
```
```json
// ② 音频分轨（≤6 轨，禁传语速/音量/音调与字幕）
{ "model": "doubao-seed-audio-1-5-261128", "output_format": "wav",
  "content": [
    { "type": "text", "text": "人声、背景音乐、音效分三轨。" },
    { "type": "audio_url", "audio_url": { "url": "https://example.com/mix.mp3" }, "role": "separate_audio" }
  ] }
```
```json
// ③ 视频翻配（仅传 dubbing_video；custom_subtitle 与 glossaries 互斥；耗时可达 10 分钟级）
{ "model": "doubao-seed-audio-1-5-261128", "output_format": "wav",
  "content": [{ "type": "video_url", "video_url": { "url": "https://example.com/en.mp4" }, "role": "dubbing_video" }],
  "dubbing_config": { "target_language": "zh", "dialogue_enhancement": "medium" },
  "include": ["video_url", "subtitles.srt", "subtitles_source.srt"] }
```
* **按分计费**（`usage.duration_ms` 整秒进位，不受语速影响，失败免费，URL 24h/100 次）：文生/无视频参考 **`1.00`** · 视频参考 **`6.00`** · 翻配 **`4.00`** · 分轨 **`0.35`** 元/分。
---

## 2. 语音合成 3.0 (`doubao-seed-tts-3.0`)

### OpenAI 兼容 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "doubao-seed-tts-3.0",
    "input": "你好，欢迎使用豆包语音合成 3.0。",
    "voice": "multi_female_tuanzi_v3_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 1.0,
    "instructions": "温柔自然"
  }'
```
* 兼容说明：`wav` 自动回落 `mp3`，`pcm` 不传 `bit_rate`；`instructions` 支持字符串或数组；下方 `output_format`/`voice_settings` 字段及 `session_id`/`pronunciation_dictionary`/`watermark`/`text_normalization`/`enable_markdown_filter`/`silence_duration` 均可直接平铺传参。

### 火山原生 (`POST /api/v3/text-to-speech/{voice_id}/streaming`)
```bash
curl -X POST https://{{domain}}/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "text": "你好，欢迎使用豆包语音合成 3.0。",
    "model_id": "doubao-seed-tts-3.0",
    "language_code": "auto",
    "output_format": { "format": "mp3", "sample_rate": 24000, "bit_rate": 64000 },
    "voice_settings": { "speed": 1.0, "volume": 1.0, "pitch": 0, "instructions": ["温柔自然"] },
    "enable_subtitle": true
  }'
```
* 原样返回 JSONL 事件流（`ready` / `audio` Base64 / `alignment` / `final`）；流内遇 `{"event":"error",...}` 自动 0 费退费。

| 参数 | 必填 | 说明 |
| :--- | :--- | :--- |
| `voice_id`（路径）/`voice` | **是** | 3.0 专属音色或声音复刻 ID（不支持 1.0/2.0 音色） |
| `text` / `input` | **是*** | 合成文本（≤10,000 字符，支持情感标签）；原生路由与 `ssml` 互斥 |
| `ssml` | 否 | 原生路由 SSML 文本（与 `text` 互斥） |
| `model_id` / `model` | 否* | 兼容必填 `doubao-seed-tts-3.0`；原生可省（默认同左） |
| `language_code` | 否 | 语种/方言，默认 `auto`（如 `zh-CN-x-sichuan`） |
| `output_format` | 否 | `format`（`mp3`/`ogg_opus`/`pcm`）、`sample_rate`（`ogg_opus` 固定 `48000`，默认 `24000`）、`bit_rate`（`64000`/`160000`） |
| `voice_settings` | 否 | `speed`/`volume`（`0.5`–`2.0`）、`pitch`（`-12`–`12`）、`instructions`（数组）、`similarity_boost`、`dialect_boost` |
| `enable_subtitle` | 否 | `true` 输出 `alignment` 字词时间戳 / `false` 不输出（默认 `false`，仅原生 JSONL） |

> [!NOTE]
> **3.0 字符计费**：汉字（含日文汉字）= **2**，其余（英文/数字/假名/标点/空白/换行）= **1**。例：`你好，world!` = **11**，`日本のアニメ` = **8**。

---

## 3. 语音合成 2.0 (`seed-tts-2.0`)

### OpenAI 兼容 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "seed-tts-2.0",
    "input": "您好，欢迎使用豆包语音合成 2.0。",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 0
  }'
```
* `speed` 对应 `audio_params.speech_rate`（`-50`–`100`，`0` 正常，`100` 为 2x，`-50` 为 0.5x），支持 `mix_speaker`。

### 火山原生 (`SSE` / `Chunked`)
* **路径**：`POST /api/v3/tts/unidirectional/sse`（SSE）或 `/api/v3/tts/unidirectional`（Chunked）；模型通过 `X-Api-Resource-Id` 或请求体 `model` 指定。
```bash
curl -X POST https://{{domain}}/api/v3/tts/unidirectional/sse \
  -H "X-Api-Key: sk-your_token" \
  -H "X-Api-Resource-Id: seed-tts-2.0" \
  -H "Content-Type: application/json" \
  -d '{
    "user": { "uid": "demo_user" },
    "req_params": {
      "text": "您好，欢迎使用豆包语音合成 2.0。",
      "speaker": "zh_female_vv_uranus_bigtts",
      "audio_params": { "format": "mp3", "sample_rate": 24000, "speech_rate": 0 }
    }
  }'
```
* 透传官方 JSON 帧（`code: 0/3000` 含 Base64 `data`，`code: 20000000` 结束并返回 `usage.text_words`）。

---

## 4. 音频生成 1.0 (`seed-audio-1.0`)

生成对白、音效或环境音（≤120s），按上游 `original_duration` 秒数计费（不受 `speech_rate` 影响）。

### OpenAI 兼容 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.mp3 \
  -d '{
    "model": "seed-audio-1.0",
    "input": "女声（温柔平静）声音@音频1\n深夜雨声中，女声轻声说道：我们终于到了。",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 44100,
    "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0
  }'
```
* 兼容说明：`voice` 可选，另支持平铺 `image_url`（≤1）或 `audio_urls`（≤3），参考图与音色/参考音互斥（HTTP `400`）。

### 火山原生 (`POST /api/v3/tts/create`)
```bash
curl -X POST https://{{domain}}/api/v3/tts/create \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "seed-audio-1.0",
    "text_prompt": "女声（温柔平静）声音@音频1\n深夜雨声中，女声轻声说道：我们终于到了。",
    "references": [{ "speaker": "zh_female_vv_uranus_bigtts" }],
    "audio_config": { "format": "mp3", "sample_rate": 44100, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
  }'
```

| 参数 | 必填 | 说明 |
| :--- | :--- | :--- |
| `model` | **是** | `seed-audio-1.0`（支持 `X-Api-Resource-Id` 头） |
| `text_prompt` | **是** | 提示词（≤3000 字）；**`references` 中的 `speaker`/参考音须按顺序以 `@音频1`–`@音频3` 引用** |
| `references` | 否 | `{"speaker":"..."}`、`{"image_url":"..."}`（或 `image_bytes`，≤1）、`{"audio_url":"..."}`（或 `audio_data`，≤3）；**参考图与音色/参考音互斥**（`400`） |
| `audio_config` | 否 | `format`（`mp3`/`wav`/`pcm`/`ogg_opus`）、`sample_rate`（`ogg_opus` 固定 `48000`，`wav`/`pcm` 默认 `40000`，`mp3` 默认 `44100`）、`speech_rate`/`loudness_rate`（`-50`–`100`）、`pitch_rate`（`-12`–`12`） |

* 透传原生 JSON（含 `audio` Base64 和/或临时 `url`、`original_duration`、`duration`）。

### 防坑：`references` 必绑 `@音频N`（多角色示例）
传了 `speaker`/参考音但未在 `text_prompt` 写 `@音频N` 会报 `55001309: audio generate internal error`；须按数组顺序一对一引用且匹配性别风格：
```json
{
  "model": "seed-audio-1.0",
  "text_prompt": "角色A（中青年男性，低沉沉稳）声音@音频1，角色B（中年男性，略带沙哑）声音@音频2\n手机震动伴随微雨。角色A严肃问：“方案确认了吗？”角色B平静答：“已核对完毕，明天按计划推进。”随后轻脚步声。",
  "references": [{ "speaker": "zh_male_example_speaker_1" }, { "speaker": "zh_male_example_speaker_2" }],
  "audio_config": { "format": "mp3", "sample_rate": 48000, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
}
```

---

## 5. 音色速查

3.0 与 1.0/2.0 音色不互通（支持复刻 ID）；1.5 原生用 2.0 音色须加 `speaker://`，兼容入口自动补齐。下方音色库支持搜索、复制与试听（含豆包与千问 3.1）。

| 适用模型 | 常用示例（可直接复制） |
| :--- | :--- |
| **TTS 3.0 中文** | 团子 `multi_female_tuanzi_v3_uranus_bigtts` · 小天 `multi_male_taocheng_v3_uranus_bigtts` · 云舟 `multi_male_m191_v3_uranus_bigtts` |
| **TTS 3.0 方言/英文** | 粤语 `multi_male_cantonesemalevoicedb_3_v3_uranus_bigtts` · 四川话 `multi_female_sichuandialectfemalevoicedb_3_v3_uranus_bigtts` · Jamie `multi_male_jamie_v3_uranus_bigtts` |
| **TTS 2.0 / 音频 1.0 / 1.5** | Vivi `zh_female_vv_uranus_bigtts` · 小何 `zh_female_xiaohe_uranus_bigtts` · 阿虎 `zh_male_wennuanahu_uranus_bigtts` · 小明 `zh_male_jieshuoxiaoming_uranus_bigtts` |
