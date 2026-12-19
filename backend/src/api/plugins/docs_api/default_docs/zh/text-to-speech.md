# 语音合成接口 (Text-to-Speech)

OpenAI 标准兼容语音合成接口：`POST /v1/audio/speech`。

### 1. 语音合成接口
* **路径**: `/v1/audio/speech`
* **请求方式**: `POST`
* **鉴权方式**: `Authorization: Bearer sk-your_token`

#### 请求参数说明
| 参数名 | 类型 | 必填 | 说明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 是 | 语音合成模型名，如 `tts-1`、`tts-1-hd`、`gpt-4o-mini-tts`（亦可传入平台已接入的豆包/百炼等语音模型 ID） |
| `input` | `string` | 是 | 待合成的文本内容，最大长度取决于具体模型规格 |
| `voice` | `string` | 是 | 音色标识：OpenAI 标准音色如 `alloy`、`echo`、`fable`、`onyx`、`nova`、`shimmer`、`ash`、`coral`、`sage`；调用非 OpenAI 厂商模型时请传入对应模型的音色 ID |
| `response_format` | `string` | 否 | 音频流返回格式，可选：`mp3`（默认）、`opus`、`aac`、`flac`、`wav`、`pcm` |
| `speed` | `number` | 否 | 语速调节倍数（OpenAI 标准范围 `0.25` ~ `4.0`，默认 `1.0`） |
| `instructions` | `string` | 否 | 可选，自然语言语音风格/情感控制指令（需模型支持，如 `gpt-4o-mini-tts`） |

#### 调用示例
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -o output.mp3 \
  -d '{
    "model": "tts-1",
    "input": "您好，欢迎使用统一智能语音合成服务。",
    "voice": "alloy",
    "response_format": "mp3",
    "speed": 1.0
  }'
```

> [!NOTE]
> 该接口直接返回纯二进制音频数据流（HTTP 二进制响应，`Content-Type` 为 `audio/mpeg` 或对应格式 MIME），可直接保存为音频文件播放。

> [!TIP]
> 豆包全系音频（`doubao-seed-audio-1-5-261128` / `doubao-seed-tts-3.0` / `seed-tts-2.0` / `seed-audio-1.0`）示例与参数见 **[豆包语音与音频]({{doc:volc-audio}})**。
> 阿里千问全系音频（`qwen-audio-3.1-tts-flash` / `plus` / `next`）示例与参数见 **[千问语音与音频]({{doc:qwen-audio}})**。
