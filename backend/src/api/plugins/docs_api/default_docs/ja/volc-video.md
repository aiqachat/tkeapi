# Seedance 動画生成

OpenAI 互換：`POST /v1/video/generations`。ネイティブパス：`/api/v3/contents/generations/tasks`。[動画生成 API](https://www.volcengine.com/docs/82379/1520757)

## 機能概要

| 機能項目 | サブ項目 | Seedance 2.5 | Seedance 2.0 | Seedance 2.0 fast | Seedance 2.0 mini |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Model ID** | — | `doubao-seedance-2-5-260628` | `doubao-seedance-2-0-260128` | `doubao-seedance-2-0-fast-260128` | `doubao-seedance-2-0-mini-260615` |
| **テキストから動画生成** | — | ✓ | ✓ | ✓ | ✓ |
| **先頭フレームから動画生成** | — | ✓ | ✓ | ✓ | ✓ |
| **先頭・最終フレームから動画生成** | — | ✓ | ✓ | ✓ | ✓ |
| **マルチモーダル参照** | 画像参照 | ✓ | ✓ | ✓ | ✓ |
| **マルチモーダル参照** | 動画参照 | ✓ | ✓ | ✓ | ✓ |
| **マルチモーダル参照** | 音声参照 | ✓ | ✗（画像/動画との併用が必須） | ✗（画像/動画との併用が必須） | ✗（画像/動画との併用が必須） |
| **マルチモーダル参照** | 組み合わせ参照（画像+音声 / 画像+動画 / 動画+音声 / 画像+動画+音声） | ✓ | ✓ | ✓ | ✓ |
| **動画編集** | — | ✓ | ✓ | ✓ | ✓ |
| **動画延長** | — | ✓ | ✓ | ✓ | ✓ |
| **音声付き動画の生成** | — | ✓ | ✓ | ✓ | ✓ |
| **参照素材の上限数** | — | 50（画像 30 枚 + 動画 10 本 + 音声 10 本） | 15（画像 9 枚 + 動画 3 本 + 音声 3 本） | 15（画像 9 枚 + 動画 3 本 + 音声 3 本） | 15（画像 9 枚 + 動画 3 本 + 音声 3 本） |
| **Web 検索ツール** | — | ✓ | ✓ | ✓ | ✓ |
| **ドラフトモード** | — | ✓ | ✗ | ✗ | ✗ |
| **最終フレーム返却** | — | ✓ | ✓ | ✓ | ✓ |
| **出力動画仕様** | 出力解像度 | 480p（8bit 色深度）、720p（8bit 色深度）、1080p（10bit 色深度） | 480p（8bit 色深度）、720p（8bit 色深度）、1080p（8bit 色深度）、4k（10bit 色深度） | 480p（8bit 色深度）、720p（8bit 色深度） | 480p（8bit 色深度）、720p（8bit 色深度） |
| **出力動画仕様** | 出力アスペクト比 | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive | 21:9, 16:9, 4:3, 1:1, 3:4, 9:16, adaptive |
| **出力動画仕様** | 出力時間 | 4~30 秒、-1（有効範囲内でモデルが最適な長さを自動選択） | 4~15 秒、-1（有効範囲内でモデルが最適な長さを自動選択） | 4~15 秒、-1（有効範囲内でモデルが最適な長さを自動選択） | 4~15 秒、-1（有効範囲内でモデルが最適な長さを自動選択） |
| **出力動画仕様** | 出力動画形式 | mp4, mov | mp4 | mp4 | mp4 |
| **オフライン推論** | — | ✗ | ✗ | ✗ | ✗ |

## 利用シーンとリクエスト例

時間は `4`–`30` 秒または `-1`、解像度は `480p`/`720p`/`1080p`、参照素材は最大 50 点（画像 30 + 動画 10 + 音声 10）まで指定可能です。

| シーン | Body | 2.5 の制約 |
| :--- | :--- | :--- |
| テキストから生成 | `prompt` のみ | なし |
| 先頭 / 先頭・最終フレーム | `images`：`first_frame` / `last_frame` | `ratio=adaptive` |
| 参照生成 | `reference_*` + `omni_reference_task_type=auto` | 参照動画は 4–30 秒推奨 |
| 編集 | `reference_video` + `omni_reference_task_type=edit` | `ratio=adaptive`、`duration=-1` |
| 延長 | `reference_video` + `omni_reference_task_type=extend` | `ratio=adaptive`、時間は 4–30 または `-1` |
| ドラフトプレビュー (Draft) | `draft=true` | `480p` のみ対応（省略時は自動設定）、通常の 480p と同額課金、有効期間 7 日間 |
| ドラフトから本編生成 | `draft_task_id` + `resolution` | ドラフトの Prompt と素材を自動継承し、指定した目標解像度で本編動画を生成 |

```http
POST https://{{domain}}/v1/video/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### テキストから動画生成
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "赤いコートを着た子猫が雪の中で舞う雪の結晶を捕まえようとしている、シネマティックなマクロ撮影",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```
`duration` は `30` または `-1`（モデル自動選択）に変更できます。

### 画像から動画生成（先頭フレーム / 先頭・最終フレーム）
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "日の出から雷雨へと場面が移り変わり、少女がカメラに向かってハイチーズと微笑む、周回カメラワーク",
  "images": [
    {"url": "https://example.com/first.png", "role": "first_frame"},
    {"url": "https://example.com/last.png", "role": "last_frame"}
  ],
  "ratio": "adaptive",
  "duration": 5,
  "generate_audio": true
}
```
先頭フレームのみにする場合は `last_frame` の項目を削除してください。URL 文字列のみを 2 つ渡した場合も、先頭/最終フレームとして自動推論されます。

### 参照生成
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "キャラクターは参照画像と一致させ、動きは参照動画に従い、リズムは参照音声に合わせる",
  "images": [{"url": "https://example.com/char.png", "role": "reference_image"}],
  "videos": [{"url": "https://example.com/motion.mp4", "role": "reference_video"}],
  "audios": [{"url": "https://example.com/bgm.mp3", "role": "reference_audio"}],
  "ratio": "16:9",
  "duration": 12,
  "generate_audio": true,
  "omni_reference_task_type": "auto"
}
```
画像のみ、動画のみ、または音声のみの指定も可能です（2.5）。`role` と `type` は同等です。

### 動画編集
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "コートを赤色に変更し、構図とカメラワークはそのまま維持する",
  "videos": [{"url": "https://example.com/edit.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": -1,
  "generate_audio": true,
  "omni_reference_task_type": "edit",
  "output_format": "mov"
}
```

### 動画延長
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "物語を続け、人物がそのまま通りの奥へと歩いていく",
  "videos": [{"url": "https://example.com/clip.mp4", "role": "reference_video"}],
  "ratio": "adaptive",
  "duration": 11,
  "generate_audio": true,
  "omni_reference_task_type": "extend",
  "output_format": "mov"
}
```

### ドラフトプレビューと本編レンダリング（Draft Mode）

Seedance 2.5 は 2 段階のドラフトモードに対応しています。まず低コストで 480p のプレビュー用ドラフトを生成し、内容に納得したあとで高精細な本編動画へ変換できます。

#### ステージ 1：480p プレビュー用ドラフトの生成
```json
{
  "model": "doubao-seedance-2-5",
  "prompt": "赤いコートを着た子猫が雪の中で舞う雪の結晶を捕まえようとしている、シネマティックなマクロ撮影",
  "draft": true
}
```
> **ヒント**：`"draft": true` を設定すると解像度の指定は不要となり、デフォルトで `480p` として送信され、通常の 480p 動画と同額で課金されます。送信成功後にタスク ID が発行され、このドラフトタスク ID は **7 日間** 有効です。

#### ステージ 2：ドラフトをもとに高精細本編動画を生成
```json
{
  "model": "doubao-seedance-2-5",
  "draft_task_id": "cgt-xxxxxxxx",
  "resolution": "1080p"
}
```
> **ヒント**：`draft_task_id`（過去 7 日以内のドラフトタスク ID）と目標解像度（`720p` / `1080p` など）を渡すと、モデルが元のドラフトの Prompt、参照素材、アスペクト比、シード値を自動的に引き継ぐため、同じ入力パラメータを再送する必要はありません。

`omni_reference_task_type`：`auto`（プロンプトから自動判定し、制約違反時は非同期でエラー返却）/ `edit` / `extend`（送信時に事前検証）。プロンプトはタスク種別と一致させる必要があります（編集：変更・置換・追加・削除、延長：延長・継続・続き）。

`output_format`：`mp4`（デフォルト、高い互換性）/ `mov`（編集・延長向け推奨、カラーグレーディングなど後処理用）。

よく使う任意パラメータ：`web_search`、`watermark`、`return_last_frame`、`seed`。公式の `content` 配列がすでに含まれている場合はそのまま丸ごとパススルーされるため、`prompt`/`images` を重ねて指定しないでください。

### レスポンス（OpenAI 互換）

`POST /v1/video/generations` は即座にタスク ID を返却します：

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "pending",
  "created": 1719441600
}
```

`GET /v1/video/generations/{id}` 完了時のレスポンス：

```json
{
  "id": "cgt-xxxxxxxx",
  "object": "video.generation",
  "status": "completed",
  "created": 1719441600,
  "data": [{ "url": "https://example.com/output/seedance.mp4" }],
  "usage": {
    "prompt_tokens": 128,
    "completion_tokens": 256,
    "total_tokens": 384
  }
}
```

生成された動画 URL は `data[0].url` から取得します。`usage` は OpenAI トークン消費量で、アップストリームから返却されない場合は 0 になります。失敗時は `status` が `failed` となり、`error` が付与されます。

## パラメータ詳細一覧

| パラメータ | タイプ | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `model` | string | はい | 推奨：`doubao-seedance-2-5` |
| `prompt` | string | はい | 映像 / 編集 / 延長の内容指示 |
| `images` / `image_urls` | array | いいえ | URL または `{url, role}`：`first_frame` / `last_frame` / `reference_image` |
| `videos` | array | いいえ | `{url, role: "reference_video"}` |
| `audios` | array | いいえ | `{url, role: "reference_audio"}`。2.5 では音声のみの指定も可能 |
| `resolution` | string | いいえ | 2.5：`480p` / `720p` / `1080p` |
| `ratio` | string | いいえ | `21:9` `16:9` `4:3` `1:1` `3:4` `9:16` `adaptive` |
| `duration` | integer | いいえ | 2.5：`4`–`30` または `-1`（モデル自動選択） |
| `omni_reference_task_type` | string | いいえ | マルチモーダルタスク種別：`auto` / `edit` / `extend`。`edit`/`extend` は送信時に検証、`auto` は制約違反時に非同期でエラー返却 |
| `output_format` | string | いいえ | `mp4`（デフォルト）/ `mov`（編集・延長に推奨） |
| `generate_audio` | boolean | いいえ | `true` 音声生成（デフォルト） / `false` ミュート |
| `watermark` | boolean | いいえ | `true` 透かしあり / `false` 透かしなし（デフォルト） |
| `return_last_frame` | boolean | いいえ | `true` 最終フレーム画像 URL を返却 / `false` 返却しない（デフォルト） |
| `web_search` | boolean | いいえ | `true` 有効 / `false` 無効（Web 検索、デフォルト） |
| `seed` | integer | いいえ | 乱数シード整数（`-1` または未指定でランダム） |
| `camera_fixed` | boolean | いいえ | `true` カメラ固定 / `false` 自由カメラワーク（デフォルト） |
| `content` | array | いいえ | 公式マルチモーダル配列（指定された場合はそのままパススルー） |
| `draft` | boolean | いいえ | `true` 480p ドラフトプレビュー / `false` 本編生成（デフォルト） |
| `draft_task_id` | string | いいえ | ドラフトから本編生成時に参照するドラフトタスク ID（7 日間有効） |

`role` と `type` は同等です。

---

## 2.0 以前のバージョン

`doubao-seedance-2-0`（および fast/mini）：上記サンプルの `model` を対応するモデル ID に置き換えてください。長さは `4`–`15` 秒または `-1`、解像度は最大 `4k`（fast/mini を除く）、先頭フレームでは `adaptive` を強制しません。参照素材の上限は 15 点（画像 9 + 動画 3 + 音声 3）で、音声のみの指定は不可です。

```json
{
  "model": "doubao-seedance-2-0",
  "prompt": "赤いコートを着た子猫が雪の中で舞う雪の結晶を捕まえようとしている、シネマティックなマクロ撮影",
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 5,
  "generate_audio": true
}
```
