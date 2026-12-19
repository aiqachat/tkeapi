# 当前令牌日志（基础接口API）

使用 **API 调用令牌（`sk-xxx`）** 分页查询当前令牌自身产生的大模型调用日志、费用与 Token 汇总统计，以及视频/图像等异步任务的执行记录。

> [!IMPORTANT]
> - **Base URL**：`https://{{domain}}`
> - **鉴权请求头**：`Authorization: Bearer sk-your_api_token`（同时兼容 `x-api-key`、`x-goog-api-key`）
> - **分页与限频**：在线翻页最多支持前 `20,000` 条记录；`/v1/logs` 限频 `30 次/分钟`，`/v1/task_logs` 限频 `60 次/分钟`；时间字段统一按 **站点运营时区** 输出

---

### 1. 查询当前令牌调用日志

分页查询当前 `sk-xxx` 令牌产生的大模型请求记录。汇总统计字段（`total_cost`、`success_count`、`total_tokens` 等）仅在首页 `page=1` 计算返回（未传 `start_date` 时默认聚合近 30 个自然日），`page > 1` 时统计字段返回 `0`。

* **路径**：`GET /v1/logs`
* **查询参数 (Query)**：

| 参数名 | 类型 | 默认值 | 说明 |
| :--- | :--- | :--- | :--- |
| `page` | `integer` | `1` | 页码（从 `1` 开始） |
| `per_page` | `integer` | `20` | 每页条数（范围 `1..100`） |
| `model` | `string` | 全部 | 按模型 ID 关键词模糊筛选（如 `gpt-4o`） |
| `status` | `string` | 全部 | 按状态筛选：`success`（成功）、`fail`（失败）、`processing`（处理中） |
| `status_code` | `integer` | 全部 | 按精确 HTTP 状态码筛选（如 `200`、`429`） |
| `action_type` | `string` | 全部 | 按调用类型筛选：`chat`、`image`、`video`、`audio`、`embedding`、`rerank`、`vision`、`other`（亦兼容中文名） |
| `log_id` | `string` | 无 | 按日志唯一标识 `log_id` 精确查询 |
| `task_id` | `string` | 无 | 按异步任务 ID 精确查询 |
| `start_date` | `string` | 无 | 起始时间（站点运营时区 `YYYY-MM-DD` 或 `YYYY-MM-DD HH:mm:ss`） |
| `end_date` | `string` | 无 | 结束时间（站点运营时区 `YYYY-MM-DD` 或 `YYYY-MM-DD HH:mm:ss`） |
| `has_video` | `integer` | 全部 | 按是否包含视频输入筛选（`1` 是，`0` 否） |

* **调用示例 (Curl)**：

```bash
curl -s "https://{{domain}}/v1/logs?page=1&per_page=20&status=success" \
  -H "Authorization: Bearer sk-your_api_token"
```

* **响应示例**：

```json
{
  "data": [
    {
      "log_id": "log_01jdxyz1234567890abcdef",
      "token_kid": "086421",
      "token_name": "生产业务子密钥",
      "model": "gpt-4o",
      "endpoint": "/v1/chat/completions",
      "action_type": "聊天",
      "prompt_tokens": 128,
      "completion_tokens": 256,
      "cached_tokens": 0,
      "cost": 0.0042,
      "pre_deduct_gift": 0.0,
      "latency_ms": 860,
      "status_code": 200,
      "is_stream": 1,
      "is_completed": 1,
      "has_video": 0,
      "created_at": "2026-11-29 21:25:10 (UTC+8)"
    }
  ],
  "total": 1,
  "page": 1,
  "per_page": 20,
  "total_cost": 0.0042,
  "total_system_cost": 0.0042,
  "total_gift_cost": 0.0,
  "success_count": 1,
  "fail_count": 0,
  "total_tokens": 384,
  "total_prompt_tokens": 128,
  "total_completion_tokens": 256
}
```

* **返回字段说明**：

| 字段名 | 类型 | 说明 |
| :--- | :--- | :--- |
| `data` | `array` | 当前页的调用日志记录列表 |
| `data[].log_id` | `string` | 单条调用日志唯一标识 |
| `data[].token_kid` | `string` | 发起请求的令牌编号 `kid` |
| `data[].token_name` | `string` | 发起请求的令牌名称 |
| `data[].model` | `string` | 调用的模型 ID |
| `data[].endpoint` | `string` | 请求路径（如 `/v1/chat/completions`） |
| `data[].action_type` | `string` | 业务类型（如 `聊天`、`图片`、`视频`、`音频`） |
| `data[].prompt_tokens` | `integer` | 输入 Token 数 |
| `data[].completion_tokens` | `integer` | 输出 Token 数 |
| `data[].cached_tokens` | `integer` | 命中缓存的 Token 数 |
| `data[].cost` | `number` | 本次请求结算费用 |
| `data[].pre_deduct_gift` | `number` | 本次请求扣除的赠送金金额 |
| `data[].latency_ms` | `integer` | 请求耗时（毫秒） |
| `data[].status_code` | `integer` | HTTP 状态码（处理中时为 `0`） |
| `data[].is_stream` | `integer` | 是否流式请求（`1` 是，`0` 否） |
| `data[].is_completed` | `integer` | 是否已进入终态（`1` 已完成，`0` 处理中） |
| `data[].has_video` | `integer` | 是否包含视频输入（`1` 是，`0` 否） |
| `data[].created_at` | `string` | 请求创建时间（按站点运营时区格式化） |
| `total` | `integer` | 符合筛选条件的总记录数 |
| `page` / `per_page` | `integer` | 当前页码与每页条数 |
| `total_cost` | `number` | 筛选范围内总消耗费用（仅 `page=1` 返回） |
| `total_system_cost` / `total_gift_cost` | `number` | 现金钱包消耗与赠送金消耗汇总（仅 `page=1` 返回） |
| `success_count` / `fail_count` | `integer` | 成功与失败请求次数汇总（仅 `page=1` 返回） |
| `total_tokens` / `total_prompt_tokens` / `total_completion_tokens` | `integer` | 总计、输入与输出 Token 汇总（仅 `page=1` 返回） |

---

### 2. 查询当前令牌异步任务记录

分页查询当前 `sk-xxx` 令牌发起的视频生成、图像生成等异步任务的执行状态与已完成产物预览地址。单条异步任务的实时轮询与取消请使用对应协议的标准端点（如 `GET /v1/video/generations/{task_id}`、`DELETE /v1/video/generations/{task_id}`）。

* **路径**：`GET /v1/task_logs`
* **查询参数 (Query)**：

| 参数名 | 类型 | 默认值 | 说明 |
| :--- | :--- | :--- | :--- |
| `page` | `integer` | `1` | 页码（从 `1` 开始） |
| `per_page` | `integer` | `20` | 每页条数（范围 `1..100`） |
| `model` | `string` | 全部 | 按模型 ID 关键词模糊筛选 |
| `status` | `string` | 全部 | 按状态筛选：`success`、`fail`、`processing` |
| `action_type` | `string` | 全部 | 按任务类型筛选（如 `image`、`video`、`audio`） |
| `log_id` | `string` | 无 | 按日志唯一标识 `log_id` 精确查询 |
| `task_id` | `string` | 无 | 按异步任务 ID 精确查询 |
| `start_date` | `string` | 无 | 起始时间（站点运营时区 `YYYY-MM-DD` 或 `YYYY-MM-DD HH:mm:ss`） |
| `end_date` | `string` | 无 | 结束时间（站点运营时区 `YYYY-MM-DD` 或 `YYYY-MM-DD HH:mm:ss`） |

* **调用示例 (Curl)**：

```bash
curl -s "https://{{domain}}/v1/task_logs?page=1&per_page=20" \
  -H "Authorization: Bearer sk-your_api_token"
```

* **响应示例**：

```json
{
  "data": [
    {
      "log_id": "log_01jdvideo9876543210abcd",
      "task_id": "cgt-20261129210000-xxxxx",
      "token_kid": "086421",
      "token_name": "生产业务子密钥",
      "model": "doubao-seedance-1-0-pro-250528",
      "endpoint": "/v1/video/generations",
      "action_type": "视频",
      "prompt_tokens": 0,
      "completion_tokens": 108000,
      "cached_tokens": 0,
      "cost": 1.5,
      "latency_ms": 42000,
      "status_code": 200,
      "is_completed": 1,
      "has_video": 0,
      "preview_urls": [
        "https://example-cdn.com/videos/output.mp4"
      ],
      "created_at": "2026-11-29 21:10:00 (UTC+8)"
    }
  ],
  "total": 1,
  "page": 1,
  "per_page": 20
}
```

* **返回字段说明**：

| 字段名 | 类型 | 说明 |
| :--- | :--- | :--- |
| `data` | `array` | 当前页的异步任务记录列表 |
| `data[].log_id` | `string` | 调用日志唯一标识 |
| `data[].task_id` | `string` | 异步任务唯一 ID |
| `data[].token_kid` / `data[].token_name` | `string` | 发起任务的令牌编号与名称 |
| `data[].model` / `data[].endpoint` | `string` | 模型 ID 与提交路径 |
| `data[].action_type` | `string` | 任务类型（如 `视频`、`图片`） |
| `data[].prompt_tokens` / `data[].completion_tokens` / `data[].cached_tokens` | `integer` | 输入、输出与缓存命中 Token 数 |
| `data[].cost` | `number` | 任务结算费用 |
| `data[].latency_ms` | `integer` | 任务耗时（毫秒） |
| `data[].status_code` | `integer` | 终态 HTTP 状态码（处理中时为 `0`） |
| `data[].is_completed` | `integer` | 任务是否完成（`1` 已完成，`0` 处理中） |
| `data[].preview_urls` | `string[]` | 任务完成后的生成产物预览链接列表 |
| `data[].created_at` | `string` | 任务提交时间（按站点运营时区格式化） |
| `total` / `page` / `per_page` | `integer` | 总记录数、当前页码与每页条数 |
