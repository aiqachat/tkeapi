# 模型与定价（高级接口API）

使用 **账户权限密钥** 只读查询当前账户可用的模型清单、计费单价、站点/定时折扣、用户等级折扣与单模型专属折扣，以及模型价格/折扣变动历史。

> [!IMPORTANT]
> - **Base URL**：`https://{{domain}}/api/open/v1`
> - **鉴权请求头（三选一）**：`Authorization: Bearer <your_account_key>`、`X-Account-Api-Key: <your_account_key>` 或 `X-Api-Key: <your_account_key>`
> - **模型标识约定**：每个模型的跨接口唯一标识为 `mid`（如 `308750`），对外调用标识为 `model_id`（如 `gpt-4o`）；若配置了单模型专属折扣且触及最低折扣限制，`user_model_discount_limited` 为 `true`

---

### 1. 获取可用模型列表与定价折扣

获取当前账户可用的模型清单，包含计费单价（`billing`）、站点活动/分时折扣、用户等级折扣、单模型专属折扣与最终生效折扣，支持按关键词、分类过滤及内联返回近期调价记录。

* **路径**：`GET /api/open/v1/models`
* **查询参数 (Query)**：

| 参数名 | 类型 | 默认值 | 说明 |
| :--- | :--- | :--- | :--- |
| `keyword` | `string` | 无 | 按 `model_id`、`mid`、`display_name` 或 `original_id` 模糊过滤 |
| `category` | `string` | 全部 | 按模型分类过滤，同时支持英文别名（`chat`、`image`、`video`、`audio`、`embedding`、`rerank`）与站点分类名（如 `聊天`、`图片`、`视频`、`音频`、`向量`、`排序`） |
| `include_price_history` | `integer` | `0` | 传 `1` 时为每个模型附带近期调价记录数组 `price_history` |
| `history_limit` | `integer` | `10` | 当 `include_price_history=1` 时每个模型最多返回的变动条数（范围 `1..50`） |

* **调用示例 (Curl)**：

```bash
curl -s "https://{{domain}}/api/open/v1/models?keyword=gpt&include_price_history=1&history_limit=5" \
  -H "Authorization: Bearer <your_account_key>"
```

* **响应示例**：

```json
{
  "data": [
    {
      "mid": "308750",
      "model_id": "gpt-4o",
      "original_id": "gpt-4o-2024-11-20",
      "display_name": "GPT-4o",
      "category": "聊天",
      "provider": "OpenAI",
      "api_provider": "OpenAI",
      "pre_deduction": 1.0,
      "logo": "",
      "description": "",
      "feature_attributes": "",
      "forward_rules": [
        {
          "eid": "openai_chat",
          "name": "OpenAI Chat"
        }
      ],
      "billing_invalid": false,
      "billing": {
        "pid": "73412",
        "name": "GPT-4o",
        "billing_type": "tokens",
        "billing_rule": "token_tiered",
        "prompt_rate": 2.5,
        "completion_rate": 10.0,
        "cached_rate": 1.25,
        "claude_cache_creation_rate": 0.0,
        "claude_cache_read_rate": 0.0,
        "fixed_rate": 0.0,
        "duration_rate": 0.0,
        "pricing_tiers": null,
        "extended_config": {}
      },
      "discounts": {
        "global_discount_enabled": 1,
        "global_discount": 0.85,
        "base_global_discount": null,
        "discount_schedule": null,
        "effective_discount_schedule": "",
        "resolution_discounts": null,
        "user_level_discount": 0.9,
        "user_model_discount": 0.7,
        "user_model_discount_limited": false,
        "user_model_resolution_discounts": null,
        "user_model_discount_end_at": null,
        "effective_discount": 0.7,
        "regular_effective_discount": 0.7,
        "peak_effective_discount": 0.7,
        "site_timezone": "Asia/Shanghai"
      },
      "price_history": [
        {
          "mid": "308750",
          "model_key": "gpt-4o",
          "original_id": "gpt-4o-2024-11-20",
          "model_name": "GPT-4o",
          "provider_name": "OpenAI",
          "type_name": "chat",
          "change_type": "discount",
          "previous_discount": 1.0,
          "current_discount": 0.85,
          "created_at": "2026-11-12 12:00:00 (UTC+8)"
        }
      ]
    }
  ],
  "total": 1
}
```

* **返回字段说明**：

| 字段名 | 类型 | 说明 |
| :--- | :--- | :--- |
| `data` | `array` | 可用模型对象列表 |
| `mid` / `model_id` | `string` | 模型唯一标识（`mid`，用于跨接口关联）与对外调用模型标识（`model_id`） |
| `display_name` / `category` / `provider` | `string` | 模型展示名、分类与厂商名称 |
| `api_provider` / `forward_rules` | `string` / `array` | 接口协议供应商及模型支持的协议类型列表（含 `eid` 与 `name`） |
| `pre_deduction` | `number` | 单次请求预扣基准金额 |
| `billing` | `object` | 计费规则详情，含 `pid`、`name`、`billing_type`、`billing_rule`、输入/输出/缓存/固定/时长单价与阶梯配置 |
| `discounts.global_discount_enabled` / `discounts.global_discount` | `integer` / `number` | 站点折扣开关（`1`/`0`）及当前生效的站点折扣系数（如 `0.85` 表示 8.5 折） |
| `discounts.base_global_discount` | `number \| null` | 命中分时折扣计划（`discount_schedule`）时，分时生效前的基础站点折扣 |
| `discounts.user_level_discount` | `number` | 当前账户所属用户等级的基础折扣系数 |
| `discounts.user_model_discount` | `number \| null` | 当前账户对该模型的专属折扣（未配置时为 `null`） |
| `discounts.user_model_discount_limited` | `boolean` | 为 `true` 时表示该专属折扣已触及最低折扣限制 |
| `discounts.effective_discount` | `number` | 当前实际生效的折扣系数 |
| `discounts.effective_discount_schedule` | `string` | 当前账号生效的分时段/限时折扣计划 JSON 字符串（无活动时为空串） |
| `discounts.user_model_resolution_discounts` / `discounts.user_model_discount_end_at` | `object \| null` / `string \| null` | 单模型按分辨率专属折扣映射与到期时间（未配置时为 `null`） |
| `discounts.regular_effective_discount` / `discounts.peak_effective_discount` | `number` | 常规时段与全周期峰值实际生效折扣 |
| `discounts.site_timezone` | `string` | 站点运营时区标识（如 `Asia/Shanghai`），用于解释分时段与限时活动时间 |
| `price_history` | `array` | 近期调价记录（仅 `include_price_history=1` 时返回） |
| `total` | `integer` | 返回的模型总数 |

---

### 2. 查询模型价格与折扣变动历史（批量 / 筛选）

按模型标识或变更类型查询当前账户可用模型的定价与折扣变更记录（响应结构同第 3 节）。

* **路径**：`GET /api/open/v1/models/price-history`
* **查询参数 (Query)**：

| 参数名 | 类型 | 默认值 | 说明 |
| :--- | :--- | :--- | :--- |
| `mid` | `string` | 无 | 按单个模型唯一标识 `mid` 筛选（如 `308750`） |
| `mids` | `string` | 无 | 按逗号分隔的多个模型 `mid` 批量筛选（如 `308750,308751`），优先级高于 `mid` 与 `model_id` |
| `model_id` | `string` | 无 | 按模型对外调用标识 `model_id`（如 `gpt-4o`）、`original_id` 或显示名过滤 |
| `change_type` | `string` | `all` | 变更类型筛选：`price`、`discount` 或 `all`（全部） |
| `limit` | `integer` | `50` | 返回最大条数（范围 `1..200`，按时间倒序） |

* **调用示例 (Curl)**：

```bash
curl -s "https://{{domain}}/api/open/v1/models/price-history?mid=308750&limit=20" \
  -H "Authorization: Bearer <your_account_key>"
```

---

### 3. 查询单个模型的价格变动历史

按模型唯一标识 `mid` 快速查询指定模型的历史价格/折扣变更明细。

* **路径**：`GET /api/open/v1/models/{mid}/price-history`
* **路径参数**：`mid` — 模型唯一标识（如 `308750`，对应 `GET /api/open/v1/models` 返回的 `mid`）
* **查询参数 (Query)**：

| 参数名 | 类型 | 默认值 | 说明 |
| :--- | :--- | :--- | :--- |
| `change_type` | `string` | `all` | 变更类型筛选：`price`、`discount` 或 `all`（全部） |
| `limit` | `integer` | `50` | 返回最大条数（范围 `1..200`，按时间倒序） |

* **调用示例 (Curl)**：

```bash
curl -s "https://{{domain}}/api/open/v1/models/308750/price-history?limit=10" \
  -H "Authorization: Bearer <your_account_key>"
```

* **响应示例**：

```json
{
  "items": [
    {
      "mid": "308750",
      "model_key": "gpt-4o",
      "original_id": "gpt-4o-2024-11-20",
      "model_name": "GPT-4o",
      "provider_name": "OpenAI",
      "type_name": "chat",
      "change_type": "discount",
      "previous_discount": 1.0,
      "current_discount": 0.85,
      "created_at": "2026-11-12 12:00:00 (UTC+8)"
    }
  ],
  "total": 1
}
```

* **返回字段说明**：

| 字段名 | 类型 | 说明 |
| :--- | :--- | :--- |
| `items` | `array` | 调价与折扣变更记录列表 |
| `items[].mid` / `items[].model_key` | `string` | 模型唯一标识与对外调用标识 |
| `items[].original_id` / `items[].model_name` | `string` | 模型原始标识与展示名称 |
| `items[].provider_name` / `items[].type_name` | `string` | 供应商名称与模型分类 |
| `items[].change_type` | `string` | 变更类型（`price` 定价变更 / `discount` 折扣变更） |
| `items[].previous_discount` / `items[].current_discount` | `number` | 变更前与变更后的折扣系数（折扣变更时返回） |
| `items[].created_at` | `string` | 变更生效时间（按站点运营时区格式化） |
| `total` | `integer` | 返回记录总数 |
