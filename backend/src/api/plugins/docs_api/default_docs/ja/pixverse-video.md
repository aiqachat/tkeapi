# PixVerse V7 動画生成

PixVerse V7 動画モデル（`pixverse-v7-jm`）は、テキストから動画、先頭フレーム画像から動画、および画像/動画/音声のマルチモーダル参照生成に対応しており、OpenAI 互換プロトコルで非同期に呼び出せます。

- **OpenAI 互換プロトコル**：送信 `POST /v1/video/generations`、ポーリング `GET /v1/video/generations/{task_id}`（または `GET /v1/tasks/{task_id}`）

> [!NOTE]
> - **デフォルト仕様と対応範囲**：デフォルトは `resolution: "720p"`（`480p`、`720p`、`1080p`、`2k` に対応、**`4k` 非対応**）、`ratio: "16:9"`（`16:9`、`4:3`、`3:2`、`21:9`、`1:1`、`9:16`、`3:4`、`2:3` に対応、**`adaptive` 非対応**）、`duration: 5`（`4`–`60` の整数秒）。
> - **モード・素材制約**：**末尾フレーム（`last_frame`）は非対応です**。先頭フレームは 1 枚のみで参照素材との混用不可です。`images` に URL 1 枚のみ指定時は `first_frame`、2 枚以上または `videos`/`audios` 併用時は自動で `reference_image` となります（動画/音声なしで 1 枚のみ参照画像にする場合は `{ "url": "...", "role": "reference_image" }` を明示してください）。参照素材は 3 種合計 40 件まで（画像 ≤ 30、動画 ≤ 5・各 3–30 秒・合計 ≤ 30 秒、音声 ≤ 5・各 3–30 秒・合計 30 秒未満かつ音声単独不可）。公開 URL は認証なしで直接ダウンロード可能である必要があります。
> - **課金と保持期限**：「`（出力秒数 + 参照動画合計秒数）× 解像度単価`」で課金されます（先頭フレーム・参照画像・参照音声は非課金）。`videos` 指定時、完了レスポンスの `usage` には `input_video_duration`、`output_video_duration`、合計課金秒数 `duration` が返ります。生成動画 URL の有効期限は最大 72 時間のため、完了後は速やかにダウンロード保存してください。

---

## 1. 動画生成タスク送信 (POST)

### A. テキストから動画
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "海辺の夕暮れ、岩礁に打ち寄せる波、ゆっくり横移動するカメラ、映画のような光影",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. 先頭フレーム画像から動画
> 先頭フレーム画像 1 枚のみ指定可能で、参照画像・動画・音声とは混用できません（`last_frame` 非対応）。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "人物が振り向いてカメラに向かって歩く、自然光",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. マルチモーダル参照生成（画像 + 動画 + 音声）
> 音声単独での指定は不可です。`images` または `videos` と併用してください。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "参照画像のキャラクターを使い、参照動画のカメラワークと参照音声のリズムに合わせて雨夜の街を走る",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. タスク結果ポーリング (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. パラメータ辞書

| パラメータ | 型 | 必須 | デフォルト | 説明 |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **はい** | - | モデル ID（例：`pixverse-v7-jm`） |
| `prompt` | `string` | **はい** | - | プロンプト（最大 20,000 文字） |
| `images` / `image_urls` | `array` | いいえ | - | 先頭フレーム（1 枚）または参照画像（≤ 30 枚、URL または Base64）。1 枚 URL は `first_frame`、2 枚以上または動画/音声併用時は `reference_image`（単独 1 枚を参照画像にする場合は `role: "reference_image"` 明示）。`last_frame` 非対応 |
| `videos` | `array` | いいえ | - | 参照動画の公開 HTTP/HTTPS URL 配列（≤ 5 本、各 3–30 秒、合計 ≤ 30 秒） |
| `audios` | `array` | いいえ | - | 参照音声の公開 HTTP/HTTPS URL 配列（≤ 5 本、各 3–30 秒、合計 30 秒未満；画像または動画との併用必須・非課金） |
| `resolution` | `string` | いいえ | `"720p"` | 解像度：`480p`、`720p`、`1080p`、`2k`（`4k` 非対応） |
| `ratio` | `string` | いいえ | `"16:9"` | アスペクト比：`16:9`、`4:3`、`3:2`、`21:9`、`1:1`、`9:16`、`3:4`、`2:3`（`adaptive` 非対応） |
| `duration` | `integer` | いいえ | `5` | 出力動画秒数（`4`–`60` の整数） |
| `callback_url` | `string` | いいえ | - | 非同期完了時のコールバック URL（公開アクセス可能な HTTPS） |

---

## 4. レスポンス例

**送信**：`{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**完了**（8 秒出力 + 6 秒参照動画の場合）：
```json
{
  "id": "vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b",
  "object": "video.generation",
  "status": "completed",
  "created": 1783819200,
  "data": [{ "url": "https://example.com/output/pixverse_v7.mp4" }],
  "usage": {
    "SR": 720,
    "ratio": "9:16",
    "input_video_duration": 6,
    "output_video_duration": 8,
    "duration": 14
  }
}
```

非同期ポーリングでは HTTP 200 でも `"status": "failed"` が返る場合があります。詳細は [ゲートウェイの主なエラーコードとトラブルシューティング]({{error_codes_href}}) をご参照ください。