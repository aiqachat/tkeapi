# WAN 動画生成

OpenAI 互換：`POST /v1/video/generations`。ネイティブパス：`/api/v1/services/aigc/video-generation/video-synthesis`。[動画生成 API](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_3_1_0.204b56c3vDOeBa&scm=20140722.H_3049634._.OR_help-T_cn~zh-V_1)

- 送信：`POST /v1/video/generations`
- ポーリング：`GET /v1/video/generations/{task_id}` または `GET /v1/tasks/{task_id}`

> **モードの排他仕様**：先頭・最終フレーム（`first_frame` / `last_frame`）と参照系素材（`reference_*`、`file`、`link`）は併用できません。

---

## 1. OpenAI 互換連携 (POST)

* **パス**: `https://{{domain}}/v1/video/generations`
* **認証**: `Authorization: Bearer sk-your_token`

### A. テキストから動画生成

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "黄金色の落ち葉の中を駆け抜けるゴールデンレトリバー、映画のようなスローモーション、木漏れ日が差し込む森",
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. 画像から動画生成（先頭フレーム / 先頭・最終フレーム）

画像 1 枚 → 先頭フレーム、画像 2 枚 → 先頭・最終フレーム。`{ "url", "role" }` で明示的に指定することも可能です（`role` は `type` とも記述できます）。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "カメラがゆっくりと前進し、人物が自然に振り返る、光と影の一貫したつながり",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "720P",
    "duration": 5
  }'
```

### C. 複数画像参照による動画生成

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "画像1のキャラクターの外見と画像2の街並みを参照し、滑らかなトラッキングショットでキャラクターが自然に歩く",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/street.png", "role": "reference_image" }
    ],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. 画像＋動画＋音声マルチモーダル参照

参照画像または参照動画が少なくとも 1 つ必要です。**音声のみの指定はできません**。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "キャラクターの動きは参照動画に従い、口の動きは参照音声と一致させる",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/voice_ref.mp3"],
    "resolution": "1080P",
    "duration": 5
  }'
```

### E. ファイル / Web ページリンク参照

`files`、`links` は OpenAI 互換のフラット拡張フィールドで、デフォルトではそれぞれ `file`、`link` ロールにマッピングされます。

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "参照ドキュメントと製品ページの内容に基づいて解説動画を生成する",
    "files": ["https://example.com/brief.pdf"],
    "links": ["https://example.com/product-page"],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

---

## 2. ポーリング結果 (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. OpenAI 互換パラメータ一覧

| パラメータ | タイプ | 必須 | 説明 |
| :--- | :--- | :---: | :--- |
| `model` | `string` | はい | 例：`wan3.0-video` |
| `prompt` | `string` | はい | テキスト説明 |
| `images` / `image_urls` | `array` | いいえ | 下記の「メディア形式」および role 一覧表を参照 |
| `videos` | `array` | いいえ | 参照動画（デフォルトの role は `reference_video`） |
| `audios` | `array` | いいえ | 参照音声（デフォルトの role は `reference_audio`、単独での唯一参照は不可） |
| `files` | `array` | いいえ | 参照ファイル URL（デフォルトの role は `file`） |
| `links` | `array` | いいえ | 参照 Web ページ URL（デフォルトの role は `link`） |
| `resolution` / `size` | `string` | いいえ | 解像度レベル：`480P` / `720P` / `1080P`（`size` は大文字に自動変換） |
| `ratio` | `string` | いいえ | アスペクト比：`16:9` / `9:16` / `1:1` / `4:3` / `3:4` |
| `duration` | `integer` | いいえ | 動画長（整数秒、例：`5`、`10`、デフォルト `5`） |

**メディア形式**（`images` / `videos` / `audios` / `files` / `links` 共通）：

- URL 文字列のみ：`"https://..."`
- role 付きオブジェクト：`{ "url": "https://...", "role": "reference_image" }`（`role` は `type` とも記述可能）

**枚数に応じた `images` のデフォルト role**（明示指定なしの場合）：

| 枚数 | デフォルト role |
| :--- | :--- |
| 1 | `first_frame` |
| 2 | `first_frame` + `last_frame` |
| 3 枚以上 | すべて `reference_image` |

**すべての `role` 指定値**：

| role | 指定元フィールド | 説明 |
| :--- | :--- | :--- |
| `first_frame` | `images` / `image_urls` | 先頭フレーム |
| `last_frame` | `images` / `image_urls` | 最終フレーム |
| `reference_image` | `images` / `image_urls` | 参照画像 |
| `reference_video` | `videos` | 参照動画（Wan デフォルト） |
| `reference_audio` | `audios` | 参照音声 |
| `file` | `files` | 参照ファイル |
| `link` | `links` | 参照 Web ページ |

---

## 4. Alibaba Bailian ネイティブルート（概要）

| 機能 | パス |
| :--- | :--- |
| 動画送信 | `POST /api/v1/services/aigc/video-generation/video-synthesis` |
| タスク照会 | `GET /api/v1/tasks/{task_id}` |

すでに公式の `input` / `parameters` 構造を含んでいる場合はそのままパススルーされます。非同期タスクには `X-DashScope-Async: enable` が必要です。

---

## 5. レスポンス例

**送信時**：

```json
{
  "id": "video_task_001",
  "task_id": "video_task_001",
  "status": "pending"
}
```

**完了時**：

```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/wan_video.mp4" }]
}
```

非同期ポーリングでは HTTP 200 でも `"status": "failed"` が返る場合があります。詳細は [ゲートウェイの主なエラーコードとトラブルシューティング]({{error_codes_href}}) をご参照ください。
