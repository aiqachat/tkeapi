# Vidu 動画生成

Vidu のフラッグシップ動画モデル `viduq4-preview` は、高画質な**画像から動画生成（先頭フレーム駆動）および複数被写体・音声参照による動画生成（reference2video）**に特化しています。

本プラットフォームは 2 通りの接続方式に完全対応しています：
* **OpenAI 互換プロトコル**：送信 `POST /v1/video/generations`、照会 `GET /v1/video/generations/{task_id}`。
* **Vidu 公式ネイティブプロトコル**：送信 `POST /ent/v2/img2video`・`POST /ent/v2/reference2video`、照会 `GET /ent/v2/tasks/{id}/creations`。

> [!NOTE]
> **モデル機能の対応範囲について**：
> `viduq4-preview` は高品質な画像から動画生成および被写体参照生成に特化しており、**テキストのみからの動画生成（text2video）および先頭・最終フレーム動画生成（start-end2video）には対応していません**。
> * リクエスト送信時には `images` に少なくとも 1 枚の参照画像を指定する必要があります。
> * テキストのみからの動画生成や先頭・最終フレーム指定生成を利用したい場合は、対応機能を備えた Vidu モデル（`viduq2` など）を選択し、対応するエンドポイント（`POST /ent/v2/text2video` または `POST /ent/v2/start-end2video`）を呼び出してください。

---

## 1. 動画生成タスク送信コード例 (POST)

* **HTTP Method**: `POST`
* **認証ヘッダー**: `Authorization: Bearer sk-your_token_here`
* **Content-Type**: `application/json`

### A. 基本の画像から動画生成 (先頭フレーム画像駆動)
動画の先頭フレームとして画像を 1 枚渡すと、プロンプトの指示に従って自然でリアルな動きとカメラワークが生成されます。

**OpenAI 互換エンドポイントの呼び出し：**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "画面の中の少女が振り返って微笑み、そよ風が髪をなびかせ、木陰が揺れる、映画のような光と影の質感、リアルで自然な動き",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5,
    "generate_audio": true
  }'
```

**Vidu 公式ネイティブエンドポイントの呼び出し：**
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "画面の中の少女が振り返って微笑み、そよ風が髪をなびかせ、木陰が揺れる、映画のような光と影の質感、リアルで自然な動き",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "duration": 5,
    "audio": true
  }'
```

### B. 複数被写体参照による動画生成と音声入力 (reference2video)
1 枚以上の被写体/キャラクター参照画像を渡し、さらに `audios`（OpenAI 互換）または `sounds`（Vidu ネイティブ）で参照音声 URL を渡すことで、動画の動きや効果音・雰囲気をガイドできます。

**OpenAI 互換エンドポイントの呼び出し：**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "画像1の主人公の姿を参照し、古風な竹林の中で剣を舞う、正確で流麗な動き、BGMのリズムに合わせる",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "audios": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p"
  }'
```

**Vidu 公式ネイティブエンドポイントの呼び出し：**
```bash
curl -X POST https://{{domain}}/ent/v2/reference2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "画像1の主人公の姿を参照し、古風な竹林の中で剣を舞う、正確で流麗な動き、BGMのリズムに合わせる",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "sounds": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p",
    "off_peak": true
  }'
```

---

## 2. ポーリングによるタスク結果取得 (GET)

* **公式ネイティブ照会エンドポイント**: `/ent/v2/tasks/{id}/creations`
* **OpenAI 互換照会エンドポイント**: `/v1/video/generations/{task_id}` または `/v1/tasks/{task_id}`

### 呼び出し例
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. 完全パラメータ辞書

| OpenAI 互換パラメータ名 | Vidu 公式ネイティブパラメータ名 | 型 | 必須 | デフォルト値 | 説明・制限事項 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `string` | **はい** | - | 動画生成モデル名。`viduq4-preview` などを指定します。 |
| `images` / `image_urls` | `images` | `array` | **はい** | - | 参照画像 URL 配列。先頭フレーム画像（`img2video` では 1 枚）または被写体参照画像（`reference2video` では 1〜複数枚）を指定します。（注：`viduq4-preview` は先頭・最終フレーム非対応） |
| `prompt` | `prompt` | `string` | いいえ | - | 画面の動きやカメラワークを描写するテキスト。 |
| `audios` | `sounds` | `array` | いいえ | - | 参照音声 URL 配列（`reference2video` 専用機能）。 |
| `resolution` | `resolution` | `string` | いいえ | `"540p"` | 動画解像度。`"540p"`、`"720p"`、`"1080p"` から選択可能。 |
| `ratio` | `aspect_ratio` | `string` | いいえ | `"16:9"` | 動画アスペクト比。`"16:9"`、`"9:16"`、`"1:1"` から選択可能。 |
| `duration` | `duration` | `integer` | いいえ | `5` | 生成時間（秒）。3、5、8 などを指定できます。 |
| `generate_audio` | `audio` | `boolean` | いいえ | `false` | `true` 効果音・BGM 生成 / `false` ミュート。 |
| - | `off_peak` | `boolean` | いいえ | `false` | `true` オフピーク生成（低コスト） / `false` 通常優先生成。 |
| `seed` | `seed` | `integer` | いいえ | - | 乱数シード整数（`0` または未指定でランダム、同値で再現可）。 |

---

## 4. レスポンス例 (200 OK)

* **公式ネイティブ タスク送信レスポンス (POST)**：
```json
{
  "task_id": "1250000000-vidu999",
  "type": "img2video",
  "state": "created",
  "model": "viduq4-preview",
  "prompt": "画面の中の少女が振り返って微笑む...",
  "duration": 5,
  "created_at": "2026-10-12T11:24:00.000Z"
}
```

* **公式ネイティブ 照会レスポンス（生成完了）(GET)**：
```json
{
  "id": "1250000000-vidu999",
  "type": "img2video",
  "state": "success",
  "err_code": "",
  "err_msg": "",
  "creations": [
    {
      "id": "1250000000-vidu999_0",
      "url": "https://example.com/output/vidu_video.mp4",
      "cover_url": "https://example.com/output/vidu_cover.jpg"
    }
  ]
}
```
