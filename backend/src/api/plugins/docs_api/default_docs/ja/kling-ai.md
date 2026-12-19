# Kling AI ネイティブプロトコル説明

Kling 公式ネイティブプロトコルパスです。本プラットフォームの API キーでそのまま呼び出せます。[画像生成 API](https://klingai.com/document-api/apiReference/model/OmniImage) | [動画生成 API](https://klingai.com/document-api/apiReference/model/OmniVideo)

### 1. 動画モデルエンドポイント (公式ネイティブ)
* **テキストから動画**: `/text-to-video/{model_id}` (`POST`)
* **画像から動画**: `/image-to-video/{model_id}` (`POST`)
* **Omni 動画参照生成**: `/omni-video/{model_id}` (`POST`)
* **下書きから本番動画**: `/draft-to-video/{model_id}` (`POST`)
* **タスクステータス照会**: `/tasks?task_ids={task_id}` (`GET`)

*注：照会エンドポイントは URL クエリパラメータ `task_ids` による単一または一括でのタスクステータス照会に対応しています。*

### 2. Kling 4.5 (`kling-4.5`) ネイティブ例
テキスト生成・先頭／先頭・末尾フレーム・下書きから本番変換に対応（本番 `1080p`、`480p` は `draft` 不要で下書き生成、`4`–`45`秒、比率 `21:9`/`16:9`/`4:3`/`1:1`/`3:4`/`9:16`；参照画像・動画・音声は非対応）。OpenAI 用法は [Kling 動画生成]({{doc:kling-video}}) を参照。

* **テキストから動画** (`POST /text-to-video/kling-4.5`、`resolution: "480p"` で下書き出力)：
```bash
curl -X POST https://{{domain}}/text-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "prompt": "海辺の夕日、カメラがゆっくり寄るシネマティックな映像",
    "settings": { "duration": 5, "resolution": "1080p", "aspect_ratio": "16:9" }
  }'
```

* **画像から動画 / 先頭・末尾フレーム** (`POST /image-to-video/kling-4.5`、`prompt` は `contents` 内に記述、`aspect_ratio` 不可)：
```bash
curl -X POST https://{{domain}}/image-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      { "type": "prompt", "text": "柔らかな光の中、人物が自然に庭園へ歩み入る" },
      { "type": "first_frame", "url": "https://example.com/first.png" },
      { "type": "last_frame", "url": "https://example.com/last.png" }
    ],
    "settings": { "duration": 5, "resolution": "1080p" }
  }'
```

* **下書きから本番動画** (`POST /draft-to-video/kling-4.5`、`draft_id` は 480p `/tasks` の `data[0].outputs[0].id` またはタスク `id` を指定)：
```bash
curl -X POST https://{{domain}}/draft-to-video/kling-4.5 \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "draft_id": "189000000000000001",
    "settings": { "resolution": "1080p" }
  }'
```

* **タスク照会** (`GET /tasks?task_ids={task_id}`、公式形式 `code: 0`・`data[0].outputs[]`・`usage.output_duration` を返却)：
```bash
curl -X GET "https://{{domain}}/tasks?task_ids=189000000000000001" \
  -H "Authorization: Bearer sk-your_token_here"
```

### 3. 画像モデルエンドポイント
* **標準テキスト/画像から画像**: `/v1/images/generations` (`POST`)
* **複数画像から画像**: `/v1/images/multi-image2image` (`POST`)
* **Omni 画像生成**: `/v1/images/omni-image` (`POST`)
* **タスクステータス照会**: `/v1/images/{endpoint}/{task_id}` (`GET`)

### 4. Kling 公式ドキュメント参照
詳細なリクエストペイロード構造（`camera_control` カメラワーク制御、`aspect_ratio` 比率制御、先頭/末尾フレーム画像など）については公式標準をご参照ください。公式ドキュメントへはこちらから移動できます：
* [Kling 4.5 テキストから動画 公式仕様](https://klingai.com/document-api/api/video/4-5-preview/text-to-video)
* [Kling 4.5 画像から動画 公式仕様](https://klingai.com/document-api/api/video/4-5-preview/image-to-video)
* [Kling 4.5 下書きから本番 公式仕様](https://klingai.com/document-api/api/video/4-5-preview/draft-to-video)
* [Kling OmniVideo 公式仕様](https://klingai.com/document-api/apiReference/model/OmniVideo)
* [Kling OmniImage 公式仕様](https://klingai.com/document-api/apiReference/model/OmniImage)