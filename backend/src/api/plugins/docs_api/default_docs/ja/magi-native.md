# MAGI-2 公式ネイティブ & Ark 互換プロトコル

Sand.ai 公式 API または Ark SDK を利用中の場合、Base URL を本プラットフォームに向け API キーを差し替えるだけでそのまま呼び出せます。[Sand.ai 公式ドキュメント](https://platform.sand.ai/docs/get-started)

### 1. エンドポイント
* **Sand.ai ネイティブ送信**：`POST /v2/generations`
* **Sand.ai ネイティブ照会**：`GET /v2/generations/{id}`
* **Sand.ai Ark 互換送信**：`POST /compatible/ark/api/v3/contents/generations/tasks`
* **Sand.ai Ark 互換照会**：`GET /compatible/ark/api/v3/contents/generations/tasks/{id}`
* **認証ヘッダー**: `Authorization: Bearer sk-your_token_here`

### 2. ステータスと制約
* **ネイティブ（`/v2/generations/{id}`）**：`queued`、`processing`、`succeeded`（`output.videoUrl`）、`failed`、`canceled`。
* **Ark 互換（`/compatible/ark/.../{id}`）**：`queued`、`running`、`succeeded`（`content.video_url`）、`failed`、`cancelled`、`expired`。
* **主な制約**：`1080p` 固定（総画素数 ≈ `1920×1080` 等価で換算）、`4`〜`30` 秒整数または `-1` 自動選択、比率 `adaptive` 対応、音声既定オン、`safetyIdentifier` / `safety_identifier` は照会時にそのまま返却、参照素材は公開 `https://` URL のみ。`watermark` 等の非対応フィールドは送信不可。完了時は認証不要の直リンクを返します。

### 3. リクエスト例

#### A. Sand.ai ネイティブ・マルチモーダル参照 (`POST /v2/generations`)
```bash
curl -X POST https://{{domain}}/v2/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "parts": [
      { "type": "text", "text": "提灯が灯る石畳の路地で赤い衣装の踊り手が舞い、古琴の音色が響く" },
      { "type": "reference_image", "image": { "url": "https://example.com/dancer.png" } },
      { "type": "reference_audio", "audio": { "url": "https://example.com/guqin.mp3" } }
    ],
    "duration": 6,
    "aspectRatio": "16:9",
    "resolution": "1080p",
    "generateAudio": true
  }'
```

#### B. Sand.ai Ark 互換・先頭末尾フレーム (`POST /compatible/ark/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/compatible/ark/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "content": [
      { "type": "text", "text": "朝霧が晴れ、陽光に輝く湖面へカメラが滑らかに進む" },
      { "type": "image_url", "image_url": { "url": "https://example.com/start.png" }, "role": "first_frame" },
      { "type": "image_url", "image_url": { "url": "https://example.com/end.png" }, "role": "last_frame" }
    ],
    "duration": 5,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

> [!TIP]
> Ark 公式 SDK では `base_url` を `https://{{domain}}/compatible/ark/api/v3` に設定してください。照会は `GET /v2/generations/{id}` または `/compatible/ark/api/v3/contents/generations/tasks/{id}` を使用します。全パラメータ一覧は **[MAGI-2 動画生成]({{doc:magi-video}})** を参照してください。
