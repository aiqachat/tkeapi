# MiniMax 動画ネイティブ API ガイド

クライアントがすでに MiniMax 公式の動画リクエストボディを使用している場合は、Base URL を本プラットフォームに変更するだけで、引き続き MiniMax のネイティブパスとフィールドをそのまま利用できます。[動画生成 API](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

### 1. 動画生成タスクの送信
* **パス**: `/v2/video_generation`
* **リクエストメソッド**: `POST`

公式の `content` マルチモーダル配列のほか、`resolution`、`ratio`、`duration`、`callback_url`、`aigc_watermark` などのネイティブフィールドに対応しています。

### 2. タスクステータスの照会
* **パス**: `/v2/query/video_generation/{task_id}`
* **リクエストメソッド**: `GET`

### 3. 互換性に関する説明
* OpenAI SDK をご利用の場合は、引き続き `/v1/video/generations` を使用してください
* MiniMax 公式 SDK やリクエストボディをすでに導入済みの場合は、直接 `/v2/video_generation` を使用してください
* どちらのエンドポイントでも、同一のモデル権限、チャネルルーティング、課金およびログ機能を利用できます