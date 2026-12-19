# Volcengine Ark（火山方舟）ネイティブ API ガイド

クライアントがすでに Volcengine Ark のリクエストパスを使用している場合は、Base URL を本プラットフォームに向け、本プラットフォームの API キーを使用するだけで済みます。ペイロードを OpenAI 形式に書き換える必要はありません。

### 1. ネイティブチャット・レスポンス (Chat & Responses)
* **チャットエンドポイント**: `/api/v3/chat/completions`
* **ネイティブレスポンスエンドポイント**: `/api/v3/responses`
* **リクエストメソッド**: `POST`

Volcengine Ark の Request Payload に対応しています。パラメータ仕様は [Volcengine Ark 公式ドキュメント](https://www.volcengine.com/docs/82379/1298454) をご参照ください。[チャット・レスポンス API](https://www.volcengine.com/docs/82379/1298454)

### 2. ネイティブ画像生成 API (Image Generations)
* **エンドポイント**: `/api/v3/images/generations`
* **リクエストメソッド**: `POST`

高速版の `doubao-seedream-5-0-flash-260915` または高精細版の `doubao-seedream-5-0-pro-260628` を推奨します（いずれも単一画像の高精度生成、レイヤー分解 `layer_decomposition`、アルファチャンネル `background` に対応）。**注意：Flash と Pro はいずれも単一画像のみ対応であり、グループ生成および `sequential_image_generation` には非対応です（設定するとエラーになるため禁止）**。グループ生成が必要な場合は `doubao-seedream-5-0-260128` をご使用ください。各シーンの Body は「doubao-seedream 画像生成」記事をご参照ください。[画像生成 API](https://www.volcengine.com/docs/82379/1541523)

### 3. ネイティブ動画生成タスク (Video Studio)
* **タスク送信**: `/api/v3/contents/generations/tasks` (`POST`)
* **タスクステータス照会**: `/api/v3/contents/generations/tasks/{task_id}` (`GET`)
* **タスクのキャンセル/削除**: `/api/v3/contents/generations/tasks/{task_id}` (`DELETE`)
* **タスク履歴一覧**: `/api/v3/contents/generations/tasks` (`GET`)

`doubao-seedance-2-5` を推奨します。`content` の `role` には `first_frame` / `last_frame` / `reference_image` / `reference_video` / `reference_audio` を指定します。[動画生成 API](https://www.volcengine.com/docs/82379/1520757)

2.5：時間は `4`–`30` または `-1`、マルチモーダル種別には `omni_reference_task_type`（`auto`/`edit`/`extend`）を指定、`output_format` は `mp4`/`mov`。編集では `ratio=adaptive` かつ `duration=-1` が必須、先頭フレーム/延長では `ratio=adaptive` が必須です。各シーンの Body は「Seedance 動画生成」を、2.0 などの旧モデルは同記事の末尾をご参照ください。

```json
{
  "model": "doubao-seedance-2-5",
  "content": [
    {"type": "text", "text": "参照画像のキャラクターが雨上がりの通りを歩いている"},
    {"type": "image_url", "image_url": {"url": "https://example.com/ref.png"}, "role": "reference_image"}
  ],
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```

### 4. 音声合成・オーディオ生成 (TTS & Audio)
* **音声生成 1.5（同期）**: `/api/v3/contents/generations` (`POST`) — `doubao-seed-audio-1-5-261128`（Bearer）；テキスト生成、音声/画像/動画参照、ステム分離（`separate_audio`）、30言語吹替（`dubbing_video`）；`usage.duration_ms` で4段階/分課金（失敗無料）。
* **音声合成 3.0（JSONL ストリーム）**: `/api/v3/text-to-speech/{voice_id}/streaming` (`POST`) — `doubao-seed-tts-3.0`（`X-Api-Key` / Bearer）；パスで 3.0 話者指定、`instructions`/字幕対応、文字課金（漢字=2、他=1）。
* **音声合成 2.0（SSE / Chunked）**: `/api/v3/tts/unidirectional/sse` · `/api/v3/tts/unidirectional` (`POST`) — `X-Api-Key` 認証、`X-Api-Resource-Id` または `model` 指定、Base64 JSON フレーム返却。
* **音声生成 1.0（同期）**: `/api/v3/tts/create` (`POST`) — `seed-audio-1.0`（`X-Api-Key` / Bearer）；`references` の話者/音声は `text_prompt` で `@音频1`–`@音频3` 参照必須、画像と音声は排他、`original_duration` 秒課金。

> [!TIP]
> バイナリ音声直取得は `/v1/audio/speech`；詳細な `curl` 例・パラメータ表・`@音频N` ルールは **[Doubao 音声合成・オーディオ]({{doc:volc-audio}})** を参照。

### 5. マルチモーダル埋め込み API (Multimodal Embeddings)
* **エンドポイント**: `/api/v3/embeddings/multimodal` (`POST`)

Volcengine Ark ネイティブの Request Payload に完全対応しており、テキスト・画像マルチモーダルの特徴ベクトル抽出をサポートします。ゲートウェイはマルチモーダルのトークン内訳（テキストトークンと画像トークン）に対して高精度な個別課金を行います。

### 6. ネイティブ 3D 生成タスク (3D Generation)
* **送信 / 照会 / キャンセル**：ネイティブエンドポイント `/api/v3/contents/generations/tasks`（`POST`）および `/api/v3/contents/generations/tasks/{task_id}`（`GET`/`DELETE`）がモデル種別に応じて自動振り分け；OpenAI 互換エントリは `/v1/3d/generations` および `/v1/3d/generations/{task_id}` です。
* **対応モデル**：`doubao-seed3d-2-0-260328`（単一画像→3D）、`hyper3d-gen2-260112`（テキスト・画像→3D）、`hitem3d-2-0-251223`（画像・マルチビュー→3D）。
* **主なパラメータ**：`file_format`（`glb` / `obj` / `usd` / `usdz`）、`subdivision_level`（`low` / `medium` / `high`）、`seed`、`callback_url`；成果物は `content.file_url` に返却され、`usage.completion_tokens` に基づき課金されます。

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "content": [
    {"type": "image_url", "image_url": {"url": "https://example.com/object.png"}}
  ],
  "subdivision_level": "medium",
  "file_format": "glb"
}
```

> [!TIP]
> OpenAI 互換仕様は **[3D 生成 (3D)]({{doc:3d}})**、Seed3D / Hyper3D / Hitem3D の実例と詳細パラメータは **[Volcengine 3D 生成]({{doc:volc-3d}})** をご参照ください。
