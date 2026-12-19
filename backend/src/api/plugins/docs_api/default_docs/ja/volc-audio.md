# Doubao 音声合成・オーディオ

OpenAI 互換（バイナリ音声）と Volcengine ネイティブ（JSONL/SSE/JSON 透過）の両経路に対応。[音声生成 1.5 公式ドキュメント](https://docs.volcengine.com/docs/ark/generate-audio-api?lang=zh) · [3.0 公式](https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh) · [2.0 公式](https://www.volcengine.com/docs/6561/1598757)

## モデル・ルート早見表

| モデル | 特徴 | OpenAI 互換（バイナリ） | Volcengine ネイティブ（透過） | 話者 / 形式 / 話速 | 課金 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `doubao-seed-audio-1-5-261128`（音声生成推奨） | 最大6分生成、音声/画像/動画参照、ステム分離（≤6トラック）、30言語動画吹替 | `POST /v1/audio/speech` | `POST /api/v3/contents/generations`（JSON） | 2.0 `speaker://`（≤6本）；`wav`/`mp3`/`pcm`/`ogg_opus`；`-50`–`100` | `usage.duration_ms` タスク別4段階/分 |
| `doubao-seed-tts-3.0`（推奨） | 100+ 言語方言、感情タグ、`instructions`、タイムスタンプ | `POST /v1/audio/speech` | `POST /api/v3/text-to-speech/{voice_id}/streaming`（JSONL） | **3.0 専用**；`mp3`/`ogg_opus`/`pcm`；`0.5`–`2.0` | 入力文字数（漢字=2、他=1） |
| `seed-tts-2.0` | 定番多言語、SSE/Chunked、`mix_speaker` | `POST /v1/audio/speech` | `POST /api/v3/tts/unidirectional/sse`（SSE）<br>`POST /api/v3/tts/unidirectional`（Chunked） | 2.0 話者；`mp3`/`wav`/`pcm`/`ogg_opus`；`-50`–`100` | 上流 `usage.text_words` |
| `seed-audio-1.0` | 対話・効果音・環境音（≤120秒）、画像/音声参照 | `POST /v1/audio/speech` | `POST /api/v3/tts/create`（JSON） | 任意 2.0 `speaker`（`@音频N` 必須）；同左 | 上流 `original_duration` 秒 |

> [!TIP]
> 再生用ファイル直取得は `POST /v1/audio/speech`、公式 SDK や `alignment` 字幕・生 JSON は `/api/v3/...` を使用。認証は `Authorization: Bearer sk-...` または `X-Api-Key: sk-...`（2.0 ネイティブは `X-Api-Key` 推奨）。

---

## 1. 音声生成 1.5 (`doubao-seed-audio-1-5-261128`)

Volcengine Ark 同期 API に対応し、**テキスト音声生成・マルチモーダル参照生成（画像/音声/動画）・音声ステム分離・30言語動画吹替** の 4 種排他タスクをサポート（最大 6 分、プロンプト上限 10,000 文字）。

### OpenAI 互換クイック呼び出し (`POST /v1/audio/speech`)
バイナリ音声を直接返却します：
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "input": "女性ナレーター（@音频1、自然で穏やか）：[0.5s:5.0s] Doubao 音声生成 1.5 へようこそ。柔らかなピアノBGM。",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "wav",
    "sample_rate": 44100,
    "watermark": false
  }'
```
* **互換メモ**：`voice`（2.0 話者 ID）は自動で `speaker://` を付与；フラットに `image_url`(≤1)、`audio_urls`(≤6)、`video_url`(≤1)、`watermark`（`true` 透かしあり / `false` なし、既定 `false`）を指定可能。既定フォーマットは `wav`（`44100` Hz、`40000` 廃止、`ogg_opus` は `48000` のみ）。

### Volcengine Ark ネイティブ (`POST /api/v3/contents/generations`)
ネイティブ JSON（複数トラック `content.audios[]`、`content.video_url`、`content.subtitles[]`、`usage.duration_ms`）をそのままパススルーします。**ステム分離・動画吹替・字幕出力はこのルートをご利用ください。**

```bash
# ① マルチモーダル参照（音声 + 動画） / ステム分離は role: "separate_audio" / 動画吹替は role: "dubbing_video" + dubbing_config
curl -X POST https://{{domain}}/api/v3/contents/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "content": [
      { "type": "text", "text": "@音频1 の声で雨夜の環境音とともに読み上げ：ようやく着きました。" },
      { "type": "audio_url", "audio_url": { "url": "speaker://zh_female_vv_uranus_bigtts" }, "role": "reference_audio" },
      { "type": "video_url", "video_url": { "url": "https://example.com/scene.mp4" }, "role": "reference_video" }
    ],
    "output_format": "wav",
    "audio_config": { "sample_rate": 44100 },
    "include": ["video_url", "subtitles.srt"]
  }'
```
* **課金基準**：`usage.duration_ms` を秒切上げ→分換算（速度調整の影響なし・失敗時は無料）——テキスト/非動画参照 `1.00`、動画参照 `6.00`、動画吹替 `4.00`、ステム分離 `0.35` 元/分。画像は音声/動画と併用不可、分離・吹替は速度/音量/音程指定不可、出力 URL は 24 時間（最大 100 回）有効。

---

## 2. 音声合成 3.0 (`doubao-seed-tts-3.0`)

### OpenAI 互換 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "doubao-seed-tts-3.0",
    "input": "こんにちは、Doubao 音声合成 3.0 へようこそ。",
    "voice": "multi_female_tuanzi_v3_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 1.0,
    "instructions": "優しく自然に"
  }'
```
* 互換補足：`wav` は `mp3` へフォールバック、`pcm` は `bit_rate` 省略、`instructions` は文字列/配列対応。下の `output_format`/`voice_settings` 各項目と `session_id`/`pronunciation_dictionary`/`watermark`/`text_normalization`/`enable_markdown_filter`/`silence_duration` もフラット指定可。

### Volcengine ネイティブ (`POST /api/v3/text-to-speech/{voice_id}/streaming`)
```bash
curl -X POST https://{{domain}}/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "text": "こんにちは、Doubao 音声合成 3.0 へようこそ。",
    "model_id": "doubao-seed-tts-3.0",
    "language_code": "auto",
    "output_format": { "format": "mp3", "sample_rate": 24000, "bit_rate": 64000 },
    "voice_settings": { "speed": 1.0, "volume": 1.0, "pitch": 0, "instructions": ["優しく自然に"] },
    "enable_subtitle": true
  }'
```
* JSONL イベント（`ready`/`audio` Base64/`alignment`/`final`）をそのまま返却。ストリーム内 `{"event":"error",...}` は自動 0 課金返金。

| パラメータ | 必須 | 説明 |
| :--- | :--- | :--- |
| `voice_id`（パス）/`voice` | **はい** | 3.0 専用話者またはクローン ID（1.0/2.0 非対応） |
| `text` / `input` | **はい*** | テキスト（≤10,000 文字、感情タグ可）；ネイティブでは `ssml` と排他 |
| `ssml` | いいえ | ネイティブ用 SSML（`text` と排他） |
| `model_id` / `model` | いいえ* | 互換は `doubao-seed-tts-3.0` 必須；ネイティブ省略可（同既定） |
| `language_code` | いいえ | 言語/方言、既定 `auto`（例：`zh-CN-x-sichuan`） |
| `output_format` | いいえ | `format`（`mp3`/`ogg_opus`/`pcm`）、`sample_rate`（`ogg_opus` 固定 `48000`、既定 `24000`）、`bit_rate`（`64000`/`160000`） |
| `voice_settings` | いいえ | `speed`/`volume`（`0.5`–`2.0`）、`pitch`（`-12`–`12`）、`instructions`（配列）、`similarity_boost`、`dialect_boost` |
| `enable_subtitle` | いいえ | `true` `alignment` タイムスタンプ出力 / `false` 出力しない（既定 `false`、ネイティブ JSONL のみ） |

> [!NOTE]
> **3.0 文字課金**：漢字 = **2**、その他（英数字/かな/記号/空白/改行）= **1**。例：`你好，world!` = **11**、`日本のアニメ` = **8**。

---

## 3. 音声合成 2.0 (`seed-tts-2.0`)

### OpenAI 互換 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "seed-tts-2.0",
    "input": "こんにちは、Doubao 音声合成 2.0 へようこそ。",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 0
  }'
```
* `speed` は `audio_params.speech_rate`（`-50`–`100`、`0` 標準、`100`=2x、`-50`=0.5x）に対応、`mix_speaker` 利用可。

### Volcengine ネイティブ (`SSE` / `Chunked`)
* **パス**：`POST /api/v3/tts/unidirectional/sse`（SSE）または `/api/v3/tts/unidirectional`（Chunked）；`X-Api-Resource-Id` または `model` でモデル指定。
```bash
curl -X POST https://{{domain}}/api/v3/tts/unidirectional/sse \
  -H "X-Api-Key: sk-your_token" \
  -H "X-Api-Resource-Id: seed-tts-2.0" \
  -H "Content-Type: application/json" \
  -d '{
    "user": { "uid": "demo_user" },
    "req_params": {
      "text": "こんにちは、Doubao 音声合成 2.0 です。",
      "speaker": "zh_female_vv_uranus_bigtts",
      "audio_params": { "format": "mp3", "sample_rate": 24000, "speech_rate": 0 }
    }
  }'
```
* 公式 JSON フレーム透過（`code: 0/3000` に Base64 `data`、`code: 20000000` で終了・`usage.text_words` 返却）。

---

## 4. 音声生成 1.0 (`seed-audio-1.0`)

対話・効果音・環境音を生成（≤120秒）。上流 `original_duration` 秒で課金（`speech_rate` 影響なし）。

### OpenAI 互換 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.mp3 \
  -d '{
    "model": "seed-audio-1.0",
    "input": "話者A（穏やかな女性声）声音@音频1\n深夜の雨音の中、話者Aがささやく：やっと着いたね。",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 44100,
    "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0
  }'
```
* 互換補足：`voice` 任意、`image_url`（≤1）や `audio_urls`（≤3）をフラット指定可（画像と話者/音声は排他、`400`）。

### Volcengine ネイティブ (`POST /api/v3/tts/create`)
```bash
curl -X POST https://{{domain}}/api/v3/tts/create \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "seed-audio-1.0",
    "text_prompt": "話者A（穏やかな女性声）声音@音频1\n深夜の雨音の中、話者Aがささやく：やっと着いたね。",
    "references": [{ "speaker": "zh_female_vv_uranus_bigtts" }],
    "audio_config": { "format": "mp3", "sample_rate": 44100, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
  }'
```

| パラメータ | 必須 | 説明 |
| :--- | :--- | :--- |
| `model` | **はい** | `seed-audio-1.0`（`X-Api-Resource-Id` 可） |
| `text_prompt` | **はい** | プロンプト（≤3000 文字）；**`references` の `speaker`/参照音声は配列順に `@音频1`–`@音频3` で必ず引用** |
| `references` | いいえ | `{"speaker":"..."}`、`{"image_url":"..."}`（`image_bytes`、≤1）、`{"audio_url":"..."}`（`audio_data`、≤3）；**画像は `speaker`/音声と排他**（`400`） |
| `audio_config` | いいえ | `format`（`mp3`/`wav`/`pcm`/`ogg_opus`）、`sample_rate`（`ogg_opus` 固定 `48000`、`wav`/`pcm` 既定 `40000`、`mp3` 既定 `44100`）、`speech_rate`/`loudness_rate`（`-50`–`100`）、`pitch_rate`（`-12`–`12`） |

* 生 JSON 透過（`audio` Base64 / 一時 `url` / `original_duration` / `duration`）。

### 注意：`references` と `@音频N` の必須バインド（複数話者）
`speaker`/参照音声を指定して `@音频N` を未引用だと `55001309: audio generate internal error` となります。配列順に 1 対 1 で引用してください：
```json
{
  "model": "seed-audio-1.0",
  "text_prompt": "話者A（低音の成人男性）声音@音频1、話者B（ハスキーな中年男性）声音@音频2\n雨音とバイブ音。話者Aが真剣に尋ねる：「提案書は確認した？」話者Bが答える：「確認済み、明日進める。」軽い足音。",
  "references": [{ "speaker": "zh_male_example_speaker_1" }, { "speaker": "zh_male_example_speaker_2" }],
  "audio_config": { "format": "mp3", "sample_rate": 48000, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
}
```

---

## 5. 話者（音色）早見

3.0 と 1.0/2.0 の話者は非互換（クローン ID 対応）。下のカタログで全話者を検索・コピー・試聴できます。

| 対象モデル | 代表的な話者 |
| :--- | :--- |
| **TTS 3.0 中国語** | 团子 `multi_female_tuanzi_v3_uranus_bigtts` · 小天 `multi_male_taocheng_v3_uranus_bigtts` · 云舟 `multi_male_m191_v3_uranus_bigtts` |
| **TTS 3.0 方言/英語** | 広東語 `multi_male_cantonesemalevoicedb_3_v3_uranus_bigtts` · 四川語 `multi_female_sichuandialectfemalevoicedb_3_v3_uranus_bigtts` · Jamie `multi_male_jamie_v3_uranus_bigtts` |
| **TTS 2.0 / 音声 1.0 / 1.5** | Vivi `zh_female_vv_uranus_bigtts` · 小何 `zh_female_xiaohe_uranus_bigtts` · 阿虎 `zh_male_wennuanahu_uranus_bigtts` · 小明 `zh_male_jieshuoxiaoming_uranus_bigtts` |
