# 豆包語音與音訊

支援 OpenAI 相容（直返二進位音訊）與火山原生（透傳 JSONL/SSE/JSON）雙入口。[音訊 1.5 官方文件](https://docs.volcengine.com/docs/ark/generate-audio-api?lang=zh) · [3.0 官方文件](https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh) · [2.0 官方文件](https://www.volcengine.com/docs/6561/1598757)

## 模型與路由速查

| 模型 | 能力 | OpenAI 相容（二進位） | 火山原生（透傳） | 音色 / 格式 / 語速 | 計費 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `doubao-seed-audio-1-5-261128`（音訊生成推薦） | 6 分鐘音訊生成、音/圖/影片參考、音訊分軌（≤6 軌）、30 語種影片翻配 | `POST /v1/audio/speech` | `POST /api/v3/contents/generations`（JSON） | 2.0 `speaker://`（≤6 音訊）；`wav`/`mp3`/`pcm`/`ogg_opus`；`-50`–`100` | 上游 `usage.duration_ms` 按任務 4 檔/分鐘 |
| `doubao-seed-tts-3.0`（推薦） | 100+ 語種方言、情感標籤、`instructions`、時間戳 | `POST /v1/audio/speech` | `POST /api/v3/text-to-speech/{voice_id}/streaming`（JSONL） | **僅 3.0 音色**；`mp3`/`ogg_opus`/`pcm`；`0.5`–`2.0` | 輸入字元（漢字=2，其餘=1） |
| `seed-tts-2.0` | 經典多語種、SSE/Chunked、`mix_speaker` | `POST /v1/audio/speech` | `POST /api/v3/tts/unidirectional/sse`（SSE）<br>`POST /api/v3/tts/unidirectional`（Chunked） | 2.0 音色；`mp3`/`wav`/`pcm`/`ogg_opus`；`-50`–`100` | 上游 `usage.text_words` |
| `seed-audio-1.0` | 對白/音效/環境音（≤120s），支援圖/音參考 | `POST /v1/audio/speech` | `POST /api/v3/tts/create`（JSON） | 可選 2.0 `speaker`（須 `@音频N`）；同左 | 上游 `original_duration` 秒 |

> [!TIP]
> 直取音訊檔用 `POST /v1/audio/speech`；多軌分軌、影片翻配、字幕/影片產物或火山 SDK 用 `/api/v3/...` 原生路徑。驗證支援 `Bearer`（2.0/3.0 原生另支援 `X-Api-Key`）。

---

## 1. 音訊生成 1.5 (`doubao-seed-audio-1-5-261128`)

方舟同步介面，支援**文生音訊、音/圖/影片參考、音訊分軌、30 語種影片翻配**（四類互斥，≤6 分鐘 / ≤10,000 字）。

### OpenAI 相容 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "input": "女聲（@音频1，自然柔和）說道：[0.5s:5.0s]「歡迎體驗音訊生成 1.5。」輕柔鋼琴鋪底。",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "wav",
    "sample_rate": 44100,
    "watermark": false
  }'
```
* `voice` 選填（自動補 `speaker://`），支援平鋪 `image_url`(≤1)、`audio_urls`(≤6)、`video_url`(≤1)、`speech_rate`/`loudness_rate`(`-50`–`100`)、`pitch_rate`(`-12`–`12`)、`watermark`（`true` 加浮水印 / `false` 不加，預設 `false`）；預設 `wav`/`44100`（無 `40000`，`ogg_opus` 僅 `48000`）。

### 方舟原生 (`POST /api/v3/contents/generations`)
透傳完整 JSON（`content.audios[]` / `video_url` / `subtitles[]` / `usage.duration_ms`）；**分軌、翻配、字幕與影片產物須走本路徑**：
```bash
# ① 文生 / 多模態參考（role: reference_audio / reference_image / reference_video；圖不可與音/影片同傳）
curl -X POST https://{{domain}}/api/v3/contents/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "content": [
      { "type": "text", "text": "用 @音频1 配音並搭配雨夜環境聲：我們終於到了。" },
      { "type": "audio_url", "audio_url": { "url": "speaker://zh_female_vv_uranus_bigtts" }, "role": "reference_audio" },
      { "type": "video_url", "video_url": { "url": "https://example.com/scene.mp4" }, "role": "reference_video" }
    ],
    "output_format": "wav",
    "audio_config": { "sample_rate": 44100 },
    "include": ["video_url", "subtitles.srt"]
  }'
```
```json
// ② 音訊分軌（≤6 軌，禁傳語速/音量/音調與字幕）
{ "model": "doubao-seed-audio-1-5-261128", "output_format": "wav",
  "content": [
    { "type": "text", "text": "人聲、背景音樂、音效分三軌。" },
    { "type": "audio_url", "audio_url": { "url": "https://example.com/mix.mp3" }, "role": "separate_audio" }
  ] }
```
```json
// ③ 影片翻配（僅傳 dubbing_video；custom_subtitle 與 glossaries 互斥；耗時可達 10 分鐘級）
{ "model": "doubao-seed-audio-1-5-261128", "output_format": "wav",
  "content": [{ "type": "video_url", "video_url": { "url": "https://example.com/en.mp4" }, "role": "dubbing_video" }],
  "dubbing_config": { "target_language": "zh", "dialogue_enhancement": "medium" },
  "include": ["video_url", "subtitles.srt", "subtitles_source.srt"] }
```
* **按分計費**（`usage.duration_ms` 整秒進位，不受語速影響，失敗免費，URL 24h/100 次）：文生/無影片參考 **`1.00`** · 影片參考 **`6.00`** · 翻配 **`4.00`** · 分軌 **`0.35`** 元/分。
---

## 2. 語音合成 3.0 (`doubao-seed-tts-3.0`)

### OpenAI 相容 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "doubao-seed-tts-3.0",
    "input": "你好，歡迎使用豆包語音合成 3.0。",
    "voice": "multi_female_tuanzi_v3_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 1.0,
    "instructions": "溫柔自然"
  }'
```
* 相容說明：`wav` 自動回退 `mp3`，`pcm` 不傳 `bit_rate`；`instructions` 支援字串或陣列；下方 `output_format`/`voice_settings` 欄位及 `session_id`/`pronunciation_dictionary`/`watermark`/`text_normalization`/`enable_markdown_filter`/`silence_duration` 皆可直接平鋪傳參。

### 火山原生 (`POST /api/v3/text-to-speech/{voice_id}/streaming`)
```bash
curl -X POST https://{{domain}}/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "text": "你好，歡迎使用豆包語音合成 3.0。",
    "model_id": "doubao-seed-tts-3.0",
    "language_code": "auto",
    "output_format": { "format": "mp3", "sample_rate": 24000, "bit_rate": 64000 },
    "voice_settings": { "speed": 1.0, "volume": 1.0, "pitch": 0, "instructions": ["溫柔自然"] },
    "enable_subtitle": true
  }'
```
* 原樣回傳 JSONL 事件流（`ready` / `audio` Base64 / `alignment` / `final`）；流內遇 `{"event":"error",...}` 自動 0 費退費。

| 參數 | 必填 | 說明 |
| :--- | :--- | :--- |
| `voice_id`（路徑）/`voice` | **是** | 3.0 專屬音色或聲音復刻 ID（不支援 1.0/2.0 音色） |
| `text` / `input` | **是*** | 合成文本（≤10,000 字元，支援情感標籤）；原生路由與 `ssml` 互斥 |
| `ssml` | 否 | 原生路由 SSML 文本（與 `text` 互斥） |
| `model_id` / `model` | 否* | 相容必填 `doubao-seed-tts-3.0`；原生可省（預設同左） |
| `language_code` | 否 | 語種/方言，預設 `auto`（如 `zh-CN-x-sichuan`） |
| `output_format` | 否 | `format`（`mp3`/`ogg_opus`/`pcm`）、`sample_rate`（`ogg_opus` 固定 `48000`，預設 `24000`）、`bit_rate`（`64000`/`160000`） |
| `voice_settings` | 否 | `speed`/`volume`（`0.5`–`2.0`）、`pitch`（`-12`–`12`）、`instructions`（陣列）、`similarity_boost`、`dialect_boost` |
| `enable_subtitle` | 否 | `true` 輸出 `alignment` 字詞時間戳 / `false` 不輸出（預設 `false`，僅原生 JSONL） |

> [!NOTE]
> **3.0 字元計費**：漢字（含日文漢字）= **2**，其餘（英文/數字/假名/標點/空白/換行）= **1**。例：`你好，world!` = **11**，`日本のアニメ` = **8**。

---

## 3. 語音合成 2.0 (`seed-tts-2.0`)

### OpenAI 相容 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "seed-tts-2.0",
    "input": "您好，歡迎使用豆包語音合成 2.0。",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 0
  }'
```
* `speed` 對應 `audio_params.speech_rate`（`-50`–`100`，`0` 正常，`100` 為 2x，`-50` 為 0.5x），支援 `mix_speaker`。

### 火山原生 (`SSE` / `Chunked`)
* **路徑**：`POST /api/v3/tts/unidirectional/sse`（SSE）或 `/api/v3/tts/unidirectional`（Chunked）；模型透過 `X-Api-Resource-Id` 或請求體 `model` 指定。
```bash
curl -X POST https://{{domain}}/api/v3/tts/unidirectional/sse \
  -H "X-Api-Key: sk-your_token" \
  -H "X-Api-Resource-Id: seed-tts-2.0" \
  -H "Content-Type: application/json" \
  -d '{
    "user": { "uid": "demo_user" },
    "req_params": {
      "text": "您好，歡迎使用豆包語音合成 2.0。",
      "speaker": "zh_female_vv_uranus_bigtts",
      "audio_params": { "format": "mp3", "sample_rate": 24000, "speech_rate": 0 }
    }
  }'
```
* 透傳官方 JSON 幀（`code: 0/3000` 含 Base64 `data`，`code: 20000000` 結束並回傳 `usage.text_words`）。

---

## 4. 音訊生成 1.0 (`seed-audio-1.0`)

生成對白、音效或環境音（≤120s），按上游 `original_duration` 秒數計費（不受 `speech_rate` 影響）。

### OpenAI 相容 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.mp3 \
  -d '{
    "model": "seed-audio-1.0",
    "input": "女聲（溫柔平靜）声音@音频1\n深夜雨聲中，女聲輕聲說道：我們終於到了。",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 44100,
    "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0
  }'
```
* 相容說明：`voice` 可選，另支援平鋪 `image_url`（≤1）或 `audio_urls`（≤3），參考圖與音色/參考音互斥（HTTP `400`）。

### 火山原生 (`POST /api/v3/tts/create`)
```bash
curl -X POST https://{{domain}}/api/v3/tts/create \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "seed-audio-1.0",
    "text_prompt": "女聲（溫柔平靜）声音@音频1\n深夜雨聲中，女聲輕聲說道：我們終於到了。",
    "references": [{ "speaker": "zh_female_vv_uranus_bigtts" }],
    "audio_config": { "format": "mp3", "sample_rate": 44100, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
  }'
```

| 參數 | 必填 | 說明 |
| :--- | :--- | :--- |
| `model` | **是** | `seed-audio-1.0`（支援 `X-Api-Resource-Id` 標頭） |
| `text_prompt` | **是** | 提示詞（≤3000 字）；**`references` 中的 `speaker`/參考音須按順序以 `@音频1`–`@音频3` 引用** |
| `references` | 否 | `{"speaker":"..."}`、`{"image_url":"..."}`（或 `image_bytes`，≤1）、`{"audio_url":"..."}`（或 `audio_data`，≤3）；**參考圖與音色/參考音互斥**（`400`） |
| `audio_config` | 否 | `format`（`mp3`/`wav`/`pcm`/`ogg_opus`）、`sample_rate`（`ogg_opus` 固定 `48000`，`wav`/`pcm` 預設 `40000`，`mp3` 預設 `44100`）、`speech_rate`/`loudness_rate`（`-50`–`100`）、`pitch_rate`（`-12`–`12`） |

* 透傳原生 JSON（含 `audio` Base64 及/或臨時 `url`、`original_duration`、`duration`）。

### 避坑：`references` 必綁 `@音频N`（多角色範例）
傳了 `speaker`/參考音但未在 `text_prompt` 寫 `@音频N` 會報 `55001309: audio generate internal error`；須按陣列順序一對一引用並匹配性別風格：
```json
{
  "model": "seed-audio-1.0",
  "text_prompt": "角色A（中青年男性，低沉沉穩）声音@音频1，角色B（中年男性，略帶沙啞）声音@音频2\n手機震動伴隨微雨。角色A嚴肅問：「方案確認了嗎？」角色B平靜答：「已核對完畢，明天按計畫推進。」隨後輕腳步聲。",
  "references": [{ "speaker": "zh_male_example_speaker_1" }, { "speaker": "zh_male_example_speaker_2" }],
  "audio_config": { "format": "mp3", "sample_rate": 48000, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
}
```

---

## 5. 音色速查

3.0 與 1.0/2.0 音色不互通（支援聲音復刻 ID）；下方完整音色庫可搜尋、一鍵複製與試聽全量音色。

| 適用模型 | 常用範例（可直接複製） |
| :--- | :--- |
| **TTS 3.0 中文** | 團子 `multi_female_tuanzi_v3_uranus_bigtts` · 小天 `multi_male_taocheng_v3_uranus_bigtts` · 雲舟 `multi_male_m191_v3_uranus_bigtts` |
| **TTS 3.0 方言/英文** | 粵語 `multi_male_cantonesemalevoicedb_3_v3_uranus_bigtts` · 四川話 `multi_female_sichuandialectfemalevoicedb_3_v3_uranus_bigtts` · Jamie `multi_male_jamie_v3_uranus_bigtts` |
| **TTS 2.0 / 音訊 1.0 / 1.5** | Vivi `zh_female_vv_uranus_bigtts` · 小何 `zh_female_xiaohe_uranus_bigtts` · 阿虎 `zh_male_wennuanahu_uranus_bigtts` · 小明 `zh_male_jieshuoxiaoming_uranus_bigtts` |
