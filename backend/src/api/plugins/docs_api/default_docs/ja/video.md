# 動画生成 API

OpenAI 互換の非同期動画生成エンドポイント `/v1/video/generations` です。多くの動画モデルは非同期処理となっており、まず**タスクを送信**し、その後**結果をポーリング**して取得します。

### 1. 動画生成タスクの送信
* **パス**: `/v1/video/generations`
* **リクエストメソッド**: `POST`

#### 主要パラメータの説明
| パラメータ名 | タイプ | 必須 | 説明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | はい | 動画生成モデル名。例：`doubao-seedance-2-5`、`kling-v3-omni`、`happywan-prime`、`pixverse-v7-jm`、`wan3.0-video` (Alibaba Bailian) |
| `prompt` | `string` | はい | 動画の動き（モーション）や映像を描写するプロンプトテキスト |
| `negative_prompt` | `string` | いいえ | ネガティブプロンプト。映像に含めたくない要素を除外するために使用します |
| `images` / `image_urls` | `array` | いいえ | 参照画像オブジェクト/URL の配列（`image_urls` と `images` は完全に同じ動作をします）。HTTP URL または Base64 に対応。1 枚は通常先頭フレーム、2 枚は先頭・最終フレーム指定、3 枚以上は複数画像参照として使用されます（Kling/Volcengine など） |
| `videos` | `array` | いいえ | 参照動画 URL の配列。動画から動画生成（Video-to-Video）やモーション制御に使用します（Kling Omni 動画参照 / Bytefor 動画参照など） |
| `audios` | `array` | いいえ | 参照音声 URL の配列。BGM や参照音声の指定に使用します（Volcengine Ark / Bytefor など） |
| `files` | `array` | いいえ | 参照ファイル URL（Wan など。デフォルトの role は `file`） |
| `links` | `array` | いいえ | 参照 Web ページ URL（Wan など。デフォルトの role は `link`） |
| `resolution` | `string` | いいえ | 解像度レベル：`480p` / `720p` / `1080p` / `2k` / `4k`（プロバイダー仕様に自動変換） |
| `ratio` | `string` | いいえ | アスペクト比：`16:9` / `9:16` / `1:1` / `4:3` / `3:4` / `21:9` / `adaptive`（自動適応。Seedance 2.5 の先頭フレーム/編集/延長は `adaptive` 必須） |
| `duration` | `integer` | いいえ | 動画長（整数秒、例：`5`、`10`。Seedance 2.5 は `4`–`30` または `-1` 自動、2.0 は `4`–`15` または `-1`） |
| `generate_audio` | `boolean` | いいえ | `true` 音声・効果音生成 / `false` ミュート（未指定時はモデル既定） |
| `watermark` | `boolean` | いいえ | `true` 透かしあり / `false` 透かしなし（デフォルト `false`；Volcengine/Bailian/Kling/MiniMax 等で有効） |
| `web_search` | `boolean` | いいえ | `true` 有効 / `false` 無効（Web 検索。デフォルト `false`；Volcengine 等で有効） |
| `seed` | `integer` | いいえ | 乱数シード整数（例：`12345`、同値で再現可能；`-1` または未指定でランダム） |

> Alibaba Wan 動画（`wan3.0-video`）および `files`/`links` は **「Wan 動画生成」**、最新の **[HappyWan]({{doc:happywan-video}})**（`happywan` / `happywan-prime`）は **「HappyWan 動画生成」**、**[PixVerse V7]({{doc:pixverse-video}})**（`pixverse-v7-jm`）は **「PixVerse 動画生成」** をご参照ください。

#### タスク送信例
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedance-2-5-260628",
    "prompt": "クラシックなヨーロッパ風の重厚な扉を押し開くと、目の前に雲海に浮かぶ幻想的な城が広がる、空撮視点、4Kレベルの精密なディテール",
    "resolution": "1080p",
    "duration": 5
  }'
```

#### 送信レスポンス (Task ID の取得)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

### 2. タスク結果のポーリング取得
* **パス**: `/v1/video/generations/{task_id}` または `/v1/tasks/{task_id}`
* **リクエストメソッド**: `GET`

#### 照会レスポンス例 (生成成功)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```

### 3. 動画タスクのキャンセル
* **パス**: `/v1/video/generations/{task_id}` または `/v1/tasks/{task_id}`
* **リクエストメソッド**: `DELETE`
* **説明**: 未完了のタスクをキャンセルします。本サイトの ComfyUI では、ノードが確実に停止し動画がまだ出力されていないことが確認された場合にのみ事前凍結枠が返還されます。すでに生成が成功している場合はキャンセルに失敗し、通常通り課金されます。Volcengine Ark の場合はネイティブの `DELETE /api/v3/contents/generations/tasks/{task_id}` を使用してください

```bash
curl -X DELETE https://{{domain}}/v1/video/generations/video_task_abc123xyz789 \
  -H "Authorization: Bearer sk-your_token"
```

### 4. マルチモーダル画像（images）における画像タイプ指定の説明
「画像から動画生成」や「複数画像参照動画生成」を行う際、ゲートウェイは柔軟性の高い OpenAI 互換マルチモーダルインターフェースを提供します。`images`（または `image_urls`）パラメータから 1 枚または複数枚の画像を入力でき、動画生成における各画像のロール（先頭フレーム、最終フレーム、参照画像など）を以下の 2 通りの方法で指定できます：

#### ① 枚数によるスマート自動推論モード（シンプルモード）
**画像 URL 文字列のみのリスト**を渡した場合、ゲートウェイは渡された画像枚数に基づいて画像の役割を自動的に推論します：
* **画像を 1 枚のみ渡した場合**：システムが自動的に**動画の先頭フレーム（First Frame / Start Frame）**として認識します。
* **画像をちょうど 2 枚渡した場合**：1 枚目を**動画の先頭フレーム**、2 枚目を**動画の最終フレーム（Last Frame / End Frame）**として自動的に認識します。
* **画像を 3 枚以上渡した場合**：すべて自動的に**複数画像参照用の参照画像（Reference Image）**として認識します。

*呼び出し例：*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "1枚目の画像から2枚目の古風な情景へと滑らかにトランジションする",
  "images": [
    "https://example.com/first_frame.png",
    "https://example.com/last_frame.png"
  ]
}
```

#### ② ロールの明示的宣言モード（詳細モード）
各画像のロールを細かく制御したい場合や、画像を 1 枚だけ渡す際にそれを最終フレームまたは参照画像として指定したい場合は、配列の各要素を **`role`（または `type`）フィールド付きオブジェクト** として記述します：
* **先頭フレーム指定**：`"role": "first_frame"` または `"role": "first"`
* **中間フレーム指定**：`"role": "middle_frame"`（複数キーフレーム生成モード。例：Kling 4.0）
* **最終フレーム指定**：`"role": "last_frame"`、`"role": "last"` または `"role": "tail"`（`"last_frame"` を推奨）
* **参照画像指定**：`"role": "refer_image"` または `"role": "reference_image"`

*呼び出し例：*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "走るハスキー犬",
  "images": [
    {
      "url": "https://example.com/dog_reference.png",
      "role": "reference_image"
    }
  ]
}
```
上記のロール指定ルールに従って渡してください。