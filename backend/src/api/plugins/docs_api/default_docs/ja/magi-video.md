# MAGI-2 動画生成

Sand.ai の映像・音声同時生成モデル `magi-2` は **1080p 画質・4〜30 秒の整数尺・既定の同期音声生成**に対応し、テキスト生成、先頭/末尾フレーム制御、画像・動画・音声のマルチモーダル参照をカバーします。

* **OpenAI 互換**：作成 `POST /v1/video/generations`、照会 `GET /v1/video/generations/{task_id}`（または `/v1/tasks/{task_id}`）
* **Sand.ai 公式ネイティブ**：作成 `POST /v2/generations`、照会 `GET /v2/generations/{id}`
* **Sand.ai Ark 互換**：作成 `POST /compatible/ark/api/v3/contents/generations/tasks`、照会 `GET /compatible/ark/api/v3/contents/generations/tasks/{id}`（ネイティブ・Ark 例は **[MAGI-2 ネイティブ]({{doc:magi-native}})** を参照）

> [!NOTE]
> * **既定仕様**：解像度は `1080p` 固定（総画素数 ≈ `1920×1080` 等価で縦横換算）、尺は `4`〜`30` 秒の整数または `-1` 自動選択（既定 `5`）、`generate_audio` / `generateAudio` は既定 `true`。
> * **参照素材**：公開 `https://` URL のみ対応（画像 ≤ 10 枚、動画 ≤ 5 本・合計 ≤ 30 秒、音声 ≤ 5 本・合計 ≤ 30 秒）。
> * **フレーム制御と複数画像参照**：`images` に画像 1 枚または `role: "first_frame"` / `"last_frame"` を指定するとフレーム制御、2 枚以上の URL（または `role: "reference_image"`）でマルチ画像参照になります。
> * **`watermark` 非対応**：公式プロトコルでは `watermark` を送信しないでください。完了時は認証不要の直リンクを返します。

---

## 1. タスク作成 (POST)

* **POST**: `https://{{domain}}/v1/video/generations`
* **認証ヘッダー**: `Authorization: Bearer sk-your_token_here`

### A. テキストから動画
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "雨夜のサイバーパンクな東京の街並み、濡れたアスファルトにネオンが反射し、カメラがゆっくり前進、雨音と遠くの街の環境音",
    "duration": 5,
    "ratio": "16:9",
    "resolution": "1080p",
    "generate_audio": true
  }'
```

### B. 先頭 / 先頭・末尾フレーム制御
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "静かな夜明けの雪山から黄金色の夕暮れの雲海へ滑らかに移行、カメラがゆっくり上昇し柔らかな風音が広がる",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "duration": 8,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

### C. マルチモーダル参照（画像 / 動画 / 音声）
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "参照画像のキャラクター外観と参照動画のカメラワークを維持し、海辺の木道を歩きながら参照音声のメロディを融合",
    "images": ["https://example.com/character_1.png", "https://example.com/scene_ref.png"],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/bgm_ref.mp3"],
    "duration": 10,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

---

## 2. 結果ポーリング (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/task_01jxyz... \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. パラメータ一覧

| OpenAI 互換 | Sand.ai ネイティブ (`/v2/generations`) | Ark 互換 (`/compatible/ark/...`) | 型 | 必須 | 既定値 | 説明と制限 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `model` | `string` | **必須** | - | モデル ID（例：`magi-2`）。 |
| `prompt` | `parts[type="text"].text` | `content[type="text"].text` | `string` | 条件付 | - | 映像・動作プロンプト（最大 15,000 文字；テキスト生成時は必須、画像/参照ありの公式 Ark では任意だが一部中継チャネルでは必須）。 |
| `images` / `image_urls` | `parts[type="reference_image"].image.url` | `content[type="image_url"]` (`role: "first_frame" \| "last_frame" \| "reference_image"`) | `array` | 任意 | - | 参照画像 URL または `{url, role}` オブジェクト配列（最大 10 枚；1 枚で先頭フレーム、`first_frame` / `last_frame` / `reference_image` 指定可、2 枚以上の URL でマルチ画像参照）。 |
| `videos` | `parts[type="reference_video"].video.url` | `content[type="video_url"].video_url.url` | `array` | 任意 | - | 参照動画 URL（最大 5 本；各 2〜30 秒、合計 ≤ 30 秒）。 |
| `audios` | `parts[type="reference_audio"].audio.url` | `content[type="audio_url"].audio_url.url` | `array` | 任意 | - | 参照音声 URL（最大 5 本；合計 ≤ 30 秒）。 |
| `duration` | `duration` | `duration` | `integer` | 任意 | `5` | 動画秒数（`4`〜`30` の整数、または `-1` で自動選択）。 |
| `ratio` | `aspectRatio` | `ratio` | `string` | 任意 | `"16:9"` | アスペクト比：`"21:9"`, `"16:9"`, `"4:3"`, `"1:1"`, `"3:4"`, `"9:16"`, `"adaptive"`（ネイティブは `w:h` にも対応）。 |
| `resolution` | `resolution` | `resolution` | `string` | 任意 | `"1080p"` | 解像度（`"1080p"` のみ；総画素数基準で縦横換算、例：`21:9` は約 `2206×946`）。 |
| `generate_audio` | `generateAudio` | `generate_audio` | `boolean` | 任意 | `true` | `true` 音声生成 / `false` ミュート。 |
| `enhance_prompt` | `enhancePrompt` | `enhance_prompt` | `boolean` | 任意 | `false` | `true` 有効 / `false` 無効（プロンプト自動最適化）。 |
| `seed` | `seed` | `seed` | `integer` | 任意 | `-1` | 乱数シード（`-1` でランダム、または `0`〜`4294967295`）。 |
| - | - | `omni_reference_task_type` | `string` | 任意 | - | マルチモーダル参照モード（Ark 任意、例：`"auto"`）。 |
| `safety_identifier` | `safetyIdentifier` | `safety_identifier` | `string` | 任意 | - | エンドユーザー安全識別子（空白なしの印字可能 ASCII 1〜64 文字、照会時にそのまま返却）。 |

---

## 4. レスポンス例

```json
{
  "id": "task_01jxyz1234567890",
  "object": "video.generation",
  "status": "completed",
  "created": 1796378400,
  "data": [{ "url": "https://cdn.example.com/videos/magi2_output.mp4" }]
}
```
