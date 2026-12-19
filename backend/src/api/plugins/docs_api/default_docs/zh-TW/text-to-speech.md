# 語音合成介面 (Text-to-Speech)

OpenAI 標準相容語音合成介面：`POST /v1/audio/speech`。

### 1. 語音合成介面
* **路徑**: `/v1/audio/speech`
* **請求方式**: `POST`
* **鑑權方式**: `Authorization: Bearer sk-your_token`

#### 請求參數說明
| 參數名稱 | 型別 | 必填 | 說明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 是 | 語音合成模型名稱，如 `tts-1`、`tts-1-hd`、`gpt-4o-mini-tts`（亦可傳入平台已接入的豆包/百煉等語音模型 ID） |
| `input` | `string` | 是 | 待合成的文字內容，最大長度取決於具體模型規格 |
| `voice` | `string` | 是 | 音色識別碼：OpenAI 標準音色如 `alloy`、`echo`、`fable`、`onyx`、`nova`、`shimmer`、`ash`、`coral`、`sage`；呼叫非 OpenAI 廠商模型時請傳入對應模型的音色 ID |
| `response_format` | `string` | 否 | 音訊串流回傳格式，可選：`mp3`（預設）、`opus`、`aac`、`flac`、`wav`、`pcm` |
| `speed` | `number` | 否 | 語速調整倍數（OpenAI 標準範圍 `0.25` ~ `4.0`，預設 `1.0`） |
| `instructions` | `string` | 否 | 選填，自然語言風格/情感控制指令（需模型支援，如 `gpt-4o-mini-tts`） |

#### 呼叫範例
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -o output.mp3 \
  -d '{
    "model": "tts-1",
    "input": "您好，歡迎使用統一智慧語音合成服務。",
    "voice": "alloy",
    "response_format": "mp3",
    "speed": 1.0
  }'
```

> [!NOTE]
> 此介面直接回傳純二進位音訊資料流（HTTP 二進位回應，`Content-Type` 為 `audio/mpeg` 或對應格式 MIME），可直接儲存為音訊檔案播放。

> [!TIP]
> 豆包全系音訊（`doubao-seed-audio-1-5-261128` / `doubao-seed-tts-3.0` / `seed-tts-2.0` / `seed-audio-1.0`）範例與參數見 **[豆包語音與音訊]({{doc:volc-audio}})**。
> 阿里千問全系音訊（`qwen-audio-3.1-tts-flash` / `plus` / `next`）範例與參數見 **[千問語音與音訊]({{doc:qwen-audio}})**。
