# Volcengine 3D 生成

OpenAI 互換：`POST /v1/3d/generations`、ネイティブ経路：`POST /api/v3/contents/generations/tasks`。[3D 生成 API](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## 機能概要

| 機能項目 | Seed3D | Hyper3D (影眸) | Hitem3D (数美) |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **テキストから 3D** | ✗（単一画像のみ） | ✓（英語 Prompt のみ） | ✗（画像入力必須） |
| **単一画像から 3D** | ✓ | ✓ | ✓ |
| **複数画像 / 多視点から 3D** | ✗ | ✓ | ✓ |
| **出力ファイル形式** | `glb`（既定）/ `obj` / `usd` / `usdz` | `glb`（既定）/ `obj` / `fbx` / `usdz` 等 | `1=obj`（既定）/ `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **課金方式** | `usage.completion_tokens`（失敗/待機キャンセル返金） | 同左 | 同左 |

## 呼び出しシナリオとリクエスト例

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D 単一画像から 3D（`doubao-seed3d-2-0-260328`）
> **ヒント**：単一画像入力のみ対応し、テキストのみや複数画像には非対応です。

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. Hyper3D テキスト / 画像から 3D（`hyper3d-gen2-260112`）
> **ヒント**：英語 Prompt のみ対応（`images` 追加で単一/複数画像にも対応）；OpenAI 互換経路ではトップレベルにそのまま指定できます。

```json
{
  "model": "hyper3d-gen2-260112",
  "prompt": "A futuristic cybernetic robotic cat figurine, studio lighting",
  "material": "PBR",
  "mesh_mode": "Quad",
  "subdivision_level": "high",
  "file_format": "glb",
  "bbox_condition": [100, 100, 100],
  "hd_texture": true,
  "seed": 42
}
```

### C. Hitem3D 多視点から 3D（`hitem3d-2-0-251223`）
> **ヒント**：単一画像・多視点に対応；OpenAI 互換経路ではトップレベルで指定でき、`"glb"` 等の形式文字列も自動で整数コード `1..5` に変換されます。

```json
{
  "model": "hitem3d-2-0-251223",
  "images": [
    "https://example.com/front.png",
    "https://example.com/side.png",
    "https://example.com/back.png"
  ],
  "resolution": "1536",
  "face": 2000000,
  "request_type": 3,
  "file_format": "glb"
}
```

### D. Volcengine ネイティブパススルー（`/api/v3/contents/generations/tasks`）
```bash
curl -X POST https://{{domain}}/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed3d-2-0-260328",
    "content": [
      { "type": "image_url", "image_url": { "url": "https://example.com/object.png" } }
    ],
    "file_format": "glb",
    "subdivision_level": "medium"
  }'
```
* **照会**：`GET /api/v3/contents/generations/tasks/{task_id}` · **キャンセル**：`DELETE /api/v3/contents/generations/tasks/{task_id}` · **一覧**：`GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## ポーリングとレスポンス例

### OpenAI 互換レスポンス（`GET /v1/3d/generations/{id}`）
```json
{
  "id": "cgt-20260401000000-abcde",
  "object": "3d.generation",
  "status": "completed",
  "created": 1775000000,
  "data": [{ "url": "https://example.com/output/model.zip" }],
  "usage": { "prompt_tokens": 0, "completion_tokens": 12000, "total_tokens": 12000 }
}
```

### Volcengine ネイティブレスポンス（`GET /api/v3/contents/generations/tasks/{id}`）
```json
{
  "id": "cgt-20260401000000-abcde",
  "model": "doubao-seed3d-2-0-260328",
  "status": "succeeded",
  "content": { "file_url": "https://example.com/output/model.zip" },
  "usage": { "completion_tokens": 12000, "total_tokens": 12000 },
  "created_at": 1775000000,
  "updated_at": 1775000180
}
```
> 成果物リンクには有効期限があるため完了後は速やかに保存してください（オブジェクトストレージ永続化が有効な場合は恒久 URL へ自動置換されます）。

## 完全パラメータ辞書

| パラメータ | タイプ | 対象 | 説明 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 共通 | 必須、モデル ID（カスタムエイリアスや Ark `ep-xxx` 対応） |
| `prompt` | `string` | Hyper3D | 英語プロンプト |
| `images` / `image_urls` | `array` | 共通 | 参照画像 URL または Base64 配列（Seed3D は 1 枚まで、Hyper3D/Hitem3D は複数可） |
| `file_format` | `string \| integer` | 共通 | Seed3D：`glb`(既定)/`obj`/`usd`/`usdz`；Hyper3D：`glb`(既定)等（`fileformat`/`ff` 可）；Hitem3D：`1=obj`(既定)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz`（文字列自動変換） |
| `subdivision_level` | `string` | Seed3D / Hyper3D | 分割レベル：`low` / `medium`(既定) / `high`（Hyper3D は `subdivisionlevel`/`sl` 可） |
| `seed` | `integer` | Hyper3D | 乱数シード |
| `material` | `string` | Hyper3D | マテリアル種別、既定 `"PBR"`（`Shaded` / `All` 等） |
| `mesh_mode` | `string` | Hyper3D | メッシュ構造、既定 `"Quad"`（`Raw` 等） |
| `quality_override` | `number` | Hyper3D | カスタムポリゴン数上限 |
| `addons` | `string` | Hyper3D | テクスチャ強化オプション（例：`"HighPack"`） |
| `use_original_alpha` | `boolean` | Hyper3D | 透過 / アルファ保持、既定 `false` |
| `bbox_condition` | `integer[]` | Hyper3D | バウンディングボックス制約（例：`[100, 100, 100]`） |
| `TAPose` | `boolean` | Hyper3D | 標準 A/T ポーズ リギング、既定 `false` |
| `hd_texture` | `boolean` | Hyper3D | 高精細 (HD) テクスチャ、既定 `false` |
| `resolution` | `string` | Hitem3D | 解像度レベル、既定 `"1536"`（`"512"`/`"1024"`/`"1536"`/`"1536pro"` 等） |
| `face` | `integer` | Hitem3D | 目標面数（例：`2000000`） |
| `request_type` | `integer` | Hitem3D | 生成リクエスト種別、既定 `3` |
| `multi_images_bit` | `string` | Hitem3D | 多視点方位ビットマスク |
| `callback_url` | `string` | 共通 | 非同期完了 Webhook URL（パブリック HTTPS 必須） |
| `content` | `array` | ネイティブ | ネイティブ `/api/v3/contents/generations/tasks` マルチモーダル配列 |

> OpenAI 互換経路ではトップレベルへそのまま指定できます。ネイティブ経路では公式仕様に従い Hyper3D / Hitem3D 制御オプションを `--<flag> <val>` 形式で `content.text` へ記述してください。
