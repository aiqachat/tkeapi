# Seedream 画像生成

OpenAI 互換: `POST /v1/images/generations`。ネイティブパス: `/api/v3/images/generations`。[Seedream 5.5 公式ドキュメント](https://docs.volcengine.com/docs/ark/seedream-5-5?lang=zh) · [Image Generation API](https://www.volcengine.com/docs/82379/1541523)

> [!IMPORTANT]
> **モデル間の主な違い**:
> * **Seedream 5.5 (`doubao-seedream-5-5-261028`)**【最新フラッグシップ】：**マルチターン編集の一貫性**、テキスト／マルチ参照画像からの**ネイティブ RGBA 透過画像生成**（最大 10 枚、入力透過不要）、**高精細レイヤー分解**（ベース 1 枚 + 最大 **99** レイヤー、`layer_decomposition_options.max_images` 指定可）、**リッチテキスト OCR**（`text_recognition: true`）を大幅強化。デフォルトは `output_format: "png"`、`background: "auto"`。**グループ生成（`n > 1`）・Web 検索・ストリーミング非対応**。
> * **Seedream 5.0 Flash (`doubao-seedream-5-0-flash-260915`)**【高速】 / **5.0 Pro (`doubao-seedream-5-0-pro-260628`)**：単一画像、インタラクティブ編集、レイヤー分解（ベース 1 + 最大 16 レイヤー）、透過背景（透過 PNG 1 枚の img2img のみ）に対応。デフォルトは `output_format: "jpeg"`、`background: "opaque"`。**グループ生成・OCR・Web 検索・ストリーミング非対応**。
> * **Seedream 5.0 Lite (`doubao-seedream-5-0-260128`) / 4.5 (`doubao-seedream-4-5-251128`)**【グループ生成】：**グループ生成（`n: 2~15`）**、Web 検索（5.0 Lite のみ）、ストリーミングに対応。レイヤー分解・透過背景・OCR・インタラクティブ編集は非対応。

---

## 1. リクエスト例 (POST)

* **パス**: `https://{{domain}}/v1/images/generations`
* **認証**: `Authorization: Bearer sk-your_token`

### A. テキストから単一画像生成（Seedream 5.5 / 5.0 Flash 推奨）

`n` は `1` または省略してください。最新フラッグシップは 5.5、高速・コスパ重視は 5.0 Flash が最適です。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "赤い唐装を着て赤い提灯の下で新年を祝う柴犬、温かみのあるイラスト風",
    "size": "2K",
    "watermark": false
  }'
```

### B. グループ画像生成（5.0 Lite / 4.5 のみ対応）

OpenAI 標準の `n`（2–15）を指定すると、ゲートウェイが自動的に `sequential_image_generation: "auto"` と `sequential_image_generation_options: {"max_images": n}` へ変換します。**5.5 / 5.0 Flash / 5.0 Pro はグループ生成非対応です**。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-0-260128",
    "prompt": "不思議な森を探検する子猫の4コマ漫画、癒やし系イラスト",
    "size": "2K",
    "n": 4,
    "watermark": false
  }'
```

### C. 画像から画像 / マルチ参照・マルチターン一貫編集

5.5 / 5.0 Flash / 5.0 Pro は 1–10 枚の参照画像（単一出力、`<bbox>x1 y1 x2 y2</bbox>` 座標編集対応）、5.0 Lite / 4.5 は 1–14 枚に対応します。**Seedream 5.5 は連続マルチターン編集の一貫性を強化**：前ターンの出力 URL を `image` に渡し、RGB 画像 + `background: "opaque"` の利用が推奨されます。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "人物にヴィンテージ風の丸型サングラスをかけさせる。顔立ち・髪型・服装・背景・構図は変更しない",
    "image": [
      "https://example.com/assets/portrait_round1.png"
    ],
    "size": "2K",
    "output_format": "png",
    "background": "opaque",
    "watermark": false
  }'
```

### D. ネイティブ RGBA 透過背景画像（`background: "transparent"`）

* **Seedream 5.5**：**テキストからの直接 RGBA 生成**および**最大 10 枚の通常参照画像からの RGBA 生成**（入力の透過不要）に対応。ステッカー・アイコン・商品素材に最適。
* **Seedream 5.0 Flash / Pro**：透過 PNG 1 枚の img2img のみ対応。
* `background: "transparent"` 指定時は `output_format` を必ず **`png`** にしてください（`jpeg` はエラーになります）。

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "透明アクリルスタンド、クリスマステーマのコラージュ風、周囲に細い白枠、透過背景",
    "size": "2K",
    "output_format": "png",
    "background": "transparent",
    "watermark": false
  }'
```

### E. 高精細レイヤー分解 & リッチテキスト OCR（`layer_decomposition`）

* **Seedream 5.5**：1 枚の入力画像から**ベース画像 1 枚（`z_index=0`）+ 最大 99 枚の透過 PNG レイヤー**を出力。`layer_decomposition_options.max_images`（`2–100`、デフォルト `30`）で上限と粒度を制御し、`text_recognition: true` で整形テキストレイヤーのリッチテキスト OCR（テキスト・行座標・スタイル）を取得可能。
* **Seedream 5.0 Flash / Pro**：ベース 1 + 最大 16 レイヤーまで。`layer_decomposition_options` と OCR は非対応。
* 注意：レイヤー分解時は **`background` を渡さないでください**（エラーになります）。`output_format` はベース画像のみに適用され、各レイヤーは常に透過 PNG 出力、デフォルト `size` は `auto` です。

```json
{
  "model": "doubao-seedream-5-5-261028",
  "prompt": "ポスターのタイトル文字・メインイラスト・装飾要素をそれぞれ独立レイヤーに分解し、ベース画像を自然に補完する",
  "image": "https://example.com/poster.png",
  "layer_decomposition": true,
  "layer_decomposition_options": {
    "max_images": 30,
    "text_recognition": true
  },
  "size": "auto",
  "output_format": "png",
  "watermark": false
}
```

---

## 2. パラメータ一覧

| パラメータ | 型 | 必須 | デフォルト | 説明・制約 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | string | **必須** | - | `doubao-seedream-5-5-261028`（最新）、`doubao-seedream-5-0-flash-260915`（高速）、`doubao-seedream-5-0-pro-260628`（5.0 Pro）、`doubao-seedream-5-0-260128`（グループ/検索） |
| `prompt` | string | 条件付 | - | プロンプトまたは編集指示（多言語対応；レイヤー分解時は空欄可） |
| `image` / `image_urls` | string / array | 任意 | - | 参照画像 URL または小文字 Base64（`data:image/png;base64,...`）。5.5 / 5.0 Flash / Pro 生成は 1–10 枚（≤30 MB、アスペクト比 `[1/16, 16]`、総画素 `[196, 6000×6000]`）；レイヤー分解は `png/jpeg` 1 枚（総画素 `[512×512, 6000×6000]`）；Lite/4.5 は 1–14 枚 |
| `size` / `resolution` | string | 任意 | `"2K"`（分解 `"auto"`） | 併用不可：①プリセット：5.5 / 5.0 Flash / Pro 生成は `1K`/`1.5K`/`2K`（分解は `auto` も可）；Lite は `2K`/`3K`/`4K`。②ピクセル `WxH`（生成のみ、例 `"2880x1440"`）：総画素 `[1280×720, 2048×2048×1.1025]`（`921600`–`4624220`）、アスペクト比 `[1/16, 16]` |
| `n` | integer | 任意 | `1` | 生成枚数（1–15）。`n > 1` は公式グループ設定へ自動変換。**5.0 Lite / 4.5 のみ `n > 1` 対応；5.5 / 5.0 Flash / Pro は `n=1` のみ** |
| `sequential_image_generation` | string | 任意 | `"disabled"` | グループ生成スイッチ：`"auto"` / `"disabled"`（Lite / 4.5 のみ；5.5 / 5.0 Flash / Pro 禁止） |
| `sequential_image_generation_options` | object | 任意 | - | グループ詳細設定（例 `{"max_images": 4}`；Lite / 4.5 のみ） |
| `layer_decomposition` | boolean | 任意 | `false` | `true` レイヤー分解有効 / `false` 通常生成（5.5: ベース 1 + ≤99 レイヤー；5.0 Flash/Pro: ≤16 レイヤー） |
| `layer_decomposition_options` | object | 任意 | - | **Seedream 5.5 専用**。`max_images`（integer `[2, 100]`、デフォルト `30`、ベース含む）；`text_recognition`（boolean：`true` 有効 / `false` 無効（リッチテキスト OCR）、デフォルト `false`） |
| `background` | string | 任意 | 5.5:`"auto"`<br>5.0:`"opaque"` | 背景透過：`auto`（5.5 自動判定）/ `transparent`（RGBA）/ `opaque`（RGB）。**画像生成専用**（レイヤー分解で指定するとエラー）；`transparent` は `output_format: "png"` 必須 |
| `output_format` | string | 任意 | 5.5:`"png"`<br>5.0:`"jpeg"` | 出力形式：`png` / `jpeg`（レイヤー分解時はベース画像のみ適用、レイヤーは透過 PNG 固定） |
| `response_format` | string | 任意 | `"url"` | 返却形式：`url`（24 時間有効） / `b64_json` |
| `watermark` | boolean | 任意 | `true` | `true` 右下に「AI 生成」透かし付与 / `false` 透かしなし |
| `web_search` | boolean | 任意 | `false` | `true` 有効 / `false` 無効（Web 検索。**5.0 Lite のみ**；5.5 / 5.0 Flash / Pro 非対応） |
| `stream` | boolean | 任意 | `false` | `true` ストリーミング出力 / `false` 一括返却（5.0 Lite / 4.5 のみ；5.5 / 5.0 Flash / Pro 非対応） |
| `seed` | integer | 任意 | - | 乱数シード整数（未指定でランダム、同値で再現可） |

---

## 3. レスポンス & リッチテキスト OCR

* **通常生成**: `data[].url`（24 時間有効）または `data[].b64_json` を返却します。
* **レイヤー分解**: `z_index` 昇順配列（`z_index=0` が補完ベース画像、残りが `bounding_box` の `absolute` 絶対座標と `normalized` `[0, 1000]` 正規化座標を持つ透過 PNG レイヤー）。
* **リッチテキスト OCR（Seedream 5.5 専用）**: `layer_decomposition: true` かつ `text_recognition: true` の場合、**整形テキストレイヤー**に `data[].text_recognition` が付与されます（ベース・非テキスト・装飾/手書き文字は対象外）：
  * `text`：レイヤー全体のプレーンテキスト（`\n` 区切り）；
  * `lines[]`：行単位の `bounding_box` とスタイル付き `runs[]`；
  * `runs[].style`：8 種の視覚属性（`similar_font_family`、`foreground_color` `#RRGGBB`、`bold`、`italic`、`underline`、`strikethrough`、`shadow`、`translucent`）。

```json
{
  "size": "1166x899",
  "z_index": 6,
  "bounding_box": {
    "absolute": [1142, 528, 1474, 784],
    "normalized": [643, 529, 830, 786]
  },
  "text_recognition": {
    "text": "Presented By :\nAnna Katrina Marchesi",
    "lines": [
      {
        "bounding_box": {
          "absolute": [1196, 629, 1358, 658],
          "normalized": [673, 630, 765, 659]
        },
        "runs": [
          {
            "text": "Presented By :",
            "style": {
              "similar_font_family": "Helvetica Neue",
              "foreground_color": "#193366",
              "bold": true,
              "italic": false,
              "underline": false,
              "strikethrough": false,
              "shadow": false,
              "translucent": false
            }
          }
        ]
      }
    ]
  },
  "background": "transparent"
}
```

---

## 4. モデル機能比較表

| 機能 | Seedream 5.5 (最新) | Seedream 5.0 Flash (高速) | Seedream 5.0 Pro | Seedream 5.0 Lite | Seedream 4.5 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Model ID** | `doubao-seedream-5-5-261028` | `doubao-seedream-5-0-flash-260915` | `doubao-seedream-5-0-pro-260628` | `doubao-seedream-5-0-260128` | `doubao-seedream-4-5-251128` |
| **特徴** | **連続編集 / 文生RGBA / 99層+OCR** | 超高速・高コスパ | 商用高精細 | グループ生成 / Web 検索 | 定番安定版 |
| **単一画像生成** | ✅ 対応 | ✅ 対応 | ✅ 対応 | ✅ 対応 | ✅ 対応 |
| **グループ生成 (`n > 1`)** | ❌ **非対応 (n=1)** | ❌ **非対応 (n=1)** | ❌ **非対応 (n=1)** | ✅ **最大 15 枚** | ✅ 最大 15 枚 |
| **参照画像上限** | 1–10 枚 | 1–10 枚 | 1–10 枚 | 1–14 枚 | 1–14 枚 |
| **ネイティブ RGBA（文生）** | ✅ **対応** | ❌ 非対応 | ❌ 非対応 | ❌ 非対応 | ❌ 非対応 |
| **ネイティブ RGBA（図生）** | ✅ **≤10 枚（透過不要）** | ⚠️ 透過 PNG 1 枚のみ | ⚠️ 透過 PNG 1 枚のみ | ❌ 非対応 | ❌ 非対応 |
| **レイヤー分解** | ✅ **ベース 1 + ≤99 層** | ✅ ベース 1 + ≤16 層 | ✅ ベース 1 + ≤16 層 | ❌ 非対応 | ❌ 非対応 |
| **最大枚数指定 (`max_images`)** | ✅ **2–100（既定 30）** | ❌ 非対応 | ❌ 非対応 | ❌ 非対応 | ❌ 非対応 |
| **リッチテキスト OCR** | ✅ **整形文字レイヤー** | ❌ 非対応 | ❌ 非対応 | ❌ 非対応 | ❌ 非対応 |
| **インタラクティブ編集** | ✅ 対応 | ✅ 対応 | ✅ 対応 | ❌ 非対応 | ❌ 非対応 |
| **Web 検索 (`web_search`)** | ❌ 非対応 | ❌ 非対応 | ❌ 非対応 | ✅ **対応** | ❌ 非対応 |
| **ストリーミング (`stream`)** | ❌ 非対応 | ❌ 非対応 | ❌ 非対応 | ✅ 対応 | ✅ 対応 |
| **解像度** | `1K`/`1.5K`/`2K`（分解 `auto`）または WxH | `1K`/`1.5K`/`2K`（分解 `auto`）または WxH | `1K`/`1.5K`/`2K`（分解 `auto`）または WxH | `2K`/`3K`/`4K` | `2K`/`4K` |
| **既定形式 / 既定背景** | `png` / `auto` | `jpeg` / `opaque` | `jpeg` / `opaque` | `jpeg` / — | `jpeg` / — |
