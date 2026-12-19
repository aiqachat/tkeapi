# Midjourney 画像生成

OpenAI 互換：`POST /v1/images/generations`。[Midjourney 公式パラメータ一覧](https://docs.midjourney.com/hc/en-us/articles/32859204029709-Parameter-List)

> [!IMPORTANT]
> **連携前に必ずお読みください**：
> * **モデル名の置き換え**：ドキュメント内の `MJ-v7`、`MJ-v8.1`、`MJ-v8.2` は**あくまでサンプル名**です。実際の呼び出し時は、プラットフォームの「モデルマーケット / 利用可能モデル一覧」に記載されている実際のモデル ID に置き換えてください。
> * **4 枚固定生成**：1 回のリクエストにつき、2×2 グリッドの候補画像 URL が **4 枚**（`data` 配列）固定で生成・返却されます。1 回あたりの生成枚数をカスタマイズすることはできません。
> * **Prompt によるパラメータ指定**：任意のピクセル解像度を直接指定することはできません。アスペクト比（`--ar`）、画質（`--q`）、スタイル/被写体参照（`--sref` / `--oref`）などのパラメータは、すべて `prompt` テキスト末尾のフラグで制御します。

---

## 1. 画像生成の呼び出し例 (POST)

* **リクエストパス**: `https://{{domain}}/v1/images/generations`
* **リクエストヘッダー**: `Authorization: Bearer sk-your_token`、`Content-Type: application/json`

### ① テキストから画像生成
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MJ-v7",
    "prompt": "Futuristic cyberpunk city at night, neon lights, flying drones, rainy street --ar 16:9 --q 2"
  }'
```

### ② 画像から画像生成（単一画像参照）
1 回のリクエストにつき 1 枚のベース参照画像（JPEG/PNG/WEBP、≤10MB）に対応しており、`image` フィールドで指定し、`--iw 0-3`（デフォルト `1`）で参照画像の重みを調整できます：
```json
{
  "model": "MJ-v7",
  "image": "https://example.com/reference.png",
  "prompt": "サンプルプロンプト --ar 16:9 --iw 1.5"
}
```

### ③ 複数画像参照（被写体 / 構図 / 色彩）
複数の画像 URL を `prompt` の先頭に直接配置（スペース区切り）し、`--iw` と組み合わせて参照画像が出力に与える影響度を制御します：
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/1.png https://example.com/2.png 踊る二人 --ar 16:9 --q 2 --iw 1.5"
}
```

### ④ 複数のスタイル参照画像（`--sref`）
複数画像の全体的なスタイル（色調、筆致、カメラワーク感、質感など）を継承したい場合に適しています。複数の URL はスペースで区切り、`--sw`（`0`–`1000`、デフォルト `100`）でスタイル参照の強度を制御します：
```json
{
  "model": "MJ-v8.1",
  "prompt": "A luxury electric SUV driving through a futuristic smart city, cinematic advertising photography --ar 16:9 --q 2 --sref https://example.com/style_car_ad_01.jpg https://example.com/style_neon_city_02.jpg https://example.com/style_lighting_03.jpg --sw 300"
}
```

### ⑤ キャラクター / オブジェクト一貫性参照（`--oref`、`MJ-v7` 専用）
人物、IP キャラクター、物体、乗り物などの一貫性を維持する場合に適しています。`--oref` は参照画像 URL **1 枚のみ**に対応し、`--ow`（`1`–`1000`、デフォルト `100`）で一致強度を制御します。`MJ-v7` のみ対応しており、`MJ-v8.1` / `MJ-v8.2` では `--cref`・`--oref` とも非対応です（また `MJ-v7` の `--oref` は `--q 4` と併用不可）：
```json
{
  "model": "MJ-v7",
  "prompt": "A young female sci-fi explorer standing in a desert alien planet, wearing a white futuristic spacesuit, cinematic lighting, ultra detailed --ar 9:16 --q 2 --oref https://example.com/character_front.jpg --ow 100"
}
```

### ⑥ コンテンツ参照画像＋スタイル参照画像の組み合わせ
`prompt` 先頭の画像 URL は**コンテンツ/被写体参照**（`--iw` で強度制御）、`--sref` 以降の画像 URL は**スタイル参照**（`--sw` で強度制御）として機能します：
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/product_reference_01.jpg https://example.com/product_reference_02.jpg A premium wireless headphone floating above a reflective black surface, commercial product photography, dramatic studio lighting --ar 1:1 --q 2 --iw 1.3 --sref https://example.com/style_luxury_ad_01.jpg https://example.com/style_black_gold_02.jpg --sw 250"
}
```

### ⑦ オムニ参照＋スタイル参照画像の組み合わせ（`--oref` + `--sref`、`MJ-v7` 専用）
ショートドラマの登場人物、バーチャルヒューマン、アニメキャラクター、ブランドアンバサダーなどの一貫した画像生成に適しています。`--oref`（単一の被写体/キャラクター参照画像 + `--ow`）と `--sref`（複数のスタイル参照画像 + `--sw`）を組み合わせて使用できます（`MJ-v7` のみ対応）：
```json
{
  "model": "MJ-v7",
  "prompt": "A handsome young male fantasy warrior walking through a burning battlefield, heroic pose, detailed armor, cinematic composition --ar 16:9 --q 2 --oref https://example.com/hero_face_01.jpg --ow 100 --sref https://example.com/style_epic_fantasy_01.jpg https://example.com/style_movie_color_02.jpg --sw 200"
}
```

---

## 2. パラメータと機能の説明

### 2.1 リクエストボディのフィールド
| パラメータ | タイプ | 必須 | 説明 |
| :--- | :--- | :---: | :--- |
| `model` | `string` | **はい** | プラットフォームのモデル ID（例：`MJ-v7`、`MJ-v8.1`、`MJ-v8.2`。プラットフォーム上の実際のモデル一覧に準拠してください） |
| `prompt` | `string` | **はい** | プロンプトおよび公式パラメータのサフィックス（例：`--ar 16:9 --q 2`） |
| `image` | `string / array` | いいえ | 単一画像参照用の画像 URL または Base64（複数画像参照、`--sref`、`--oref`（`MJ-v7` 専用）の場合は `prompt` 内に直接 URL を記述してください） |

### 2.2 標準アスペクト比（`--ar`）と解像度ルール
`--ar W:H`（既約整数比）で画面比率を制御します（小数の非標準比率は非対応で、入力された場合は自動的に近似値へ補正されます。ネイティブ解像度は最大約 104 万ピクセル）：
* `1:1`（デフォルト正方形、アバター/アイコン）：`1024×1024`（アップスケール後 `2048×2048`）
* `16:9`（横長壁紙/動画用）：`1456×816` / `1024×576`（アップスケール後 `2048×1152`）
* `9:16`（スマホ縦画面/縦型SNS用）：`816×1456` / `576×1024`（アップスケール後 `1152×2048`）
* `3:2`（横長写真）：`1344×896` / `1024×682`（アップスケール後 `2048×1364`）
* `2:3`（縦長ポスター）：`682×1024`（アップスケール後 `1364×2048`）
* `4:3`：`1232×928`、`4:5`（標準縦長）：`819×1024`（アップスケール後 `1638×2048`）、`21:9`（ウルトラワイド）：`1024×432`（アップスケール後 `2048×864`）

### 2.3 Prompt パラメータ バージョン別対応表
| パラメータ | 説明 | `MJ-v7` | `MJ-v8.1` | `MJ-v8.2` |
| :--- | :--- | :---: | :---: | :---: |
| `--ar` | 画面アスペクト比（例：`--ar 16:9`） | ✅ | ✅ | ✅ |
| `--q` / `--quality` | レンダリング品質レベル | ✅ (`1,2,4`) | ✅ (`1,4`) | ✅ (`1,2,3,4`) |
| `--raw` / `--style raw` | Raw モード（MJ デフォルトの自動補正を抑制） | ✅ | ✅ | ✅ |
| `--hd` | ネイティブ 2K 高精細レンダリング | ❌ | ✅ | ✅ |
| `--chaos` / `--c` | 出力結果のランダム性・多様性 (`0`–`100`) | ✅ | ✅ | ✅ |
| `--seed` | 画像再現用のランダムシード値 | ✅ | ✅ | ✅ |
| `--stylize` / `--s` | スタイライズ強度 (`0`–`1000`、デフォルト `250`) | ✅ | ✅ | ✅ |
| `--iw` | 参照画像の重み（デフォルト `1`） | ✅ (`0`–`3`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) |
| `--no` | 除外する要素 | ✅ | ✅ | ✅ |
| `--sref` | スタイル参照画像（`--sw 0-1000` と併用、デフォルト `100`） | ✅ | ✅ | ✅ |
| `--oref` | オムニ参照（オブジェクト / 人物の一貫性維持；`--ow 1-1000`・デフォルト `100`・単一画像・`MJ-v7` 専用） | ✅ | ❌ | ❌ |
| `--cref` | キャラクター参照（廃止済み、V6/Niji 6 の旧パラメータ；V7 は `--oref` を使用、V8.1/V8.2 は Edit Model に移行） | ❌ | ❌ | ❌ |
| `--stop` | レンダリングの途中停止 | ✅ | ❌ | ❌ |
| `--tile` | シームレスなタイルパターン生成 | ✅ | ✅ | ✅ |
| `--exp` | ダイナミックトーン強化 | ✅ | ✅ | ✅ |
| `--weird` | シュール・奇抜度 (`0`–`3000`) | ✅ | ✅ | ✅ |
| `--draft` | ドラフトモード | ✅ | ✅ (ルールが異なる) | ✅ |
| `::` | 複数プロンプトのセグメント別重み付け | ✅ | ❌ | ❌ |

---

## 3. レスポンス例 (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/mj_1.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_2.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_3.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_4.png", "size": "1456x816" }
  ]
}
```
