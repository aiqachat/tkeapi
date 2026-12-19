# TokensByte Relay 中枢开发规范

> **适用范围**: `backend/src/relay/` 目录下的所有模块。  
> **最后更新**: 2026-12-18  
> **目的**: 确保模型转发、计费、日志、异步任务、HA 逻辑一致，防止扩展时引入遗漏。

---

## 一、整体架构总览

```
┌──────────────────────── Relay 中枢 ────────────────────────┐
│  OpenAI 兼容层              多模态原生层 (Native)            │
│  chat.rs / image.rs         native.rs (gemini / volc / ark) │
│  video/ / threed.rs         └─ volcengine_content_tasks    │
│  audio/ / generic.rs           按模型类别分发 video / 3D    │
│            │                         │                      │
│            ▼                         ▼                      │
│  共享: proxy.rs / forward.rs / router.rs / ha.rs            │
│        usage_extractor.rs / stream.rs / task.rs             │
│        asset_convert.rs / url_utils.rs / response_formatter │
│            ▼                                                │
│  mod.rs::compute_cost() / calculate_relay_cost()            │
└─────────────────────────────────────────────────────────────┘
```

| 模块 | 职责 |
|------|------|
| `chat.rs` | Chat Completions / Responses |
| `image.rs` / `video/` / `threed.rs` / `audio/` / `generic.rs` | 对应模态入口（`video/` 负责视频受理、预处理、连接保护提交与冻结记账；`threed.rs` 负责 3D 独立受理与固定预扣冻结，与视频样片/按秒/级联逻辑隔离） |
| `cascade/` | 视频级联增强编排（`s1.rs` 规格门禁与底座准备、`stage2.rs` 双引擎提交与轮询、`backoff.rs` 退避熔断、`usage.rs` 像素计费、`format.rs` 脱敏） |
| `native.rs` | Gemini / 火山原生路径（含 `volcengine_content_tasks` 通过标量 `EXISTS` 判定 `3D` 并分流至 `threed.rs` 或 `video/`，与 `video/` 零改动解耦） |
| `proxy/` | 鉴权、预扣费、PendingLog/BillRecord、记账 |
| `ha/` | HA 规则与流式解析（`rule.rs`）、RPM 滑动窗口（`rpm.rs`）、节点健康与熔断（`health.rs`）、失败账单（`bill.rs`）、外环编排 `HaAttempt`（`attempt.rs`） |
| `domain_pool.rs` | 上游多域名容灾池（`backup_base_urls` 规范化、阶梯冷却、单飞探测、`send_built` 核心切域循环与 `send_channel`/`send_ha` 渠道封装） |
| `stream.rs` | SSE 流式 + 流后结算 |
| `model_last_used.rs` | 模型最后调用时间内存节流聚合器（60s 热路径节流 + 5m 单条 `UNNEST` 批量 HOT 刷盘 + 列表内存叠加） |
| `task.rs` | 异步任务查询与结算（含后台轮询） |
| `balance.rs` | 平台 API 单令牌只读自查（`/v1/balance`、`/v1/logs`、`/v1/task_logs`，硬隔离主账户钱包与其他令牌） |

---

## 二、双轨同步原则

| 层级 | 文件 | 入口 |
|------|------|------|
| OpenAI 兼容 | `chat.rs`, `image.rs`, `video/`, `threed.rs`, `audio/` | `/v1/...`（含 `/v1/3d/generations`） |
| Native | `native.rs` | `/v1beta/...`, `/api/v3/...`（`volcengine_content_tasks` 分发视频/3D） |
| 任务轮询 | `task.rs` | `/v1/tasks/{id}` + 后台定时 |

**凡改 Usage / 计费 / 特征 / 预扣费 / 日志 / 异步判定，必须同时审查兼容层与 Native 层。**

改因遵循全项目规范（agent.md / `fix-root-cause-not-fallback.mdc`）。例：logs 短路先 status 再级联。

---

## 三、一条日志原则 + 记账 API

1. 请求前：`proxy::record_pending_log(PendingLog { ... })` → `status_code=0`
2. 完成后：`proxy::record_and_bill_inner(BillRecord { ... })` 传入同一 `pending_log_id`（UPDATE，禁止再 INSERT）
3. HA 重试复用同一条 pending；**中间失败不 UPDATE logs**；环结束由 `ha.fail` / 成功路径一次落库；过程写入 `ha_usage_logs`

### PendingLog / BillRecord

命名字段传参，禁止位置参数。关键字段：

| 结构 | 要点 |
|------|------|
| `PendingLog` | `category`、`forward_eid`、`db_model`、`requested_log_id` |
| `BillRecord` | `hint_category`、`pending_log_id`、`pre_deducted` / `pre_deduct_gift`、`billing_detail` |

### 预扣费

```rust
proxy::pre_deduct_or_intercept(..., category, merchant_id).await
// 缺少挂起日志直接拦截；零预扣仍校验实时资金和卡券。管理员与普通用户同等处理。
// 预扣、渠道持久预占与日志 cost/pre_deduct_gift 同事务写入，崩溃可由孤儿清理退款。
```

预扣、同步记账及回执恢复、异步结算和退款按实际付款人获取钱包事务许可，每户最多 3 路。预扣等待 5 秒超时返回 503，结算和退款等待许可后再开启事务。直属与商户钱包均在更新余额时扣减已核算的免佣本金，即使本次没有返佣。

团队调用从创建者钱包和卡券付款，并按成员限额独立预占；商户计费按冻结快照与独立额度凭证结算。

禁止各端点手写 `pre_deduct` + 403 落库副本（除非有特殊不可复用路径）。

### 上游失败零费用结算（预扣前 / 失败退费）

判定仍分两入口（勿合并成单一 if）：

1. `send` 失败或 HTTP 非 2xx → `prefer_http_status = Some(status)`
2. HTTP 200 但 `check_upstream_post_error` → `prefer_http_status = None`

记账复用（禁止再抄一整段 `BillRecord { cost: 0, ... }`）：

| API | 用途 |
|-----|------|
| `record_zero_cost_fail` | **只记账**；HA 终态 / 业务侧停切；调用方自行 `upstream_fail` / `BadRequest` / `PaymentRequired` |
| `HaAttempt::park` + `FailBill::transport|http|biz` | 上游失败暂存（不写 logs）→ 外环 `ha.fail`；中间失败不记账 |
| `spawn_protected` + `join_protected` | 连接保护：独立 task 跑完素材转换/上游/预扣/落库；拼 Response 在 task 外 |

`pre_deducted`/`pre_deduct_gift`：尚未预扣传 `0.0`；预扣后失败退费传已扣金额。  
成功计费、异步冻结、流结束结算：**不要**走上述 API。

状态码一致性：`record_zero_cost_fail` 写入的 `status_code` 与 `upstream_fail` / HA `first_fail` 均经 `norm_status`（仅保留 400–599，其余→502）。HTTP 200 业务失败走 body 推断后再规范化。分账与对外错误须共用同一码，禁止「日志推断码 + `upstream_fail(HTTP 200/硬编码 502)`」分叉。

---

## 四、HA（`ha.rs`）

```rust
let req_start = std::time::Instant::now();
let mut ha = HaAttempt::begin(&state, token.high_availability, req_start).await;
while ha.cont() {
    let attempt_start = std::time::Instant::now();
    // select → ha.on_select_err / access → ha.on_access_err
    // spawn 内：HaAttempt::park(&buf, FailBill::transport|http|biz(...), headers)
    let ctx = HaBillCtx::new(&state, &token, model, &ep).category("聊天").db(db_model.as_ref());
    if ha.fail(&ctx, &channel, e, Some(&url)).await {
        ha.bump(); continue;
    }
    break;
}
Err(ha.finish(&HaBillCtx::new(&state, &token, model, entry_path).category("聊天").db(db_model.as_ref())).await)
```

- `FailBill::transport` / `http` / `biz`：三类上游失败账单；可选 `.stream` / `.detail` / `.pre` / `.content` / `.client`
- `spawn_protected(fut)` + `join_protected`：独立任务负责素材转换、上游请求、预扣与落库，结果经 oneshot 回传。任务返回 Ok 后继续保护流水，流泵在读完响应后结算。任务报错或异常退出时由 HA 接回关单责任。
- `park`：spawn 暂存 `FailBill` + 对外错误（不写 logs）
- `fail`：记 snap / 首败；续试则退预扣并清零首败预扣；末次强制停切后 `settle_first`+`save`
- `settle_first`：首败渠 + 首败 `endpoint` + `FailBill`；category 用当前 `HaBillCtx`
- `finish`：pending 仍处理中则补记；返回首败/`last_err`；再 `save`
- 业务侧：`record_zero_cost_*` + `on_access_err`（预扣失败勿 `?` 跳出）
- `ok`/`save`：仅真实 HA 渠写 `ha_usage_logs`
- `set_pending`：禁止 `None` 覆盖已有 id
- 对外：`HaAttempt` + `HaBillCtx::new` + `FailBill` + `spawn_protected` / `join_protected` + `policy` / …

### 模型实体单一本源与只读规范（杜绝 pre_fetched_model 与 initial_ep 等冗余别名）

1. **`db_model: Option<Model>` 全链路只读贯穿（首轮定模，后续切渠 0 查库）**：
   - 入口处或首轮预取的 `db_model` 代表用户请求模型在数据库中的权威基准元数据（包含唯一 mid、分类、计费规则、预扣金额），在单次请求生命周期内**绝对恒定不变**；
   - 渠道选择 `select_channel_with_db`、鉴权 `check_access_with_model`、路由映射 `resolve_model_body`、转发解析 `resolve_forward_rule` 全链路一律直接借用 `db_model.as_ref()`；
   - **首轮定模，后续切渠 0 查库**：`chat.rs`、`audio.rs`、`generic.rs`、`video/mod.rs`、`image.rs` 统一在首轮鉴权成功后回填 `db_model`（`if db_model.is_none() { db_model = m; }`），后续所有 HA 重试切渠由于透传了 `db_model.as_ref()`，选渠（`router::select_channel`）与鉴权（`check_access_with_model`）全部跳过 `models` 表 SQL 查询，做到纯内存极速调度与零 I/O 读放大；
   - **计费失效门禁**：`check_access_with_model` 首轮（`AccessCache` 为空）经 `get_model_billing_rule` 加载模型的启用计费模板并写入调用方的 `BillingRuleCache`，加载失败（未建档/未挂模板/模板停用或删除）直接 403 拒绝（预扣与上游转发之前），严禁放行到「无规则默认计费」；随后取规则直接命中缓存不再查库，HA 换渠续试不重复校验；
   - **异步结算模板失效保底**：`settle_success` 终态结算时若计费模板已失效，费用不低于提交时冻结的预扣金额（`settle_cost_without_rule`），不按无规则兜底退款；
   - **异步任务按提交时模型结算**：`record_pending_log` 写入 `logs.model_mid`，轮询/结算一律经 `find_task_model` 按 mid 定位（不过滤启用/上架），严禁再用 `find_active_model_exact` 按 model_id 重猜模型；
   - **严禁**多造 `pre_fetched_model`、`initial_ep` 等冗余别名，**严禁**在 `while ha.cont()` 循环内通过 `ch_model.or_else(|| pre_fetched_model.clone())` 每次迭代都进行深拷贝；
   - 渠道特化与别名重定向只改变发给上游的字符串 `resolved_model`（由 `router::resolve_model_body` 根据渠道的 `model_mapping` / `ha_sub_mapping` 解析），绝不修改 `db_model` 结构体自身。
2. **`spawn_protected` 连接保护传参规范与大请求体零拷贝防膨胀**：
   - 严禁手写十多行平铺的 `let xxx = xxx.clone();` 视觉污染；
   - 统一使用紧凑解构元组按「运行状态组、路由路径组、请求负载组」分类解构移入异步块；
   - **严禁将大体积 `serde_json::Value` AST（如 `body`、`upstream_body`）克隆或跨 `await` 驻留在 `spawn_protected` 与 HA 重试环内**：`chat.rs` 必须在循环外一次性提取 `prompt_tokens` 与 `base_features`，转换后的 `upstream_body` 序列化为 `axum::body::Bytes` 后当场 `drop(upstream_body)` 并按值 Move 发送，且当 `enable_log_content == 0` 时清空 `request_content_str` 并跳过生成 `upstream_body_str`；`image.rs`、`video/mod.rs`、`audio.rs`、`generic.rs` 在构建完请求 `builder` 并提取所需特征/标量后必须在 `send().await` 前当场 `drop(upstream_body)`（`image.rs` 一并 `drop(body)`，`video/mod.rs` 按值 Move `upstream_body` 进协程并提前提取 `cascade_video_urls` 消除 `body.clone()` 与 `upstream_body.clone()`）；`native.rs` 预解析的 `(raw_content, body_json)`（含 Gemini 原生与百炼 `dashscope_multimodal_generation`）统一经 `RawRequestContent` Move 传递，严禁二次 `to_vec` / `from_slice`；全模态请求日志串 `request_content_str` 与 `upstream_body_str` 统一在源头执行唯一一次 `sanitize_base64` 脱敏（短文本 `< 120` 字节 O(1) 短路，正则 `(?:[A-Za-z0-9+/=_\-\r\n]|\\[rn/])` 兼容 URL-safe `_-`、折行与 `\/` 转义，下游 `record_pending_log` 与 `record_and_bill_inner` 直接按 `enable_log` 开关借用/Move，严禁二次调用 `sanitize_base64`）；`record_zero_cost_fail` 统一传 `features: Some(Default::default())`、`video/mod.rs` 异步冻结与 `image.rs` 统一传入发包前已提取的 `Some(req_features)` / `Some(features)`，严禁传 `None` 触发 `features_from_exchange` 对请求/响应字符串二次 `serde_json::from_str` 反序列化。
3. **媒体参数提取单一事实来源（SSOT）**：
   - 用量特征统计（`usage_extractor.rs`）与转发层各厂商适配器（`vendors/*.rs`）统一使用 `media::collect_media_values` 与 `collect_urls`；
   - 优先级统一短路（First-Hit-Wins，视频模型优先复数 `images`，图片模型优先单数 `image`），严禁在特征提取层假想 `category` 或用硬编码匹配模型名。
4. **模型调用键统一与 SQL 防腐红线（核心层彻底去 mid 化）**：
   - **核心键唯一性**：全系统对外请求、路由匹配与数据鉴权统一使用 `model_id` 作为唯一模型主键；
   - **`mid` 概念约束与物理隔离**：`mid` 仅作为火山 MediaKit 插件内部直打路由与级联二阶段的私有历史标识。查询 `mid` 的专用函数 `find_active_model_by_mid` 彻底从通用 `relay::proxy` 剥离，收敛并内聚为火山增强插件（`volc_enhance`）内部私有辅助函数，严禁污染通用网关；
   - **消灭伪兜底与零额外查库**：`image.rs` 坚决删除非火山路由下无效的 `find_active_model_by_mid` 兜底查库，消灭常规图片请求的白白 I/O 读放大；通用 Relay 层坚决不设特定插件的硬编码转换函数；
   - **防腐禁令**：核心数据库查询（包括 `find_active_model_exact`、`router::select_channel` 等）严禁再书写 `WHERE (m.model_id = ? OR m.mid = ?)` 这类污染 SQL 与降低索引性能的兜底逻辑，必须严格使用 `WHERE m.model_id = ?` 单键精确索引。渠道配置对 `mid` 的历史兼容仅保留在内存过滤阶段，坚决维护数据库查询的纯净度与极速调度。

---

## 五、计费流水线

```
get_user_context → check_access_with_model → select_channel → resolve_forward_rule
  → transform_request_body → 上游
  → [同步] usage → calculate_relay_cost → BillRecord
  → [异步] POST 冻结 pre_deduction → GET/轮询结算
```

- 唯一计费入口：`mod.rs` 的 `compute_cost` / `calculate_relay_cost`
- 折扣：`proxy::resolve_discount`（禁止各 handler 自算）
- 流式结算：`stream.rs::settle_after_stream`（各 handler 只保留 usage/features 提取）。商户流响应头中的上游请求 ID 与流转发并行保存到 pending 流水。显式错误帧、零产出的上游断流与空闲超时按直属流规则关单。商户先保存失败状态码并释放渠道预留，再原路退款和回收令牌预留。退款事务中断时由已释放尝试的恢复流程补退。客户端断连后的排空未读完且没有终态帧，按传输中断判定。有产出且可计量时按商户价收，零产出时退款。无法安全计价时保留预扣与额度预留。
- 商户已校验的同步成功及非 Ark、非 ComfyUI 异步受理先写加密回执。实时路径与后台共用已准备好的记账事务，资金、额度与回执确认同事务提交。回执未确认期间保留原渠道预占。商户 HA 复用提交失败判定。明确失败或未发包可释放本跳渠道预占。原始响应带任务 ID、产物或已计量用量，以及方舟受管提交尚无受理证据时，保留待核对。补退前在原流水锁下核验当前和所有历史尝试的释放凭证。适用的商户异步受理在同一事务发布首查路由，轮询使用原加密凭证，终态提交时擦除受理查询密文。
- 非级联商户异步成功结果和原查询计划已保存时，先认证并用原结果走计费事务。已确认成片但缺少 Token 的商户视频有有效预扣时，以商户折后预扣为结算下限，钱包、额度、收益和凭证消费同事务。没有可用预扣时，补查用量仍依原查询门禁。级联跳过 S2 时可凭原 S1 成功响应及交接回执恢复。已封存成片的 S2 沿用原查询计划、媒体费用和交付核验。
- 商户用户新请求命中 ComfyUI 渠道或转发目标时，在预扣前返回 403。已有商户 ComfyUI 任务继续使用原有查询、取消和结算防护。
- 历史商户 ComfyUI 任务在发送 `/prompt` 前，将实际客户端的节点地址、鉴权和超时加密并随下发领取原子写入。恢复、轮询和取消按原队列、节点、流水和提交令牌认证凭证。节点已删除或历史任务缺少可验证凭证时，需访问节点的流程保留待核对。已有成片和审核回执仍按各自凭证处理。
- 历史商户 ComfyUI 任务的成片送审使用固定成片地址和绑定原流水的审核回执。原审核任务号可从已落库的回执补录，缺少回执时保留预扣待核对。

### ExtractedFeatures 契约

调用计费前须填齐：`has_video` / `has_audio` / `duration_seconds` / `resolution` / `image_count` / `service_tier` / `cache_ttl` 等。  
`has_video` 必须检测请求体实际引用，不能只靠类别名；  
`cache_ttl`：上游 API（如 Moonshot/Claude）响应 usage 并不返回缓存写入时长，必须从请求体特征提取（`/prompt_cache_options/ttl` 或 `/cache_control/ttl`，缺省默认为 5m），计费引擎据此区分 5 分钟与 1 小时长效缓存费率。

### 上下文缓存（Context Caching）多时长计费规范

1. **`kimi_chat` (月之暗面 Kimi 上下文缓存)**：
   - 输入/输出单价必填；前端新建预设默认参考价（`4 / 16` 及缓存 `0.4 / 4 / 8`），清空（`<= 0`）则统一回退按输入单价 `prompt_rate` 计费；
   - 定价引擎自动依据 `features.cache_ttl == "1h"` 分流计算 1h 写入费率或 5m 写入费率。
2. **`claude` (Anthropic Claude 完整计费：输入阶梯 / 5m与1h缓存 / Fast极速 / 联网搜索)**：
   - 支持可选输入阶梯（`pricing_tiers`，按 `effective_prompt + cache_creation + cache_read` 总输入长度匹配 `max_prompt_tokens`，适配 Haiku 5.5 100K 阶梯等），单级与阶梯均支持缓存读取、5m 写缓与 1h 写缓（前端新建预设默认参考价，未填 `<= 0` 统一回退当档 `prompt_rate`）；
   - `usage_extractor.rs` 仅采信上游响应（同步 `usage.speed` 或流式首帧 `message_start.message.usage.speed`）的 `"fast"` 映射至 `service_tier = "fast"` 乘 `service_tier_fast_multiplier`（`"standard"` 不覆盖 `service_tier` 防冲掉 `priority`），提取根级与 `system[]`/`tools[]`/`messages[].content[]` 块级 `cache_control.ttl == "1h"`，以及 `usage.server_tool_use.web_search_requests`（叠加千次联网搜索费）；同步 `chat.rs` 与流式 `stream.rs` 统一经 `UsageTokens::to_openai_usage` 输出完整 `total_tokens`（含 `cached` 与 `cache_creation`）并原样透传 `cache_creation`、`speed`、`server_tool_use`，多段 `text` 拼接与 `stop_reason` 映射（`forward::anthropic_finish_reason`）两端同源。
3. **`gpt_chat` (OpenAI Chat Completions & Responses API 完整计费)**：
   - 统一兼容 `/v1/chat/completions` 与 `/v1/responses`：提取 `/input_tokens_details/cache_write_tokens_details.{ttl_30m_tokens, ttl_12h_tokens}`、顶层 `/prompt_cache_options/ttl`、响应实际 `service_tier` 及权威联网搜索次数 `tool_usage.web_search.num_requests`；
   - 支持可选上下文阶梯（如 `≤272K` / `>272K`）、缓存读写（前端新建预设默认参考价，未填 `<= 0` 统一回退当档 `prompt_rate`）与 Service Tier 倍率（`priority`/`fast` 预设 `2.0x`、`flex` 预设 `0.5x`，设为 `1.0` 则关闭）。
4. **`gemini` (Google Gemini 全系完整计费：Gemini 4 / 3 / 2.5 / Nano Banana)**：
   - `usage_extractor.rs` 仅解析 Google 官方真实字段：`promptTokenCount + toolUsePromptTokenCount`、`promptTokensDetails`/`toolUsePromptTokensDetails`/`cacheTokensDetails` 的 `AUDIO`/`IMAGE`、`usageMetadata.trafficType`/`serviceTier` 及 `candidates[].groundingMetadata.{webSearchQueries, groundingChunks}`（跨 SSE 帧去重），经 `UsageTokens::to_openai_usage` 与根级 `service_tier` 在 `chat.rs` / `stream.rs` / `response_formatter.rs` 三路同源转出 OpenAI 格式，确保本系统级联 100% 无损还原；
   - 支持可选 `200K` 上下文阶梯、读写缓、可选音频输入/缓存分离与 Nano Banana 图片输出、Priority(`1.8x`) / Flex(`0.5x`) 与 Grounding 搜索（`per_query` / `per_prompt`）。

### 预扣费生命周期

POST 冻结（`billing_detail` 含「冻结」）→ GET 成功结算 / 失败退还。  
不含「冻结」= 已结算，禁止重复扣费（`already_billed`）。  
`logs.pre_deduct_gift` 在冻结态保留预扣赠送金快照，在终态（`is_completed = 1`）由 `billing.rs::record_and_bill_inner` 与 `task/settle.rs::execute_settlement_tx` 经 `team_wallet::{settled_gift_amount, apply_wallet_settlement}` 统一收敛为本单实际消耗的赠送金（第一阶段预填 `min(settled_cost, pre_deduct_gift)` 免除常规预扣多退与报错退费的二次写索引，仅在 0 预扣/补扣实际消耗赠送金或卡券压缩钱包实付时由 `apply_wallet_settlement` 同事务按主键回写）。

---

## 六、Usage / 转发 / 素材（摘要）

- Usage：`usage_extractor::parse_usage`（OpenAI / Gemini / 火山 / SSE）
- 转发：`forward.rs`（`ResolvedForward`、`target_type`、`path_passthrough` 命中归属入口协议 `default_tt`、Google 原生 `contents` 整包去内部键透传）
- 素材：`asset_convert.rs`（仅 `asset_convert==true`；失败不阻塞主请求）
- 异步任务：`poll_task_result` → `PollOutcome`（`Succeeded` / `Failed{timed_out}`）+ `PollTaskOpts`（查询前 5→1s，可重试达 `POLL_FAIL_LIMIT=100`，不可重试立即失败并保留上游文案）；轮询状态判定经 `classify_poll_body_status(&resp_json)` 单遍复用 `resp_json`（零重复反序列化），严格区分「任务级 Error（含明确失败终态 `status`）」与「接口/系统级 Error（如腾讯云 HTTP 200 `Response.Error` 无任务 `Status`）」，接口/系统级 Error 一律转 `Retryable`（后台 `TaskPoller` 0 写库继续轮询，按 `RelaySettings.poll_timeout_hours` 默认 24h / 范围 4–72h 窗口兜底退费），严禁立即失败退费；异步轮询终态 `failed`（非级联 S2）经 `ha::on_async_task_failed` 统一驱动 HA 健康状态机，规则开启 `async_fail_retry` 时基于 `log.request_content` 按新子渠重新转换并原地切渠重提；关闭上下文的模型在 HA 异步冻结态暂存 `request_content`（`plugin_tag.rc_tmp=1`）供切渠重提与在途详情屏蔽，`upstream_req_content` 仍不存，结案（`is_completed = 1`）同事务原子清空 `request_content`；级联裁剪/抽帧经插件 `crop_volc_cascade_video` / `extract_volc_last_frame`（腾讯为 `crop_tencent_cascade_video` / `extract_tencent_last_frame`）；增强状态仍由 GET/TaskPoller；后台周期见 `RelaySettings.poll_tick_secs`（缓存）
- 商户轮询在写入结果凭证前校验上游显式任务号，包括可灵 3.0 列表项、腾讯 AIGC 任务节点和即梦的任务号。支持与请求任务号一致的整数 ID。不同字段有冲突时保留预扣待核对。
- 方舟请求已写入归属意图时使用核验过的原域名发包，确保受理凭证与实际请求一致。跨域重试发生过可能已发送的请求时，后续构建错误不能作为整次请求未发包的证明。
- 商户级联 S1 与方舟归属意图使用受理绑定的原查询路由。S2 使用自己的阶段凭证，火山 S2 查询失败时保留原账号，腾讯 S2 在写媒体终态前校验显式任务号。商户通用取消在发包前拒绝需要阶段证据的级联任务。
- 原级联规则不可用且原渠道仍存在时，商户 S1 可凭已认证的受理路线继续查询并保存结果。S1 成功后的交付结算和 S2 提交须等有效级联规则恢复。
- 商户 S2 缺少本地增强插件时返回待核对，保留原领取和预扣。方舟归属意图的加密路线也须确认原渠道及预设存在，才能继续查询或预检取消。
- 商户异步终态计费用冻结规则，不查询现行计费规则。若现行模型 `mid` 与流水快照不同，结算继续使用冻结快照与实际用量。
- 商户向量或重排响应带有效结果时，计费解析视顶层 `usage: null` 为缺省，固定按次结算使用成功结果，Token 结算仍要求实际用量。客户端响应保留原文。
- 可灵非级联样片成功结算时将产物 ID 合并到原有 `plugin_tag`。样片转正按用户溯源并锁定原渠道，缺省时长沿用样片时长预扣，商户按转发后的实际分辨率冻结。
- 商户按实际输出时长计费时，从终态结果提取输出时长。请求时长用于预扣。按冻结时长与参考 Token 计费的 `fal_ref_video` 遵循自身规则。
- 商户 720p 级联按 S2 成片像素计费且启用增强时，提交快照冻结裁剪开关、时机、底座档位和最终坐标，前后处理沿用该快照。旧快照缺少裁剪策略时沿用原配置读取行为。
- 商户 S2 按后处理后的成片计量。可用用量与成片、原任务及冻结价格一同认证写入就绪凭证；计量失败仍保存已完成的媒体操作，留待补计量。已有裁剪快照的成片像素 Token 规则缺少真实尺寸或时长时保留预扣。
- 商户 S2 供应商成功状态必须附可交付的 HTTP(S) 成片地址。缺少地址时继续核对，同步关单也对已保存的成片重新校验。
- 商户 S2 的无地址旧成功结果通过原加密计划补查。补查复用持久冷却，核对原任务与成功状态，并追加凭证后原子切换领取。火山只能补写原受理流水的空成片地址。
- 商户后台超窗恢复按选中的原终态领取、S1 交接凭证或无结果的原加密查询计划推进。补查前持久化冷却并核对商户、流水、阶段及取消状态。S2 任务号为空时退出恢复。未应用的媒体产物通过原事务恢复，已受理的 S2 按 S2 受理时刻计算轮询窗口。
- 已保存的商户轮询终态优先恢复。超过配置窗口的非级联商户任务，有已提交的受理回执且无终态或取消冲突时，在原账务事务内按 408 关单及原路退费。清理只读查询领取与资金回退同事务提交。历史缺证、级联和特殊受理路径沿用各自恢复条件。
- 商户进度响应在流水锁内与对应轮询领取的消费同事务提交。取消前检查只记录进度证据。S2 已受理且确认仍在执行时，进度提交后可按配置的运行超时触发重提。新提交与原任务的查询、取消领取在同一流水锁下互斥。
- 商户异步退款事务提交后，使令牌和两级渠道额度缓存失效。火山 TTS 商户语音流结果无法确认时，在原流水保留上游请求 ID 与核对原因。
- 异步配额退回仅在匹配的账期和重置代际按六位金额精度归一累计值，再扣减退款额。写回 FLOAT8 时须保留完整的微单位差额。
- 商户火山或腾讯级联前置裁剪明确失败、无产物且增强尚未发包时，裁剪终态、媒体绑定与未发包回执同事务提交，经退款事务核验后全额原路退款。已退款的发包前失败使用已保存的原因和状态码回放。
- 客户查询和后台同步在读取现行路由前恢复非级联、S1 和 S2 已保存的失败。退款事务在日志锁下复核原轮询领取及阶段或 S2 未发包操作，并排除归档和取消冲突。非级联核验原任务明确失败且无产物，失败用量不决定用户是否退款。S1 沿用零用量和成本凭证校验，S2 沿用未交付退款。已退款的 S2 终态查询直接使用流水中的原因和状态码。
- 聊天和图片流的明确生成前拒绝使用同一 SSE `data:` 载荷解析规则，允许 `[DONE]` 前后的空白。拒绝帧前后有其他业务数据时仍保留冻结待核对。
- 商户聊天和图片 SSE 在原始帧上使用同步响应的业务错误判定，并在裁剪响应缓冲前记录首个错误。共用流式失败判定和上游错误码映射，显式业务错误按失败退款处理。
- 商户兼容生图的提交响应明确成功且已包含图片时，使用同步校验与计费，轮询配置仅用于仍需查询的任务。
- 图片和视频的 HTTP 200 业务错误使用原响应核验是否已有任务、产物或用量。客户端格式化结果只用于错误呈现。
- 商户二进制语音透传收到 JSON 时，明确生成前拒绝复用 HA 失败关单，其余响应保存请求 ID 并保留预扣待核对。
- 级联增强：S2 成功走 `cascade_on_s2_succeeded`（usage×res_mul + 按需抽帧写 stage2）；对外/用户端经 `cascade_s1_with_s2_url` 叠尾帧；落库 stage1 保持原尾帧
- 级联出片不变量：S2 完成前禁止展示 S1 成片（剥 content/data/video_url 等）；失败勿回退空 URL；logs 短路先 status 再级联；处理中无 `{id,status}` 空壳兜底
- 结算与凭证不变量：`cascade_stage2_submit` 立刻返回、失败经 `cascade_s2_fail_or_backoff` 落库（有退避额度则保持冻结并写 `s2_next_at`，否则由下次 `prepare_poll` / task `settle_failure` 结案退费）；商户仅在原 S2 任务明确失败且无交付，或已有与终态绑定的未发包回执且无待重试时按原路退款，保留平台阶段成本凭证；提交前持锁按主键回读 `post_response`（`is_completed = 0`），已变更或已结案即放弃，防重复提交；**`plugin_tag.cascade` 中的阶段二渠道凭证（`api_key`、`base_url`、`ch_id`、`group_aid`、`cfg_id`）严禁在 `cascade_stage2_submit_run` 提交时提前擦除**（后续 S2 状态轮询、后置裁剪/MOV转码/抽尾帧、超时重提与失败退避重提均依赖 `volc_s2_from_tag` 从 `plugin_tag` 读取 S2 渠道凭证；缺凭证时 `volc_s2_from_tag` 返回 `None`，只按原 `ch_id + cfg_id` 回源，严禁回退至 S1 底座渠道），统一仅在终态结算（`cascade_scrub_and_update_log_tag`）时脱敏擦除
- 已结案任务查询：`try_client_poll_from_logs` 对 `is_completed = 1` 一律走 logs，详情被 `cleanup_log_content` 清理后直接回终态，严禁穿透上游；`cleanup_log_content` 仅清理 `is_completed = 1` 的记录，在途任务（含 S2 退避）不清
- 级联裁剪：全部统一在阶段二提交前（`cascade_s2_maybe_pre_crop`）裁剪阶段一底座视频；`crop_480p`（缺省 true）控制 720p←480p（16:9 / 9:16），`crop_720p`（缺省 true）控制 480p←720p（16:9 / 9:16 / 4:3 / 3:4 / 21:9 及自定义比例 `crop_coords_720p`），使降采样后成片像素与原版 480p 严格一致且不改 `res_limit`；其它分辨率忽略
- 宽日志查询（>16 列）：用 `TaskRelayLogRow` + `FromRow` 一次查出，禁止拆成二次 query / 超长元组；轮询 SELECT 列与结构体字段对齐（`action_type AS category`，不查无用 `endpoint`）

### 调试日志与失败日志规范（强制遵循：已落库不重打、盲区异常常驻）

往后对 `relay/` 模块的所有改动与优化，必须严格遵循以下日志精简与分级规则：

1. **已写入数据库（`logs` / `ha_usage_logs`）的错误 → 严禁控制台重复打印**
   - 同步/流式请求失败（由 `HaAttempt::fail` / `record_zero_cost_fail` / `settle_after_stream` 落库）、异步任务终态失败退费（`settle_failure`）、级联 S2 失败/退避（`cascade_persist_s2_fail` / `cascade_s2_fail_or_backoff`）、素材转换失败（`asset_convert.rs`），其错误原因与状态码均已完整持久化至 `logs` 或 `ha_usage_logs` 表，**严禁在各模态入口或结算处再重复输出 `tracing::warn!` 或局部失败 `relay_debug!`**，防止高并发下服务器日志冗余膨胀。
2. **未落 `logs` 表的失败/错误 → `tracing::warn!`（常驻直接输出，不受开关控制）**
   - 仅当**真正发生失败或错误且不会写入 `logs.error_message`**（为保护在途状态或属旁路静默失败）时，才在唯一收敛点直接用 `tracing::warn!` 输出简短精准的告警（**严禁使用 `tracing::error!`，且严禁将 `Ok` 正常策略动作以“重要/审计”为由升级为 `tracing::warn!`**）：
     - **异步轮询瞬时报错继续重试**：`task/runner.rs`（`run_upstream_poll` 与 `poll_task_result`）遇到网络波动、HTTP 5xx/429 或无任务状态的接口报错（如腾讯云 `InternalError`）保持任务进行中继续重试时，单点输出 `[TaskPoll]` / `[PollTask]`；
     - **HA 故障熔断与降级**：`ha/health.rs` 因上游失败触发的硬熔断（`HardMelted`）、自动降级（`Demoted`）及异步轮询鉴权熔断（`record_async_poll_auth_failure`）；
     - **旁路静默失败与系统写库失败**：对象存储转存（`tos_persist.rs`）、图片外链下载（`forward/media.rs`）、客户端回调转发（`vendor_callback.rs`）、级联 S2 后置 MOV 转码（`cascade/stage2.rs`）及涉钱/状态写库事务失败。
3. **正常流程、策略动作、进度与常规轮询（含所有 `Ok` 分支） → `crate::relay_debug!`（受开关控制）**
   - 正常请求路由、策略命中动作（如产物域名白名单自动关渠成功）、流式/同步进度、常规轮询状态推进、腾讯云原始响应查阅、后台定时扫描心跳等，一律使用 `crate::relay_debug!`（关闭时零开销）；**严禁使用 `tracing::info!`**。交付前必须核对本次 `git diff` 新增的每处 `tracing::` 调用。

---

## 七、单元测试归集位置与新功能 Checklist

### 单元测试归集规范
- **子目录模块（含嵌套子目录，如 `forward/`、`forward/official_client/`、`pricing/` 等）**：单测一律统一归集在各自目录的 `tests.rs` 中，**严禁在目录内业务子文件底部内联 `#[cfg(test)]`**，保持生产文件纯粹；
- **顶层独立单文件模块（`relay/*.rs`）**：未拆分为子目录的单文件模块（如 `usage_extractor.rs`、`response_formatter.rs`、`router.rs`、`voucher.rs` 等）单测保留在各自文件底部的 `#[cfg(test)] mod tests` 中。

### 新功能 Checklist（精简）

- [ ] 兼容层 + Native 对等审查
- [ ] PendingLog/BillRecord 命名字段 + 一条日志
- [ ] HA 用 `HaAttempt`，上游失败走 `fail`（中间不写 logs）
- [ ] 预扣费用 `pre_deduct_or_intercept`
- [ ] features / usage / 异步冻结结算完整
- [ ] HA 重载（轮询/取消/列表）用 `fetch_channel(..., channel_config_id)`
- [ ] 日志精简合规：已落 `logs` 表的错误不重打控制台；未落库的轮询重试/HA熔断/旁路静默失败用 `tracing::warn!`；正常流程用 `crate::relay_debug!`
- [ ] 新增单元测试已按归集规范放入对应目录的 `tests.rs`（或顶层单文件底部）
- [ ] 更新本文档日期与相关表

---

## 八、搜索速查

| 需求 | 关键词 |
|------|--------|
| 计费 | `calculate_relay_cost`, `compute_cost` |
| 日志 | `PendingLog`, `BillRecord`, `record_pending_log` |
| HA | `FailBill::transport|http|biz`, `park` / `fail` / `ok` / `finish`, `spawn_protected` / `join_protected` |
| 预扣费 | `pre_deduct_or_intercept` |
| Usage / 特征 | `parse_usage`, `extract_request_features` |
| 异步 | `already_billed`, `"冻结"`, `TaskRelayLogRow` |
