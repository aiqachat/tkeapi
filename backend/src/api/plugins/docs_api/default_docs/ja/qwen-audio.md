# Qwen 音声合成・オーディオ

OpenAI 互換（バイナリ音声）と Alibaba DashScope ネイティブ（JSON 透過）に対応。[公式ドキュメント](https://help.aliyun.com/zh/model-studio/qwen-tts)

## モデル・ルート早見表

| モデル | 機能 | OpenAI 互換（バイナリ） | DashScope ネイティブ（JSON） | 仕様 | 課金 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `qwen-audio-3.1-tts-flash` | 高速音声合成、`instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | 3.1 音色；`mp3`/`wav`/`pcm`；`16000`/`24000`/`48000` | 入力/出力トークン |
| `qwen-audio-3.1-tts-plus` | 高表現力音声合成、`instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | 同上 | 文字数（非 ASCII=2、ASCII=1） |
| `qwen-audio-3.1-tts-next` | 汎用オーディオ生成（会話/効果音/環境音/ステレオ/参照音声 ≤3） | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | 固定音色不要；`wav`/`mp3`/`pcm`；`24000`/`48000`；1/2ch | 入力/出力トークン |

> [!TIP]
> 音声ファイル直取得は `POST /v1/audio/speech`、ネイティブ JSON（`request_id`/`output.audio`/`usage`）や SDK 利用は `/api/v1/services/audio/tts/SpeechSynthesizer`。認証：`Authorization: Bearer sk-your_token`。

---

## 1. 音声合成 3.1 (`qwen-audio-3.1-tts-flash` / `plus`)

### OpenAI 互換 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": "こんにちは、Qwen 音声合成 3.1 へようこそ。",
    "voice": "longanhuan_v3.1",
    "response_format": "mp3",
    "sample_rate": 24000,
    "instructions": "優しく自然、落ち着いたテンポ"
  }'
```
* `qwen-audio-3.1-tts-plus` で高表現力版に切替；未指定や OpenAI/Doubao 音色時は `longanhuan_v3.1` に自動フォールバック；既定 `mp3`/`24000`。

### DashScope ネイティブ (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": { "text": "こんにちは、Qwen 音声合成 3.1 へようこそ。", "voice": "longanhuan_v3.1", "format": "mp3", "sample_rate": 24000, "instructions": "優しく自然、落ち着いたテンポ" }
  }'
```
* ネイティブ JSON（`request_id`、`output.audio.url`/`data`、`usage`）を透過；`plus` は `usage.characters` 優先（非 ASCII=**2**、ASCII=**1**）。

---

## 2. オーディオ生成 (`qwen-audio-3.1-tts-next`)

複数話者の会話・ナレーション・ステレオ環境音・効果音を生成（参照音声 ≤3）。

### OpenAI 互換 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": "雨夜のカフェ、@voice1 が優しく言う：お久しぶり。柔らかなピアノが流れる。",
    "audio_urls": ["https://example.com/voice.wav"],
    "response_format": "wav",
    "sample_rate": 48000,
    "channels": 2
  }'
```
* `audio_urls` 任意（≤3）；既定 `wav`/`48000`/`channels: 2`（ステレオ、`1` モノラル可）。

### DashScope ネイティブ (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": {
      "text_prompt": "小雨の通り、@voice1 が落ち着いて尋ねる：計画は確定？@voice2 が笑って答える：確認済み、明日開始です。",
      "references": [{ "audio_url": "https://example.com/a.wav" }, { "audio_url": "https://example.com/b.wav" }],
      "format": "wav", "sample_rate": 48000, "channels": 2
    }
  }'
```
* `@音频1`–`@音频3` は自動で `@voice1`–`@voice3` に変換；参照音声があり未指定の場合は先頭に自動補完。

---

## 3. 音色早見表

`flash`/`plus` 専用（`next` はプロンプトまたは `references` で指定）。下部カタログは **Qwen 3.1** を既定表示し、検索・コピー・試聴に対応。

| カテゴリ | 代表音色（コピー可） |
| :--- | :--- |
| **中国語・女性** | 龍安歓 `longanhuan_v3.1` · 龍安芊 `longanqian_v3.1` · 龍安霊心 `longanlingxin_v3.1` · 龍安風悦 `longanfengyue_v3.1` · 龍安筠 `longanyun_v3.1` |
| **中国語・男性** | 許南川 `xunanchuan_v3.1` · 龍安燃 `longanran_v3.1` · 龍安洋 `longanyang_v3.1` |
| **英語 / 多言語** | Beth `beth_v3.1` · Betty `betty_v3.1` · Cally `cally_v3.1` |
