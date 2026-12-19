# GPT 画像生成

本ガイドの呼び出し例は **OpenAI Images 公式仕様** に準拠しています。エンドポイントおよびパラメータは OpenAI 公式仕様と **100% 完全互換** であり、OpenAI 公式 SDK（Python / Node.js `openai` ライブラリなど）やネイティブパラメータをそのまま使用して呼び出せるほか、プラットフォームが提供する拡張機能（Web 画像 URL の直接指定、複数画像参照配列など）を活用して既存のビジネスロジックを変更せずに迅速に連携することも可能です。

公式ドキュメント参照：[画像生成 API (Generate)](https://developers.openai.com/api/reference/resources/images/methods/generate?site_locale=en)、[画像編集 API (Edit)](https://developers.openai.com/api/reference/resources/images/methods/edit?site_locale=en)。

---

## 1. 基本エンドポイント (Endpoint)

* **テキストから画像生成 (Generations)**: `POST https://{{domain}}/v1/images/generations`
* **画像編集と部分再描画 (Edits)**: `POST https://{{domain}}/v1/images/edits`
* **認証方式**: `Authorization: Bearer sk-your_token`
* **リクエスト形式**: `application/json`（推奨、Web 画像 URL の直接指定に対応）または `multipart/form-data`（公式バイナリファイルアップロード）

---

## 2. 推奨モデル一覧 (Models)

| モデル ID | 特徴と位置づけ | 推奨利用シーン |
| :--- | :--- | :--- |
| `gpt-image-2.5-flare` | **推奨主力モデル**。最速・最適コストでありながら繊細な画質と極めて高い指示追従性を実現 | 本番環境での標準ファーストチョイス。高並列生成、日常の挿絵、インタラクティブアプリに最適 |
| `gpt-image-2.5-sunburst` | **フラッグシップ高精細モデル**。超大容量の計算資源により、極限のディテールと複雑な構図表現力が最高峰に到達 | 商業ビジュアルデザイン、ポスター印刷、複雑なシーン、ミクロな質感が厳しく求められる用途 |
| `gpt-image-2` | 前世代のクラシックベースモデル。優れた後方互換性を保持 | 既存の従来ワークフローやレガシー業務システムとの互換維持 |

---

## 3. 解像度標準早見表 (Size & Aspect Ratio)

本エンドポイントは公式プリセットのアスペクト比とカスタムサイズに対応しており、開発者はピクセル倍数を手動計算せずに以下の標準解像度をそのまま指定できます：

| 比率タイプ | アスペクト比 | 1K 標準 (デフォルト推奨) | 2K 高画質 | 4K 超高画質 (最高品質) | 主な利用シーン |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **正方形** | `1:1` | `1024x1024` | `2048x2048` | `2880x2880` | アバター、商品メイン画像、正方形デザイン |
| **横向きワイド/動画** | `16:9` | `1280x720` | `2048x1152` | `3840x2160` | PC 壁紙、横向き動画サムネイル、プレゼン資料 |
| **縦向きスマホ/ポスター** | `9:16` | `720x1280` | `1152x2048` | `2160x3840` | スマホ壁紙、ショート動画カバー、縦長ポスター |
| **標準横長画角** | `4:3` | `1024x768` | `2048x1536` | `3264x2448` | タブレット表示、標準的な横型ディスプレイ |
| **標準縦長画角** | `3:4` | `768x1024` | `1536x2048` | `2448x3264` | EC 商品詳細ページ、SNS 縦型画像・ルックブック |
| **一眼レフ横画角** | `3:2` | `1536x1024` | `2048x1360` | `3504x2336` | プロ写真調イラスト、見開きカタログ |
| **一眼レフ縦画角** | `2:3` | `1024x1536` | `1360x2048` | `2336x3504` | ポートレート写真、書籍表紙 |
| **シネマ超ワイド** | `21:9` | `1344x576` | `2016x864` | `3840x1648` | 映画シネマスコープ風バナー、ウルトラワイド壁紙 |
| **自動適応構図** | `auto` | プロンプトの意味に基づきモデルが最適なサイズを自動推論 | - | 汎用フリークリエイティブ |

> [!TIP]
> **カスタム任意解像度の仕様**：任意の `WIDTHxHEIGHT`（例：`1536x864`）を指定可能ですが、以下の条件を満たす必要があります：
> 1. **16 の倍数**：幅と高さはどちらも 16 の整数倍であること；
> 2. **アスペクト比制限**：長辺と短辺の比率が `1:3` 〜 `3:1` の範囲内であること（すなわち `0.33 <= W/H <= 3.0`）；
> 3. **総ピクセル数範囲**：総ピクセル数は `[655,360, 8,294,400]` の範囲内、片辺の最大は `3840` まで対応（`2560x1440` を超える 4K クラスは計算時間がやや長くなります）。

---

## 4. 主要リクエストパラメータ説明

| パラメータ名 | タイプ | 必須 | デフォルト値 | 詳細機能説明と推奨値 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **はい** | - | モデル名。推奨：`gpt-image-2.5-flare`、`gpt-image-2.5-sunburst`（旧版は `gpt-image-2`） |
| `prompt` | `string` | **はい** | - | 画面内容、ビジュアルアートスタイル、構図および環境ディテールの説明（最大約 32,000 文字） |
| `size` | `string` | いいえ | `auto` | 出力解像度。上表のプリセット（例：`1024x1024`、`3840x2160`）または条件を満たすカスタムサイズを指定可能 |
| `quality` | `string` | いいえ | `auto` | **画質ランク段階**：<br>• `auto`: スマート自動適応（デフォルト）；<br>• `low`: 低コスト・高速でコンセプトスケッチや高速検証に最適；<br>• `medium`: バランスの取れた日常利用向け；<br>• `high`: 本番推奨ランク。豊かで自然なディテール；<br>• `xhigh` / `max`: **GPT-Image-2.5 専用の最高画質**。光影の質感、微細な毛髪や複雑素材の圧倒的リアリティを実現し商業印刷に最適。 |
| `background` | `string` | いいえ | `auto` | **背景透過制御**：<br>• `auto`: 自動判定（デフォルト）；<br>• `transparent`: **透過背景画像を生成**（切り抜き不要）、**`output_format="png"` または `"webp"` の指定が必須**；<br>• `opaque`: 不透明な実体シーン背景を強制。 |
| `output_format` | `string` | いいえ | `png` | **画像エンコード形式**：`png`（可逆/透過対応）、`webp`（高圧縮/透過対応）、`jpeg`（標準非可逆/透過非対応） |
| `output_compression` | `integer` | いいえ | `100` | **画像圧縮率**：`0` ~ `100`、`webp` または `jpeg` でのみ有効。数値が小さいほどファイルサイズが軽量になります |
| `moderation` | `string` | いいえ | `auto` | **コンテンツモデレーションポリシー**：`auto`（標準の公式安全フィルタ）または `low`（特定の芸術創作や医学的人体構造での誤遮断を減らす緩和フィルタ） |
| `n` | `integer` | いいえ | `1` | 1 回のリクエストで生成する画像枚数（`1` ~ `10`） |
| `response_format` | `string` | いいえ | `url` | **返却形式**：`url`（ゲートウェイホスト型画像リンク）または `b64_json`（Base64 エンコードデータ）。ゲートウェイが上流へ転送時に自動適応し、指定された形式で画像 URL または Base64 を返却します |
| `image` | `file / string / array` | いいえ | - | **`/v1/images/edits` 専用**：編集元画像および参照画像。**単一または複数画像に対応**（最大 16 枚）：<br>• **単一画像**：単一の画像 URL 文字列または単一の Form-Data ファイルを指定；<br>• **複数画像**：画像 URL 配列（例：`["https://...", "https://..."]`）または複数の `-F "image=@file1" -F "image=@file2"` を指定；<br>• 互換エイリアス：`images` または `image_urls` 配列も受け付けます。 |
| `mask` | `file / string` | いいえ | - | **`/v1/images/edits` 専用**：編集マスク。アルファ透過チャンネルを含む PNG 画像である必要があり、透過領域（Alpha=0）が部分再描画の対象領域となります |

---

## 5. テキストから画像生成の実践シナリオ (Text-to-Image)

### A. 定番クイックスタート（最小構成の呼び出し）

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "火星の赤い地表に立つミニマリストスタイルの宇宙飛行士、背景には壮大な宇宙空間と天の川",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. 4K 超高画質壁紙クラス生成 (16:9 + 最高 max 画質)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-sunburst",
    "prompt": "雨夜の未来サイバーパンク大都市、濡れた路面に反射するネオンの光、摩天楼の間を行き交う飛行船、超高解像度の極致ディテール",
    "size": "3840x2160",
    "quality": "max",
    "output_format": "png",
    "n": 1
  }'
```

### C. 切り抜き不要の完全透過背景画像 (Transparent Background)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "立体感のあるすりガラス風フォルダアイコン、ミニマルでモダンなデザイン、クリーンなエッジ、完全透過背景、影やノイズなし",
    "size": "1024x1024",
    "background": "transparent",
    "output_format": "png"
  }'
```

---

## 6. 画像編集と部分再描画の全機能 (Image Edits)

JSON での Web 画像直接指定（ファイルダウンロード不要）と公式 Form-Data ファイル直接アップロードの両方に対応しています。

### A. 単一 / 複数画像 JSON 編集（画像 URL を直接指定、最大 16 枚）

単一画像の場合は URL 文字列を 1 つ、複数画像の場合は URL 配列を渡すことで複数画像の融合やスタイル転送を実現します：

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": [
      "https://example.com/assets/character.png",
      "https://example.com/assets/cyberpunk_style.png"
    ],
    "prompt": "人物の主な特徴と顔立ちをそのまま維持し、2枚目の画像の未来サイバーパンクスタイルと衣装へ自然に融合させる",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. 部分マスク塗りつぶし再描画 (Mask Inpainting)

`mask` で透過マスク画像を指定すると、透過チャンネル（Alpha=0）の領域が再描画・置換の対象になります：

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/my_avatar.png",
    "mask": "https://example.com/assets/mask_face.png",
    "prompt": "マスクで塗りつぶされた顔周辺にクールなアビエーターミラーサングラスを装着し、リアルな光影を維持する",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### C. 公式 Form-Data（ローカルバイナリファイルの直接アップロード）

単一の `-F "image=@file.png"` または複数の `-F "image=@file1.png" -F "image=@file2.png"` による直接アップロードに対応しています：

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/my_avatar.png" \
  -F "mask=@/path/to/mask_face.png" \
  -F "prompt=マスクで塗りつぶされた領域にクールなサングラスを追加し、リアルな光影を維持する" \
  -F "size=1024x1024" \
  -F "quality=high" \
  -F "n=1"
```

---

## 7. レスポンス例 (200 OK)

### デフォルト URL 返却形式：
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_astronaut_gptimage25.png"
    }
  ]
}
```

### Base64 返却形式（リクエストに `"response_format": "b64_json"` を指定した場合）：
```json
{
  "created": 1719441600,
  "data": [
    {
      "b64_json": "iVBORw0KGgoAAAANSUhEUgAABAAAAAQACAIAAAD..."
    }
  ]
}
```
