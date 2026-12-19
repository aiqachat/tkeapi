# 音声合成 API (Text-to-Speech)

OpenAI 標準互換の音声合成エンドポイント：`POST /v1/audio/speech`。

### 1. 音声合成エンドポイント
* **パス**: `/v1/audio/speech`
* **リクエストメソッド**: `POST`
* **認証方式**: `Authorization: Bearer sk-your_token`

#### リクエストパラメータ
| パラメータ | 型 | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | はい | 音声合成モデル名（例：`tts-1`、`tts-1-hd`、`gpt-4o-mini-tts`。本プラットフォームで統合済みの他社音声モデル ID も指定可能） |
| `input` | `string` | はい | 音声合成するテキスト内容（最大文字数はモデル仕様に依存） |
| `voice` | `string` | はい | 話者（音色）識別子：OpenAI 標準話者（`alloy`、`echo`、`fable`、`onyx`、`nova`、`shimmer`、`ash`、`coral`、`sage`）、または他社モデル対応の話者 ID |
| `response_format` | `string` | いいえ | 出力音声フォーマット：`mp3`（デフォルト）、`opus`、`aac`、`flac`、`wav`、`pcm` |
| `speed` | `number` | いいえ | 再生速度の倍率（OpenAI 標準範囲 `0.25`～`4.0`、デフォルト `1.0`） |
| `instructions` | `string` | いいえ | 任意。自然言語による話し方・感情コントロール指示（`gpt-4o-mini-tts` 等対応モデル向け） |

#### 呼び出し例
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -o output.mp3 \
  -d '{
    "model": "tts-1",
    "input": "こんにちは、統合テキスト音声合成サービスへようこそ。",
    "voice": "alloy",
    "response_format": "mp3",
    "speed": 1.0
  }'
```

> [!NOTE]
> 本エンドポイントは純粋なバイナリ音声ストリーム（`Content-Type` は `audio/mpeg` または対応形式の MIME）を直接返却するため、そのまま音声ファイルとして保存・再生できます。

> [!TIP]
> Doubao 音声モデル（`doubao-seed-audio-1-5-261128` / `doubao-seed-tts-3.0` / `seed-tts-2.0` / `seed-audio-1.0`）の例・仕様は **[Doubao 音声合成・オーディオ]({{doc:volc-audio}})** を参照。
> Alibaba Qwen 音声モデル（`qwen-audio-3.1-tts-flash` / `plus` / `next`）の例・仕様は **[Qwen 音声合成・オーディオ]({{doc:qwen-audio}})** を参照。
