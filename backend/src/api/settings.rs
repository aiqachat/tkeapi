/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::admin_permission::{require_edit, AdminContext};
use crate::error::{AppError, AppResult};
use crate::models::{
    build_public_payment_channels, effective_recharge_rule_type, merge_payment_channels_ui,
    public_payment_status_from_channels, AgreementSettings, AllSettings, CurrencySettings,
    DatabaseSettings, GoogleOAuthSettings, InvoiceSettings, LogCleanupSettings, LoginSettings,
    MarketingSettings, PaymentAlipaySettings, PaymentAllinpaySettings, PaymentChannelsUiSettings,
    PaymentGatewayEnableFlags, PaymentHyperbcSettings, PaymentLakalaSettings,
    PaymentStripeSettings, PaymentWechatSettings, PublicInvoiceSettings, PublicMarketingSettings,
    PublicNotificationSettings, PublicRechargeUpgradeRule, PublicRegistrationSettings,
    PublicSettings, RegistrationSettings, RelaySettings, SMTPSettings, SiteSettings, SmsSettings,
    StorageProfile, StorageSettings, UpdateSettingsRequest, WechatOAuthSettings,
    ONLINE_RECHARGE_CUMULATIVE_SQL,
};
use crate::AppState;
use axum::{
    extract::{Extension, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;

// ════════════════════════════════════════════════════════════════════════════
// 【安全原则】公开接口绝不暴露隐私数据（密钥、密码、Secret、数据库信息等）。
// get_public_settings 仅返回前端 UI 渲染所需的最小安全数据集。
// get_settings 返回完整设置，仅限管理员访问（通过 admin_middleware 保护）。
// 此原则必须被所有开发者（包括 AI）严格遵守。
// ════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Default, serde::Deserialize)]
pub struct PublicSettingsQuery {
    /// 前端首屏携带当前 URL 首段路径，仅在精确命中自定义 admin_path 时回填，避免公开接口泄露后台入口
    #[serde(default)]
    pub entry: Option<String>,
}

/// 匿名首屏必需的公开 settings 键集合（单次 ANY($1) 拉取）
const PUBLIC_ANON_KEYS: &[&str] = &[
    "site_settings",
    "currency_settings",
    "currency_fx_snapshot",
    "login_settings",
    "registration_settings",
    "marketing_settings",
    "agreement_settings",
    "menu_config_settings",
    "notification_settings",
    "wechat_oauth",
    "google_oauth",
    "invoice_settings",
];

/// 仅已验活登录态额外拉取的支付与促销 settings 键集合（避免维护魔法数字下标）
const PUBLIC_AUTHED_EXTRA_KEYS: &[&str] = &[
    "payment_wechat",
    "payment_alipay",
    "payment_stripe",
    "payment_hyperbc",
    "payment_allinpay",
    "payment_lakala",
    "payment_anyway",
    "payment_antom",
    "payment_infini",
    "payment_channels_ui",
    "recharge_promotions",
];

#[derive(serde::Deserialize)]
struct EnabledFlagOnly {
    #[serde(default)]
    enabled: bool,
}

/// 可选 Bearer JWT 验活：签名有效且通过数据库活跃态/改密/代入/团队视角核验才返回 Claims，否则降级匿名态
pub(crate) async fn resolve_active_claims_optional(
    state: &AppState,
    headers: &axum::http::HeaderMap,
) -> Option<crate::auth::Claims> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")?
        .trim();
    let claims = crate::auth::validate_token(token, &state.config.jwt_secret).ok()?;
    matches!(
        crate::middleware::verify_claims_active(state, &claims).await,
        Ok(true)
    )
    .then_some(claims)
}

fn parse_setting_or<T: serde::de::DeserializeOwned>(
    map: &std::collections::HashMap<String, String>,
    key: &str,
    default: T,
) -> T {
    map.get(key)
        .and_then(|v| serde_json::from_str(v).ok())
        .unwrap_or(default)
}

fn parse_gateway_enabled(map: &std::collections::HashMap<String, String>, key: &str) -> bool {
    parse_setting_or(map, key, EnabledFlagOnly { enabled: false }).enabled
}

/// 公开接口 — 返回前端 UI 渲染所需的安全配置，不含任何密钥/密码及销方银行账号
pub async fn get_public_settings(
    State(state): State<Arc<AppState>>,
    Query(query): Query<PublicSettingsQuery>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
) -> AppResult<(axum::http::HeaderMap, Json<PublicSettings>)> {
    let has_bearer_token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::trim)
        .is_some_and(|t| !t.is_empty());
    let current_claims = resolve_active_claims_optional(&state, &headers).await;
    let auth_invalid = has_bearer_token && current_claims.is_none();
    let is_authenticated = current_claims.is_some();
    // 团队只读视角会话不回显成员个人累计现金充值额与充值活动参与状态
    let current_user_id = current_claims
        .as_ref()
        .filter(|c| c.team_view_scope().is_none())
        .map(|c| c.sub.as_str());

    let authed_keys;
    let keys: &[&str] = if is_authenticated {
        authed_keys = [PUBLIC_ANON_KEYS, PUBLIC_AUTHED_EXTRA_KEYS].concat();
        &authed_keys
    } else {
        PUBLIC_ANON_KEYS
    };
    let raw_map: std::collections::HashMap<String, String> = sqlx::query_as::<_, (String, String)>(
        "SELECT key, value FROM settings WHERE key = ANY($1)",
    )
    .bind(keys)
    .fetch_all(&state.db.pool)
    .await?
    .into_iter()
    .collect();

    let mut site = parse_setting_or(&raw_map, "site_settings", default_site_settings());
    #[cfg(feature = "commercial_plugins")]
    let (merchant, merchant_domain) = crate::api::plugins::merchant_center::brand::apply_public_brand(
        &state, &headers, addr, current_claims.as_ref().map(|claims| claims.sub.as_str()), &mut site,
    ).await?;
    #[cfg(not(feature = "commercial_plugins"))]
    let (merchant, merchant_domain) = (None, false);
    // 注册 IP 名单只给管理端，公开接口不带子公司内网段
    site.ip_blacklist.clear();
    site.ip_whitelist.clear();
    // 后台路径与管理端 API 前缀仅对已验活管理员，或前端当前路径首段精确命中且未触发高频探测限流时返回，防未授权接口直接爆破
    let expose_admin_prefix = if merchant_domain {
        false
    } else if current_claims.as_ref().is_some_and(|c| c.role == "admin") {
        true
    } else if let Some(candidate) = query
        .entry
        .as_deref()
        .map(|s| s.trim().trim_matches('/'))
        .filter(|s| !s.is_empty())
    {
        let client_ip = crate::api::auth::extract_client_ip(&headers, &addr);
        if state.rate_limiter.is_admin_entry_probe_blocked(&client_ip) {
            false
        } else if crate::api::auth::admin_entry_matches(&site.admin_path, Some(candidate)) {
            true
        } else {
            state.rate_limiter.record_admin_entry_probe_miss(&client_ip);
            false
        }
    } else {
        false
    };
    if !expose_admin_prefix {
        site.admin_path.clear();
    }

    let mut response_headers = axum::http::HeaderMap::new();
    response_headers.insert(axum::http::header::CACHE_CONTROL, axum::http::HeaderValue::from_static("private, no-store"));
    response_headers.insert(axum::http::header::VARY, axum::http::HeaderValue::from_static("Host, Authorization"));

    // 卡池模式隐蔽降噪：匿名访问且未精确命中管理后台入口时，绝不回传站点品牌名、Logo、OAuth、协议、菜单及商户指纹
    if site.is_card_pool_mode() && !is_authenticated && !expose_admin_prefix {
        let stealth_site = SiteSettings {
            site_mode: crate::models::settings::SITE_MODE_CARD_POOL.to_string(),
            ..SiteSettings::default()
        };
        return Ok((
            response_headers,
            Json(PublicSettings {
                is_open_source: cfg!(not(feature = "commercial_plugins")),
                merchant: None,
                merchant_domain: false,
                system_version: String::new(),
                site: stealth_site,
                currency: CurrencySettings::default(),
                login: LoginSettings::default(),
                registration: PublicRegistrationSettings::default(),
                marketing: PublicMarketingSettings::default(),
                payment: None,
                payment_channels: Vec::new(),
                payment_display_order: Vec::new(),
                agreement: AgreementSettings {
                    tos_content: String::new(),
                    tos_content_en: String::new(),
                    privacy_content: String::new(),
                    privacy_content_en: String::new(),
                    tos_enabled: false,
                    privacy_enabled: false,
                    ..AgreementSettings::default()
                },
                wechat_oauth_app_id: None,
                wechat_oauth_callback_domain: None,
                google_oauth_client_id: None,
                menu_config: None,
                notification: PublicNotificationSettings::default(),
                invoices: None,
                recharge_promotions: Vec::new(),
                admin_api_prefix: None,
                auth_invalid,
            }),
        ));
    }

    let mut currency = parse_setting_or(&raw_map, "currency_settings", default_currency_settings());
    let fx_snapshot: Option<crate::services::fx_rates::FxSnapshot> =
        parse_setting_or(&raw_map, "currency_fx_snapshot", None);
    let now = chrono::Utc::now().timestamp();
    crate::services::fx_rates::derive_auxiliary(&mut currency, fx_snapshot.as_ref(), now);
    let mut login = parse_setting_or(&raw_map, "login_settings", default_login_settings());
    crate::auth::totp::set_totp_sudo_window_minutes(login.effective_totp_sudo_minutes());
    let registration: RegistrationSettings = parse_setting_or(
        &raw_map,
        "registration_settings",
        default_registration_settings(),
    );
    // 公开接口统一输出实际生效的找回密码开关（未开用户端 2FA 时自动收敛 2FA 找回为 false，并同步兼容旧开关）
    let effective_recovery =
        login.effective_password_recovery(registration.enable_password_recovery);
    login.enable_mobile_password_recovery = effective_recovery.mobile;
    login.enable_email_password_recovery = effective_recovery.email;
    login.enable_totp_password_recovery = effective_recovery.totp;
    let mut public_registration = PublicRegistrationSettings::from(&registration);
    public_registration.enable_password_recovery = effective_recovery.any_enabled();
    let marketing: MarketingSettings =
        parse_setting_or(&raw_map, "marketing_settings", default_marketing_settings());
    let agreement = parse_setting_or(&raw_map, "agreement_settings", default_agreement_settings());
    let mut menu_config = parse_setting_or(
        &raw_map,
        "menu_config_settings",
        default_menu_config_settings(),
    );
    menu_config
        .items
        .retain(|item| item.key != "/assets" && item.key != "/assets-intl");
    let notification: crate::models::NotificationSettings =
        parse_setting_or(&raw_map, "notification_settings", Default::default());

    // OAuth 仅提取 client_id / app_id，不暴露 secret
    let wechat_oauth_setting: Option<crate::models::WechatOAuthSettings> =
        parse_setting_or(&raw_map, "wechat_oauth", None);
    let wechat_oauth_app_id = wechat_oauth_setting
        .as_ref()
        .filter(|w| !w.app_id.is_empty())
        .map(|w| w.app_id.clone());
    let wechat_oauth_callback_domain = wechat_oauth_setting
        .as_ref()
        .map(|w| w.callback_domain.trim())
        .filter(|s| !s.is_empty())
        .map(crate::api::auth::normalize_origin);
    let google_oauth_client_id = parse_setting_or::<Option<crate::models::GoogleOAuthSettings>>(
        &raw_map,
        "google_oauth",
        None,
    )
    .map(|g| g.client_id)
    .filter(|id| !id.is_empty());

    // 支付渠道、排序、促销活动与充值直升阶梯仅由登录后 RechargeModal 消费；匿名态直接跳过
    let (payment, payment_channels, payment_display_order) = if is_authenticated {
        // 仅提取 enabled 开关，连内存阶段都不反序列化支付网关私钥/密钥
        let gateway = PaymentGatewayEnableFlags {
            wechat: parse_gateway_enabled(&raw_map, "payment_wechat"),
            alipay: parse_gateway_enabled(&raw_map, "payment_alipay"),
            stripe: parse_gateway_enabled(&raw_map, "payment_stripe"),
            hyperbc: parse_gateway_enabled(&raw_map, "payment_hyperbc"),
            allinpay: parse_gateway_enabled(&raw_map, "payment_allinpay"),
            anyway: parse_gateway_enabled(&raw_map, "payment_anyway"),
            lakala: parse_gateway_enabled(&raw_map, "payment_lakala"),
            infini: parse_gateway_enabled(&raw_map, "payment_infini"),
            artsapi_pay: artsapi_currencies(&state).await?,
            antom: parse_gateway_enabled(&raw_map, "payment_antom"),
        };
        let channels_ui = merge_payment_channels_ui(
            parse_setting_or::<Option<PaymentChannelsUiSettings>>(
                &raw_map,
                "payment_channels_ui",
                None,
            ),
            &gateway,
        );
        let channels = build_public_payment_channels(&channels_ui, &gateway);
        #[cfg(all(plugin_pay, plugin_payment))]
        let channels = crate::api::plugins::pay::annotate_public_channels(
            channels,
            &channels_ui,
            &currency,
            fx_snapshot.as_ref(),
            now,
        );
        let payment_status = public_payment_status_from_channels(&channels);
        (Some(payment_status), channels, channels_ui.display_order)
    } else {
        (None, Vec::new(), Vec::new())
    };
    // 加价比例、手动汇率等仅管理端可见
    currency.fx = Default::default();

    // 直接反序列化为 5 字段公开结构，反序列化阶段即忽略 invoice_sellers 等销方财务隐私
    let invoices = Some(parse_setting_or(
        &raw_map,
        "invoice_settings",
        PublicInvoiceSettings::default(),
    ));

    let mut recharge_promotions = Vec::new();
    if is_authenticated {
        let now_utc = chrono::Utc::now();
        let active_campaigns: Vec<crate::models::RechargePromoCampaign> = parse_setting_or(
            &raw_map,
            "recharge_promotions",
            crate::models::RechargePromotionSettings::default(),
        )
        .campaigns
        .into_iter()
        .filter(|c| c.is_active_at(now_utc))
        .collect();

        if let Some(uid) = current_user_id.filter(|_| !active_campaigns.is_empty()) {
            use chrono::{FixedOffset, TimeZone};
            let tz = FixedOffset::east_opt(8 * 3600).unwrap();
            let day_start_utc = now_utc
                .with_timezone(&tz)
                .date_naive()
                .and_hms_opt(0, 0, 0)
                .and_then(|naive| tz.from_local_datetime(&naive).single())
                .map(|dt| dt.with_timezone(&chrono::Utc))
                .unwrap_or(now_utc);
            let day_start_ts = crate::time_system::DbTs::from_utc(day_start_utc);

            for c in active_campaigns {
                let is_daily = match c.limit_type.trim() {
                    "per_user_total" => false,
                    "per_user_daily" => true,
                    _ => {
                        recharge_promotions.push(c);
                        continue;
                    }
                };
                let marker = format!("%, 活动ID: {})", c.id.trim());
                let sql = state.db.format_query(&format!(
                    "SELECT COUNT(*)::bigint FROM recharge_records \
                     WHERE user_id = ? AND wallet_type = 'gift' AND remark LIKE ?{}",
                    if is_daily { " AND created_at >= ?" } else { "" }
                ));
                let mut q = sqlx::query_scalar::<_, i64>(&sql)
                    .bind(uid)
                    .bind(&marker);
                if is_daily {
                    q = q.bind(&day_start_ts);
                }
                if q.fetch_one(&state.db.pool).await.unwrap_or(0) < c.max_times_per_user.max(1) {
                    recharge_promotions.push(c);
                }
            }
        } else {
            recharge_promotions = active_campaigns;
        }
    }

    let mut public_marketing = PublicMarketingSettings::from(&marketing);
    if is_authenticated
        && marketing.enable_recharge_level_upgrade
        && !marketing.recharge_upgrade_rules.is_empty()
    {
        let level_rows: Vec<(String, String, i64, f64)> = sqlx::query_as(&state.db.format_query(
            "SELECT group_key, name, is_default, COALESCE(discount, 1.0)::float8 FROM user_levels",
        ))
        .fetch_all(&state.db.pool)
        .await
        .unwrap_or_default();
        let level_map: std::collections::HashMap<String, (String, i64, f64)> = level_rows
            .into_iter()
            .map(|(gk, name, is_def, disc)| (gk, (name, is_def, disc)))
            .collect();

        let mut public_rules = Vec::new();
        for rule in &marketing.recharge_upgrade_rules {
            let gk = rule.target_group_key.trim();
            if !rule.min_amount.is_finite() || rule.min_amount <= 0.0 || gk.is_empty() {
                continue;
            }
            let Some((name, is_def, disc)) = level_map.get(gk) else {
                continue;
            };
            if *is_def == 1 || gk == "default" {
                continue;
            }
            public_rules.push(PublicRechargeUpgradeRule {
                rule_type: effective_recharge_rule_type(rule, &marketing.recharge_upgrade_basis)
                    .to_string(),
                min_amount: rule.min_amount,
                target_group_key: gk.to_string(),
                target_level_name: name.clone(),
                target_discount: *disc,
            });
        }
        if !public_rules.is_empty() {
            let has_cumulative = public_rules.iter().any(|r| r.rule_type == "cumulative");
            if has_cumulative {
                if let Some(uid) = current_user_id {
                    let cum: f64 =
                        sqlx::query_scalar(&state.db.format_query(ONLINE_RECHARGE_CUMULATIVE_SQL))
                            .bind(uid)
                            .fetch_one(&state.db.pool)
                            .await
                            .unwrap_or(0.0);
                    public_marketing.user_cumulative_recharge = Some(cum);
                }
            }
            public_marketing.recharge_upgrade_rules = public_rules;
        }
    }

    Ok((response_headers, Json(PublicSettings {
        is_open_source: cfg!(not(feature = "commercial_plugins")),
        merchant,
        merchant_domain,
        // 匿名未登录态不下发精确构建版本号，降低版本指纹暴露；已登录用户（含系统设置弹窗/管理端）照常返回
        system_version: if current_user_id.is_some() {
            current_system_version()
        } else {
            String::new()
        },
        site,
        currency,
        login,
        registration: public_registration,
        marketing: public_marketing,
        payment,
        payment_channels,
        payment_display_order,
        agreement,
        wechat_oauth_app_id,
        wechat_oauth_callback_domain,
        google_oauth_client_id,
        menu_config: Some(menu_config),
        notification: PublicNotificationSettings::from(&notification),
        invoices,
        recharge_promotions,
        admin_api_prefix: expose_admin_prefix.then(|| state.current_admin_api_prefix().to_string()),
        auth_invalid,
    })))
}

/// 管理员专属接口 — 返回完整设置（含所有密钥），需 admin_middleware 保护
/// 支付网关密钥（payment_*）仅对具备 `settings.payment` 查看权限的管理员返回
pub async fn get_settings(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<crate::auth::Claims>,
) -> AppResult<Json<AllSettings>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    let mut all = load_all_settings(&state).await?;
    redact_payment_secrets(&ctx, &mut all);
    // timesystem 固定 UTC，与站点运营/管理展示时区解耦
    all.server_timezone = Some(crate::time_system::TIMESYSTEM_TZ.to_string());
    all.server_time = Some(crate::time_system::utc_naive_string());
    all.admin_api_prefix = Some(state.current_admin_api_prefix().to_string());
    Ok(Json(all))
}

fn mask_non_empty_secret(val: &mut String) {
    if !val.is_empty() {
        *val = "******".to_string();
    }
}

fn mask_non_empty_partial(val: &mut String) {
    if !val.is_empty() {
        *val = crate::models::channel::mask_secret(val);
    }
}

/// 统一脱敏所有管理端敏感密钥（支付私钥、存储 SecretKey、SMTP/短信密钥、OAuth Secret、数据库密码）：
/// 明文按需读取统一走 `POST /settings/reveal-secret`（权限 + 2FA / 登录密码双模守卫）。
fn redact_payment_secrets(ctx: &AdminContext, all: &mut AllSettings) {
    if !crate::admin_permission::can_view(ctx, "settings.database") {
        all.database.host.clear();
        all.database.username.clear();
        all.database.password.clear();
        all.database.database.clear();
        all.storage = None;
    } else {
        mask_non_empty_secret(&mut all.database.password);
        let mask_storage_ak = !crate::admin_permission::can_edit(ctx, "settings.database");
        if let Some(st) = all.storage.as_mut() {
            mask_non_empty_partial(&mut st.tos_secret_key);
            mask_non_empty_partial(&mut st.cos_secret_key);
            if mask_storage_ak {
                mask_non_empty_secret(&mut st.tos_access_key);
                mask_non_empty_secret(&mut st.cos_secret_id);
            }
            for profile in &mut st.profiles {
                mask_non_empty_partial(&mut profile.secret_key);
                if mask_storage_ak {
                    mask_non_empty_secret(&mut profile.access_key);
                }
            }
        }
    }

    if !crate::admin_permission::can_view(ctx, "settings.payment") {
        all.payment_wechat = None;
        all.payment_alipay = None;
        all.payment_stripe = None;
        all.payment_hyperbc = None;
        all.payment_allinpay = None;
        all.payment_lakala = None;
        all.payment_anyway = None;
        all.payment_infini = None;
        all.payment_antom = None;
        all.payment_channel_faults = None;
    } else {
        if let Some(p) = all.payment_wechat.as_mut() {
            mask_non_empty_partial(&mut p.api_v3_key);
            mask_non_empty_secret(&mut p.private_key);
        }
        if let Some(p) = all.payment_alipay.as_mut() {
            mask_non_empty_secret(&mut p.private_key);
        }
        if let Some(p) = all.payment_stripe.as_mut() {
            mask_non_empty_partial(&mut p.secret_key);
            mask_non_empty_partial(&mut p.webhook_secret);
        }
        if let Some(p) = all.payment_anyway.as_mut() {
            mask_non_empty_partial(&mut p.api_key);
        }
        if let Some(p) = all.payment_infini.as_mut() {
            mask_non_empty_secret(&mut p.merchant_private_key);
            mask_non_empty_partial(&mut p.webhook_secret);
        }
        if let Some(p) = all.payment_hyperbc.as_mut() {
            mask_non_empty_secret(&mut p.merchant_private_key);
        }
        if let Some(p) = all.payment_allinpay.as_mut() {
            mask_non_empty_secret(&mut p.merchant_private_key);
        }
        if let Some(p) = all.payment_lakala.as_mut() {
            mask_non_empty_secret(&mut p.merchant_private_key);
        }
        if let Some(p) = all.payment_antom.as_mut() {
            mask_non_empty_secret(&mut p.merchant_private_key);
        }
    }

    if !crate::admin_permission::can_view(ctx, "settings.payment|finance.invoices") {
        if let Some(inv) = all.invoices.as_mut() {
            inv.invoice_tax_id.clear();
            inv.invoice_contact_email.clear();
            inv.invoice_company_address.clear();
            inv.invoice_company_phone.clear();
            inv.invoice_company_website.clear();
            for seller in &mut inv.invoice_sellers {
                seller.tax_id.clear();
                seller.contact_email = None;
                seller.company_address = None;
                seller.company_phone = None;
                seller.company_website = None;
                seller.bank_name = None;
                seller.bank_account = None;
            }
        }
    }

    if !crate::admin_permission::can_view(ctx, "settings.message_notification") {
        all.smtp.host.clear();
        all.smtp.username.clear();
        all.smtp.password.clear();
        all.smtp.from_address.clear();
        all.sms = None;
    } else {
        mask_non_empty_partial(&mut all.smtp.password);
        if let Some(sms) = all.sms.as_mut() {
            mask_non_empty_partial(&mut sms.secret_key);
            for cfg in sms.providers.values_mut() {
                mask_non_empty_partial(&mut cfg.secret_key);
            }
        }
    }

    if !crate::admin_permission::can_view(ctx, "settings.oauth") {
        all.google_oauth = None;
        all.wechat_oauth = None;
    } else {
        if let Some(g) = all.google_oauth.as_mut() {
            mask_non_empty_partial(&mut g.client_secret);
        }
        if let Some(w) = all.wechat_oauth.as_mut() {
            mask_non_empty_partial(&mut w.app_secret);
        }
    }
}

#[derive(Debug, serde::Deserialize)]
pub struct RevealSettingSecretRequest {
    pub section: String,
    pub field: String,
    #[serde(default)]
    pub sub_key: Option<String>,
}

/// 管理端按需单条查看系统设置/插件密钥明文：先校验对应模块编辑权限，再过管理员 2FA / 登录密码守卫
pub async fn reveal_setting_secret(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Extension(claims): Extension<crate::auth::Claims>,
    Json(req): Json<RevealSettingSecretRequest>,
) -> Result<Response, AppError> {
    let section = req.section.trim();
    let field = req.field.trim();
    let sub = req
        .sub_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    enum PluginSecretSource {
        Config,
        VolcEnhanceKey,
        HubJoinCode,
        UpstreamAssetApiKey,
        Sql(&'static str),
    }

    enum RevealTarget<'a> {
        Core {
            perm_key: &'static str,
            db_key: &'static str,
            json_field: Option<&'static str>,
        },
        Plugin {
            plugin_name: &'a str,
            source: PluginSecretSource,
        },
    }

    let target = match (section, field) {
        ("payment_wechat", "api_v3_key") => RevealTarget::Core { perm_key: "settings.payment", db_key: "payment_wechat", json_field: Some("api_v3_key") },
        ("payment_wechat", "private_key") => RevealTarget::Core { perm_key: "settings.payment", db_key: "payment_wechat", json_field: Some("private_key") },
        ("payment_alipay", "private_key") => RevealTarget::Core { perm_key: "settings.payment", db_key: "payment_alipay", json_field: Some("private_key") },
        ("payment_stripe", "secret_key") => RevealTarget::Core { perm_key: "settings.payment", db_key: "payment_stripe", json_field: Some("secret_key") },
        ("payment_stripe", "webhook_secret") => RevealTarget::Core { perm_key: "settings.payment", db_key: "payment_stripe", json_field: Some("webhook_secret") },
        ("payment_infini", "merchant_private_key") => RevealTarget::Core { perm_key: "settings.payment", db_key: "payment_infini", json_field: Some("merchant_private_key") },
        ("payment_infini", "webhook_secret") => RevealTarget::Core { perm_key: "settings.payment", db_key: "payment_infini", json_field: Some("webhook_secret") },
        ("payment_anyway", "api_key") => RevealTarget::Core { perm_key: "settings.payment", db_key: "payment_anyway", json_field: Some("api_key") },
        ("payment_hyperbc", "merchant_private_key") => RevealTarget::Core { perm_key: "settings.payment", db_key: "payment_hyperbc", json_field: Some("merchant_private_key") },
        ("payment_allinpay", "merchant_private_key") => RevealTarget::Core { perm_key: "settings.payment", db_key: "payment_allinpay", json_field: Some("merchant_private_key") },
        ("payment_lakala", "merchant_private_key") => RevealTarget::Core { perm_key: "settings.payment", db_key: "payment_lakala", json_field: Some("merchant_private_key") },
        ("payment_antom", "merchant_private_key") => RevealTarget::Core { perm_key: "settings.payment", db_key: "payment_antom", json_field: Some("merchant_private_key") },
        ("storage", "secret_key") => RevealTarget::Core { perm_key: "settings.database", db_key: "storage_settings", json_field: None },
        ("smtp", "password") => RevealTarget::Core { perm_key: "settings.message_notification", db_key: "smtp_settings", json_field: Some("password") },
        ("sms", "secret_key") => RevealTarget::Core { perm_key: "settings.message_notification", db_key: "sms_settings", json_field: None },
        ("google_oauth", "client_secret") => RevealTarget::Core { perm_key: "settings.oauth", db_key: "google_oauth", json_field: Some("client_secret") },
        ("wechat_oauth", "app_secret") => RevealTarget::Core { perm_key: "settings.oauth", db_key: "wechat_oauth", json_field: Some("app_secret") },
        ("tencent_enhance", "secret_key") => RevealTarget::Plugin { plugin_name: "tencent_enhance", source: PluginSecretSource::Config },
        ("content_security", "secret_key") => RevealTarget::Plugin { plugin_name: "content_security", source: PluginSecretSource::Config },
        ("data_sync", "peer_request_secret" | "subsite_api_key") => RevealTarget::Plugin { plugin_name: "data_sync", source: PluginSecretSource::Config },
        (sec @ ("plugin_storage" | "plugin_moderation"), fk)
            if (sec == "plugin_storage"
                && crate::services::object_store::StoreKind::is_plugin_secret_field(fk))
                || (sec == "plugin_moderation" && fk == "volc_secret_key") =>
        {
            let p = sub.ok_or_else(|| AppError::BadRequest("缺少插件标识 sub_key".to_string()))?;
            if p.len() > 64 || !p.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_')) {
                return Err(AppError::BadRequest("非法插件标识".to_string()));
            }
            RevealTarget::Plugin { plugin_name: p, source: PluginSecretSource::Config }
        }
        ("volcengine_enhance", "api_key") => RevealTarget::Plugin { plugin_name: "volcengine_enhance", source: PluginSecretSource::VolcEnhanceKey },
        ("hub_connector", "join_code") => RevealTarget::Plugin { plugin_name: "hub_connector", source: PluginSecretSource::HubJoinCode },
        ("data_sync_key", "secret") => RevealTarget::Plugin { plugin_name: "data_sync", source: PluginSecretSource::Sql("SELECT COALESCE(secret, '') FROM data_sync_keys WHERE id = ?") },
        ("volc_ark_account", "access_key") => RevealTarget::Plugin { plugin_name: "volcengine_ark_monitor", source: PluginSecretSource::Sql("SELECT COALESCE(access_key, '') FROM ark_accounts WHERE id = ?") },
        ("volc_ark_account", "secret_key") => RevealTarget::Plugin { plugin_name: "volcengine_ark_monitor", source: PluginSecretSource::Sql("SELECT COALESCE(secret_key, '') FROM ark_accounts WHERE id = ?") },
        ("volc_ark_binding", "api_key") => RevealTarget::Plugin { plugin_name: "volcengine_ark_monitor", source: PluginSecretSource::Sql("SELECT COALESCE(api_key, '') FROM ark_endpoint_bindings WHERE id = ?") },
        ("comfyui_bridge", "auth_header") => RevealTarget::Plugin { plugin_name: "comfyui_bridge", source: PluginSecretSource::Sql("SELECT COALESCE(auth_header, '') FROM comfyui_servers WHERE id = ?") },
        ("upstream_asset_relay", "volc_sk") => RevealTarget::Plugin { plugin_name: "upstream_asset_relay", source: PluginSecretSource::Sql("SELECT COALESCE(volc_sk, '') FROM upstream_asset_bindings WHERE id = ?") },
        ("upstream_asset_relay", "asset_api_key") => RevealTarget::Plugin { plugin_name: "upstream_asset_relay", source: PluginSecretSource::UpstreamAssetApiKey },
        ("tkeapi_model_source", "account_api_key") => RevealTarget::Plugin { plugin_name: "tkeapi_model_source", source: PluginSecretSource::Sql("SELECT COALESCE(account_api_key, '') FROM tkeapi_model_sources WHERE id = ?") },
        ("tkeapi_model_source", "llm_api_key") => RevealTarget::Plugin { plugin_name: "tkeapi_model_source", source: PluginSecretSource::Sql("SELECT COALESCE(llm_api_key, '') FROM tkeapi_model_sources WHERE id = ?") },
        _ => return Err(AppError::BadRequest("不支持读取该配置字段明文".to_string())),
    };

    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    match target {
        RevealTarget::Core { perm_key, .. } => require_edit(&ctx, perm_key)?,
        RevealTarget::Plugin { plugin_name, .. } => {
            require_edit(&ctx, &format!("plugins|plugin:{plugin_name}"))?;
        }
    }

    crate::api::auth::check_admin_sensitive_guard(&state, &claims.sub, &headers, None).await?;

    let parse_record_id = || -> Result<i64, AppError> {
        sub.and_then(|s| s.parse::<i64>().ok())
            .ok_or_else(|| AppError::BadRequest("缺少或非法的记录 ID sub_key".to_string()))
    };

    let plain: String = match target {
        RevealTarget::Core { db_key, json_field: Some(field_name), .. } => {
            let raw = get_setting::<serde_json::Value>(&state, db_key, serde_json::Value::Null)
                .await?
                .get(field_name)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            crate::auth::upstream_crypto::decrypt_secret(&raw)
        }
        RevealTarget::Core { db_key, .. } if section == "storage" => {
            let mut st = get_setting::<Option<StorageSettings>>(&state, db_key, None).await?;
            if let Some(s) = st.as_mut() {
                s.ensure_legacy_migrated();
            }
            st.and_then(|s| match sub {
                Some(pid) => s.find_profile(pid).map(|p| p.secret_key.clone()),
                None => s.default_profile().map(|p| p.secret_key.clone()),
            })
            .unwrap_or_default()
        }
        RevealTarget::Core { db_key, .. } => {
            let mut sms = get_setting::<Option<SmsSettings>>(&state, db_key, None).await?;
            if let Some(s) = sms.as_mut() {
                s.ensure_legacy_migrated();
            }
            sms.map(|s| match sub {
                Some(prov) => s
                    .providers
                    .get(prov)
                    .map(|c| c.secret_key.clone())
                    .unwrap_or(s.secret_key),
                None => s.secret_key,
            })
            .unwrap_or_default()
        }
        RevealTarget::Plugin { plugin_name, source } => match source {
            PluginSecretSource::Config => {
                crate::api::plugins::manager::load_plugin_configs_pub(&state, plugin_name)
                    .await
                    .unwrap_or_default()
                    .get(field)
                    .cloned()
                    .unwrap_or_default()
            }
            PluginSecretSource::VolcEnhanceKey => {
                let cfgs = crate::api::plugins::manager::load_plugin_configs_pub(&state, "volcengine_enhance")
                    .await
                    .unwrap_or_default();
                let keys = cfgs
                    .get("keys")
                    .and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(s).ok())
                    .unwrap_or_default();
                match sub {
                    Some(cid) => keys
                        .iter()
                        .find(|item| item.get("id").and_then(|v| v.as_str()) == Some(cid))
                        .and_then(|item| item.get("api_key").and_then(|v| v.as_str()))
                        .map(str::to_string)
                        .or_else(|| (cid == "default").then(|| cfgs.get("api_key").cloned()).flatten()),
                    None => keys
                        .first()
                        .and_then(|item| item.get("api_key").and_then(|v| v.as_str()))
                        .map(str::to_string)
                        .or_else(|| cfgs.get("api_key").cloned()),
                }
                .unwrap_or_default()
            }
            PluginSecretSource::HubJoinCode => {
                let cfgs = crate::api::plugins::manager::load_plugin_configs_pub(&state, "hub_connector")
                    .await
                    .unwrap_or_default();
                cfgs.get("cluster_state")
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                    .and_then(|v| {
                        v.get("join_code")
                            .and_then(|s| s.as_str())
                            .filter(|s| !s.is_empty())
                            .or_else(|| v.get("token").and_then(|s| s.as_str()))
                            .map(str::to_string)
                    })
                    .unwrap_or_default()
            }
            PluginSecretSource::UpstreamAssetApiKey => {
                let id = parse_record_id()?;
                let raw: Option<String> = sqlx::query_scalar(
                    &state.db.format_query("SELECT COALESCE(config_json, '{}') FROM upstream_asset_bindings WHERE id = ?"),
                )
                .bind(id)
                .fetch_optional(&state.db.pool)
                .await?;
                raw.and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                    .and_then(|v| v.get("asset_api_key").and_then(|k| k.as_str()).map(str::to_string))
                    .unwrap_or_default()
            }
            PluginSecretSource::Sql(sql) => {
                let id = parse_record_id()?;
                sqlx::query_scalar::<_, String>(&state.db.format_query(sql))
                    .bind(id)
                    .fetch_optional(&state.db.pool)
                    .await?
                    .unwrap_or_default()
            }
        },
    };

    Ok((
        StatusCode::OK,
        [(header::CACHE_CONTROL, "no-store"), (header::PRAGMA, "no-cache")],
        Json(serde_json::json!({ "value": plain })),
    )
        .into_response())
}

fn require_settings_fields(ctx: &AdminContext, req: &UpdateSettingsRequest) -> AppResult<()> {
    if req.site.is_some()
        || req.login.is_some()
        || req.registration.is_some()
        || req.agreement.is_some()
        || req.menu_config.is_some()
        || req.relay.is_some()
    {
        require_edit(ctx, "settings.basic")?;
    }
    if req.currency.is_some()
        || req.payment_wechat.is_some()
        || req.payment_alipay.is_some()
        || req.payment_stripe.is_some()
        || req.payment_hyperbc.is_some()
        || req.payment_allinpay.is_some()
        || req.payment_lakala.is_some()
        || req.payment_anyway.is_some()
        || req.payment_infini.is_some()
        || req.payment_antom.is_some()
        || req.payment_channels_ui.is_some()
        || req.invoices.is_some()
        || req.recharge_promotions.is_some()
    {
        require_edit(ctx, "settings.payment")?;
    }
    if req.smtp.is_some() || req.sms.is_some() || req.notification.is_some() {
        require_edit(ctx, "settings.message_notification")?;
    }
    if req.google_oauth.is_some() || req.wechat_oauth.is_some() {
        require_edit(ctx, "settings.oauth")?;
    }
    if req.storage.is_some() || req.log_cleanup.is_some() {
        require_edit(ctx, "settings.database")?;
    }
    if let Some(v) = &req.marketing {
        let only_redemption = v
            .as_object()
            .is_some_and(|o| o.len() == 1 && o.contains_key("enable_redemption"));
        require_edit(
            ctx,
            if only_redemption {
                "marketing.redemptions"
            } else {
                "marketing.registration_gifts"
            },
        )?;
    }
    Ok(())
}

fn list_has_entry(items: &[String]) -> bool {
    items.iter().any(|s| !s.trim().is_empty())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ParsedIpRange {
    V4(u32, u32),
    V6(u128, u128),
}

fn canonical_ip_addr(ip: std::net::IpAddr) -> std::net::IpAddr {
    match ip {
        std::net::IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                std::net::IpAddr::V4(v4)
            } else {
                std::net::IpAddr::V6(v6)
            }
        }
        v4 => v4,
    }
}

pub(super) fn parse_ip_or_cidr_range(raw: &str) -> Option<ParsedIpRange> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some((ip_part, mask_part)) = s.split_once('/') {
        let net_ip = canonical_ip_addr(ip_part.trim().parse().ok()?);
        let prefix_len: u8 = mask_part.trim().parse().ok()?;
        match net_ip {
            std::net::IpAddr::V4(v4) => {
                if prefix_len > 32 {
                    return None;
                }
                let mask = if prefix_len == 0 {
                    0
                } else {
                    u32::MAX.checked_shl(32 - prefix_len as u32).unwrap_or(0)
                };
                let start = u32::from(v4) & mask;
                let end = start | (!mask);
                Some(ParsedIpRange::V4(start, end))
            }
            std::net::IpAddr::V6(v6) => {
                if prefix_len > 128 {
                    return None;
                }
                let mask = if prefix_len == 0 {
                    0
                } else {
                    u128::MAX.checked_shl(128 - prefix_len as u32).unwrap_or(0)
                };
                let start = u128::from(v6) & mask;
                let end = start | (!mask);
                Some(ParsedIpRange::V6(start, end))
            }
        }
    } else {
        let addr = canonical_ip_addr(s.parse().ok()?);
        match addr {
            std::net::IpAddr::V4(v4) => {
                let n = u32::from(v4);
                Some(ParsedIpRange::V4(n, n))
            }
            std::net::IpAddr::V6(v6) => {
                let n = u128::from(v6);
                Some(ParsedIpRange::V6(n, n))
            }
        }
    }
}

fn ip_range_contains(outer: ParsedIpRange, inner: ParsedIpRange) -> bool {
    match (outer, inner) {
        (ParsedIpRange::V4(o_start, o_end), ParsedIpRange::V4(i_start, i_end)) => {
            o_start <= i_start && i_end <= o_end
        }
        (ParsedIpRange::V6(o_start, o_end), ParsedIpRange::V6(i_start, i_end)) => {
            o_start <= i_start && i_end <= o_end
        }
        _ => false,
    }
}

fn canonicalize_ip_or_cidr_entry(raw: &str) -> String {
    let s = raw.trim();
    if let Some((ip_part, mask_part)) = s.split_once('/') {
        if let (Ok(net_ip), Ok(prefix_len)) = (
            ip_part.trim().parse::<std::net::IpAddr>(),
            mask_part.trim().parse::<u8>(),
        ) {
            if let std::net::IpAddr::V4(v4) = canonical_ip_addr(net_ip) {
                if prefix_len <= 32 {
                    let mask = if prefix_len == 0 {
                        0
                    } else {
                        u32::MAX.checked_shl(32 - prefix_len as u32).unwrap_or(0)
                    };
                    let masked = std::net::Ipv4Addr::from(u32::from(v4) & mask);
                    return format!("{masked}/{prefix_len}");
                }
            }
        }
    }
    s.to_string()
}

fn parse_and_check_self_overlap<'a>(
    items: &'a [String],
    list_label: &str,
) -> AppResult<Vec<(&'a str, ParsedIpRange)>> {
    let mut parsed: Vec<(&'a str, ParsedIpRange)> = Vec::new();
    for raw in items {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let range = parse_ip_or_cidr_range(trimmed).ok_or_else(|| {
            AppError::BadRequest(format!("{list_label}中存在格式无效的 IP 或网段：{trimmed}"))
        })?;
        if let Some((existing_raw, existing_range)) = parsed.iter().find(|(_, existing_range)| {
            *existing_range == range
                || ip_range_contains(*existing_range, range)
                || ip_range_contains(range, *existing_range)
        }) {
            if *existing_range == range {
                return Err(AppError::BadRequest(format!(
                    "{list_label}中存在重复的 IP 或网段：「{existing_raw}」与「{trimmed}」"
                )));
            }
            return Err(AppError::BadRequest(format!(
                "{list_label}中存在包含冗余的规则：「{existing_raw}」与「{trimmed}」（同一列表内无需同时配置大网段与子网/单 IP）"
            )));
        }
        parsed.push((trimmed, range));
    }
    Ok(parsed)
}

fn validate_site_ip_lists(site: &SiteSettings) -> AppResult<()> {
    if site.ip_whitelist_enabled && !list_has_entry(&site.ip_whitelist) {
        return Err(AppError::BadRequest(
            "已开启注册 IP 白名单，请至少填写一条 IP 或网段".to_string(),
        ));
    }
    let black_ranges = parse_and_check_self_overlap(&site.ip_blacklist, "注册 IP 黑名单")?;
    let white_ranges = parse_and_check_self_overlap(&site.ip_whitelist, "注册 IP 白名单")?;

    // 黑白名单之间：完全相同的 IP 或完全相同的 CIDR 网段严格互斥；不同粒度子网允许共存并按最长掩码（LPM）优先匹配
    for (b_raw, b_range) in &black_ranges {
        if let Some((w_raw, _)) = white_ranges.iter().find(|(_, w_range)| *b_range == *w_range) {
            return Err(AppError::BadRequest(format!(
                "注册 IP 黑白名单互斥：黑名单「{b_raw}」与白名单「{w_raw}」表示完全相同的 IP 或网段，不能同时出现"
            )));
        }
    }
    Ok(())
}

/// 与前端 `KNOWN_NON_ADMIN_ENTRIES` 及系统路由对齐的保留路径，防止管理员误将安全地址设为公开/用户路由而自锁后台
const RESERVED_ADMIN_PATHS: &[&str] = &[
    "api",
    "v1",
    "v1beta",
    "v2",
    "v3",
    "mcp",
    "kling",
    "anthropic",
    "compatible",
    "compatible-mode",
    "compatible-api",
    "text-to-video",
    "image-to-video",
    "omni-video",
    "draft-to-video",
    "tasks",
    "ent",
    "portal",
    "portal-pro",
    "portal-root",
    "portal-about",
    "portal-contact",
    "portal-lang",
    "portal-devdocs",
    "portal-blog",
    "portal-md",
    "portal-published",
    "home",
    "home-pro",
    "devdocs",
    "blog",
    "articles",
    "zh",
    "zh-tw",
    "en",
    "ja",
    "ko",
    "vi",
    "assets",
    "assets-intl",
    "static",
    "__tb_fe_runtime",
    "login",
    "register",
    "forgot-password",
    "legal",
    "privacy",
    "terms",
    "offers",
    "credits",
    "orders",
    "promo",
    "docs",
    "docs-api",
    "models",
    "model-marketplace",
    "playground",
    "playground-2026",
    "dashboard",
    "apikeys",
    "tokens",
    "logs",
    "task-logs",
    "wallet",
    "profile",
    "tickets",
    "support",
    "teams",
    "my-team",
    "team-marketing",
    "affiliate",
    "invoices",
    "advanced-marketing",
    "merchant-center",
    "merchant-application",
    "merchant-pay",
    "file-library",
    "files",
    "api-hosting",
    "hosting",
    "ark-video-monitor",
    "oauth",
    "contact",
    "users",
    "admins",
    "channels",
    "redemptions",
    "user-levels",
    "admin-groups",
    "finance",
    "settings",
    "payment-settings",
    "message-notification",
    "oauth-settings",
    "marketing",
    "about",
    "plugins",
    "index.html",
];

fn validate_new_admin_path(path: &str) -> AppResult<()> {
    if path.len() > 64
        || !path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(AppError::BadRequest(
            "管理后台访问路径仅支持 1-64 位字母、数字、下划线和中划线".to_string(),
        ));
    }
    let lower = path.to_ascii_lowercase();
    if RESERVED_ADMIN_PATHS.contains(&lower.as_str()) {
        return Err(AppError::BadRequest(
            "该路径为系统保留路由，请更换其他安全路径名称".to_string(),
        ));
    }
    Ok(())
}

fn merge_and_validate_site_patch(
    current: &SiteSettings,
    patch: &serde_json::Value,
) -> AppResult<SiteSettings> {
    let mut merged = merge_patch(current, patch)?;
    let raw_mode = merged.site_mode.trim().to_ascii_lowercase();
    merged.site_mode = match raw_mode.as_str() {
        "" | crate::models::settings::SITE_MODE_NORMAL => {
            crate::models::settings::SITE_MODE_NORMAL.to_string()
        }
        crate::models::settings::SITE_MODE_CARD_POOL => {
            crate::models::settings::SITE_MODE_CARD_POOL.to_string()
        }
        _ => {
            return Err(AppError::BadRequest(
                "站点运营模式仅支持常规运营模式 (normal) 或卡池模式 (card_pool)".to_string(),
            ));
        }
    };
    merged.admin_path = merged.admin_path.trim().trim_matches('/').to_string();
    if merged.admin_path.is_empty() {
        return Err(AppError::BadRequest(
            "管理后台访问路径不能为空".to_string(),
        ));
    }
    let current_admin_path = current.admin_path.trim().trim_matches('/');
    if merged.admin_path != current_admin_path {
        validate_new_admin_path(&merged.admin_path)?;
    }
    if patch.get("ip_whitelist").is_none()
        && merged.ip_whitelist_enabled
        && !list_has_entry(&merged.ip_whitelist)
    {
        merged.ip_whitelist = crate::models::settings::default_registration_ip_whitelist();
    }
    merged.ip_blacklist = merged
        .ip_blacklist
        .iter()
        .map(|s| canonicalize_ip_or_cidr_entry(s))
        .filter(|s| !s.is_empty())
        .collect();
    merged.ip_whitelist = merged
        .ip_whitelist
        .iter()
        .map(|s| canonicalize_ip_or_cidr_entry(s))
        .filter(|s| !s.is_empty())
        .collect();
    validate_site_ip_lists(&merged)?;
    Ok(merged)
}

fn validate_registration_settings(reg: &RegistrationSettings) -> AppResult<()> {
    if reg.email_whitelist_enabled && !list_has_entry(&reg.email_whitelist) {
        return Err(AppError::BadRequest(
            "已开启邮箱白名单，请至少填写一个允许的邮箱域名".to_string(),
        ));
    }
    if reg.ip_rate_limit_enabled {
        if reg.ip_daily_limit < 1 || reg.ip_window_days < 1 || reg.ip_window_limit < 1 {
            return Err(AppError::BadRequest(
                "IP 注册限制的每日上限、周期天数与周期上限均须大于等于 1".to_string(),
            ));
        }
        if reg.ip_window_limit < reg.ip_daily_limit {
            return Err(AppError::BadRequest(format!(
                "IP 注册限制配置不合理：{} 天内最多注册个数（{}）不能小于每日最多注册个数（{}）",
                reg.ip_window_days, reg.ip_window_limit, reg.ip_daily_limit
            )));
        }
    }
    Ok(())
}

pub async fn update_settings(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Extension(claims): Extension<crate::auth::Claims>,
    Extension(ctx): Extension<AdminContext>,
    Json(request): Json<UpdateSettingsRequest>,
) -> AppResult<Json<AllSettings>> {
    require_settings_fields(&ctx, &request)?;
    // 原子预校验敏感变更（全站统计脚本 / 后台入口 / 弱化 2FA），全部通过后再落库，避免部分写入
    let pending_site = if let Some(v) = request.site.as_ref() {
        let current =
            get_setting::<SiteSettings>(&state, "site_settings", default_site_settings()).await?;
        let saved = merge_and_validate_site_patch(&current, v)?;
        if !ctx.is_super_admin && saved.analytics_js != current.analytics_js {
            return Err(AppError::Forbidden(
                "仅超级管理员可修改全局统计脚本".to_string(),
            ));
        }
        let current_admin_path = current.admin_path.trim().trim_matches('/');
        let admin_path_changed = saved.admin_path != current_admin_path;
        let sensitive = saved.analytics_js != current.analytics_js || admin_path_changed;
        Some((saved, sensitive, admin_path_changed))
    } else {
        None
    };
    let pending_login = if let Some(v) = request.login.as_ref() {
        let current =
            get_setting::<LoginSettings>(&state, "login_settings", default_login_settings())
                .await?;
        let mut next: LoginSettings = merge_patch(&current, v)?;
        next.totp_sudo_minutes = next.effective_totp_sudo_minutes();
        let patch_touches_recovery = v.as_object().is_some_and(|obj| {
            obj.contains_key("enable_mobile_password_recovery")
                || obj.contains_key("enable_email_password_recovery")
                || obj.contains_key("enable_totp_password_recovery")
                || (obj.contains_key("enable_totp") && next.has_explicit_password_recovery())
        });
        let actions_weakened = current
            .totp_enforced_actions
            .iter()
            .any(|action| !next.totp_enforced_actions.iter().any(|n| n == action));
        let weakened = (current.enable_totp && !next.enable_totp)
            || (current.resolved_totp_policy() == "enforce"
                && next.resolved_totp_policy() != "enforce")
            || (current.enforce_admin_totp && !next.enforce_admin_totp)
            || (next.effective_totp_sudo_minutes() > current.effective_totp_sudo_minutes())
            || actions_weakened;
        Some((next, weakened, patch_touches_recovery))
    } else {
        None
    };

    let needs_totp = pending_site.as_ref().is_some_and(|(_, s, _)| *s)
        || pending_login.as_ref().is_some_and(|(_, w, _)| *w);
    if needs_totp {
        crate::api::auth::check_admin_sensitive_guard(&state, &claims.sub, &headers, None)
            .await?;
    }

    let mut currency_or_site_changed = false;
    let mut admin_path_changed = false;
    if let Some((saved, _, path_changed)) = pending_site {
        save_setting(&state, "site_settings", &saved).await?;
        crate::relay::relay_settings::put_cached_site_timezones(&saved);
        notify_schedule_changed();
        currency_or_site_changed = true;
        admin_path_changed = path_changed;
    }
    if let Some(mut v) = request.currency {
        // 符号 / 单位由货币目录决定，辅助货币由汇率推导，均不接受客户端写入
        if let Some(obj) = v.as_object_mut() {
            for key in ["currency_symbol", "currency_unit", "auxiliary_currencies"] {
                obj.remove(key);
            }
        }
        let fx_in_patch = v.get("fx").is_some();
        let mut prev =
            get_setting(&state, "currency_settings", default_currency_settings()).await?;
        crate::services::fx_rates::seed_legacy_auxiliary(&mut prev);
        let mut next = merge_patch(&prev, &v)?;
        crate::services::fx_rates::normalize_currency_settings(&prev, &mut next, fx_in_patch)
            .map_err(AppError::BadRequest)?;
        save_setting(&state, "currency_settings", &next).await?;
        crate::relay::relay_settings::put_cached_currency_settings(next);
        currency_or_site_changed = true;
        tokio::spawn(
            crate::api::plugins::tkeapi_model_source::resale::reconcile_all_sources_from_cached_snapshots(
                state.clone(),
            ),
        );
    }
    let mut sync_reg_password_recovery: Option<bool> = None;
    if let Some((next_login, _, touches_recovery)) = pending_login {
        if touches_recovery {
            sync_reg_password_recovery =
                Some(next_login.effective_password_recovery(false).any_enabled());
        }
        save_setting(&state, "login_settings", &next_login).await?;
        crate::auth::totp::set_totp_sudo_window_minutes(next_login.effective_totp_sudo_minutes());
    }
    if let Some(v) = request.registration.as_ref() {
        let current = get_setting::<RegistrationSettings>(
            &state,
            "registration_settings",
            default_registration_settings(),
        )
        .await?;
        let mut merged: RegistrationSettings = merge_patch(&current, v)?;
        if let Some(flag) = sync_reg_password_recovery {
            merged.enable_password_recovery = flag;
        }
        validate_registration_settings(&merged)?;
        save_setting(&state, "registration_settings", &merged).await?;
    } else if let Some(flag) = sync_reg_password_recovery {
        let mut current = get_setting::<RegistrationSettings>(
            &state,
            "registration_settings",
            default_registration_settings(),
        )
        .await?;
        if current.enable_password_recovery != flag {
            current.enable_password_recovery = flag;
            save_setting(&state, "registration_settings", &current).await?;
        }
    }
    if let Some(v) = request.smtp {
        merge_and_save_setting(&state, "smtp_settings", &v, default_smtp_settings()).await?;
    }
    // 短信余额提醒开关与余额模板 ID 跨配置校验（保存前合并预览，避免开了却发不了）
    let mut pending_sms_save: Option<SmsSettings> = None;
    if request.sms.is_some() || request.notification.is_some() {
        let current_sms =
            get_setting::<SmsSettings>(&state, "sms_settings", default_sms_settings()).await?;
        let current_notif = get_setting::<crate::models::NotificationSettings>(
            &state,
            "notification_settings",
            crate::models::NotificationSettings::default(),
        )
        .await?;
        let effective_sms = match &request.sms {
            Some(v) => resolve_merged_sms_settings(&current_sms, v)?,
            None => current_sms,
        };
        let effective_notif = match &request.notification {
            Some(v) => merge_patch(&current_notif, v)?,
            None => current_notif,
        };
        crate::services::sms::ensure_balance_sms_config(
            effective_notif.sms_balance_notification,
            &effective_sms,
        )?;
        if request.sms.is_some() {
            pending_sms_save = Some(effective_sms);
        }
    }
    if let Some(sms_to_save) = pending_sms_save {
        save_setting(&state, "sms_settings", &sms_to_save).await?;
    }
    if let Some(v) = request.marketing {
        let current = get_setting::<MarketingSettings>(
            &state,
            "marketing_settings",
            default_marketing_settings(),
        )
        .await?;
        let mut effective = merge_patch(&current, &v)?;
        validate_and_normalize_marketing_settings(&state, &mut effective).await?;
        save_setting(&state, "marketing_settings", &effective).await?;
    }
    if request.database.is_some() {
        return Err(AppError::BadRequest(
            "数据库连接仅供查看，不能在后台修改。请设置环境变量 DATABASE_URL，或写入数据目录 .database_url 后重启。".to_string(),
        ));
    }
    if let Some(v) = request.payment_wechat {
        merge_and_save_setting::<PaymentWechatSettings>(
            &state,
            "payment_wechat",
            &v,
            Default::default(),
        )
        .await?;
    }
    if let Some(v) = request.payment_alipay {
        merge_and_save_setting::<PaymentAlipaySettings>(
            &state,
            "payment_alipay",
            &v,
            Default::default(),
        )
        .await?;
    }
    if let Some(v) = request.payment_stripe {
        merge_and_save_setting::<PaymentStripeSettings>(
            &state,
            "payment_stripe",
            &v,
            Default::default(),
        )
        .await?;
    }
    if let Some(v) = request.payment_hyperbc {
        merge_and_save_setting::<PaymentHyperbcSettings>(
            &state,
            "payment_hyperbc",
            &v,
            Default::default(),
        )
        .await?;
    }
    if let Some(v) = request.payment_allinpay {
        merge_and_save_setting::<PaymentAllinpaySettings>(
            &state,
            "payment_allinpay",
            &v,
            Default::default(),
        )
        .await?;
    }
    if let Some(v) = request.payment_lakala {
        merge_and_save_setting::<PaymentLakalaSettings>(
            &state,
            "payment_lakala",
            &v,
            Default::default(),
        )
        .await?;
    }
    if let Some(v) = request.payment_anyway {
        merge_and_save_setting::<crate::models::PaymentAnywaySettings>(
            &state,
            "payment_anyway",
            &v,
            Default::default(),
        )
        .await?;
    }
    if let Some(v) = request.payment_infini {
        let current: crate::models::PaymentInfiniSettings =
            get_setting(&state, "payment_infini", Default::default()).await?;
        let config = merge_patch(&current, &v)?;
        if config.enabled && !config.credentials_configured() {
            return Err(AppError::BadRequest("启用 Infini 需要有效的 Key ID、商户私钥和 Webhook Secret".into()));
        }
        save_setting(&state, "payment_infini", &config).await?;
    }
    if let Some(v) = request.payment_antom {
        merge_and_save_setting::<crate::models::PaymentAntomSettings>(
            &state,
            "payment_antom",
            &v,
            Default::default(),
        )
        .await?;
    }
    if let Some(v) = request.payment_channels_ui {
        let parsed_channels = reject_invalid_channel_recharge_limits(&v)?;
        #[cfg(all(plugin_pay, plugin_payment))]
        for item in &parsed_channels {
            if item.id == "artsapi_pay" {
                if (item.enabled || item.is_backup) && artsapi_currencies(&state).await?.is_none() {
                    return Err(AppError::BadRequest("请先保存 ArtsAPI 接入凭证".into()));
                }
                continue;
            }
            if item.is_backup
                && !crate::api::plugins::pay::failover::is_gateway_credentials_ready(
                    &state, &item.id,
                )
                .await
            {
                let channel_label = item
                    .display_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(item.id.as_str());
                return Err(AppError::BadRequest(format!(
                    "请先为「{}」配置完整的网关密钥参数后再开启「作为备用渠道」",
                    channel_label
                )));
            }
        }
        let saved_ui = merge_and_save_setting::<PaymentChannelsUiSettings>(
            &state,
            "payment_channels_ui",
            &v,
            Default::default(),
        )
        .await?;
        #[cfg(all(plugin_pay, plugin_payment))]
        crate::api::plugins::pay::failover::sync_manual_channel_recovery(&state, &saved_ui).await;
    }
    if let Some(v) = request.google_oauth {
        merge_and_save_setting::<GoogleOAuthSettings>(
            &state,
            "google_oauth",
            &v,
            Default::default(),
        )
        .await?;
    }
    if let Some(v) = request.wechat_oauth {
        merge_and_save_setting::<WechatOAuthSettings>(
            &state,
            "wechat_oauth",
            &v,
            Default::default(),
        )
        .await?;
    }
    if let Some(v) = request.agreement.as_ref() {
        merge_and_save_setting(
            &state,
            "agreement_settings",
            v,
            default_agreement_settings(),
        )
        .await?;
    }
    if request.site.is_some() || request.agreement.is_some() {
        let _ = crate::api::legal::ensure_legal_static_files(&state).await;
    }
    if let Some(v) = request.storage {
        let current = get_setting::<StorageSettings>(
            &state,
            "storage_settings",
            StorageSettings::default(),
        )
        .await?;
        let merged = resolve_merged_storage_settings(&current, &v)?;
        ensure_storage_plugins_enabled(&state, &current, &merged).await?;
        ensure_removed_storage_profiles_unused(&state, &current, &merged).await?;
        save_setting(&state, "storage_settings", &merged).await?;
    }
    if let Some(v) = request.log_cleanup {
        merge_and_save_setting::<LogCleanupSettings>(
            &state,
            "log_cleanup_settings",
            &v,
            Default::default(),
        )
        .await?;
        notify_schedule_changed();
    }
    if let Some(v) = request.menu_config {
        merge_and_save_setting(
            &state,
            "menu_config_settings",
            &v,
            default_menu_config_settings(),
        )
        .await?;
    }
    if let Some(v) = request.notification {
        let saved = merge_and_save_setting(
            &state,
            "notification_settings",
            &v,
            crate::models::NotificationSettings::default(),
        )
        .await?;
        crate::relay::relay_settings::put_cached_notification_settings(saved);
    }
    if let Some(v) = request.relay {
        let saved = save_relay_settings(&state, &v).await?;
        crate::relay::relay_settings::put_cached_relay_settings(saved);
    }
    if let Some(v) = request.invoices {
        let mut saved = merge_and_save_setting::<InvoiceSettings>(
            &state,
            "invoice_settings",
            &v,
            Default::default(),
        )
        .await?;
        saved.clear_placeholder_issuer();
        save_setting(&state, "invoice_settings", &saved).await?;
    }
    if let Some(v) = request.recharge_promotions {
        let parsed: crate::models::RechargePromotionSettings = serde_json::from_value(v)
            .map_err(|e| AppError::BadRequest(format!("充值营销活动配置格式错误: {}", e)))?;
        crate::models::validate_recharge_promotions(&parsed).map_err(AppError::BadRequest)?;
        let existing = load_recharge_promotions_with_stats(&state).await?;
        for old_c in &existing.campaigns {
            let new_opt = parsed
                .campaigns
                .iter()
                .find(|c| c.id.trim() == old_c.id.trim());
            if new_opt.is_none() {
                // 删除活动硬核门禁：后端实时直接查库，确保从未有任何充值流水命中成功过
                let marker = format!("%, 活动ID: {})", old_c.id.trim());
                let actual_granted_cnt: i64 = sqlx::query_scalar(
                    &state.db.format_query(
                        "SELECT COUNT(*)::bigint FROM recharge_records \
                         WHERE wallet_type = 'gift' AND remark LIKE ?",
                    ),
                )
                .bind(&marker)
                .fetch_one(&state.db.pool)
                .await
                .unwrap_or(0);

                if actual_granted_cnt > 0 || old_c.granted_count > 0 {
                    let cnt = actual_granted_cnt.max(old_c.granted_count);
                    return Err(AppError::BadRequest(format!(
                        "活动「{}」已产生赠送金流水（已赠 {} 笔），为保障财务对账不可删除，可将其停用",
                        old_c.name, cnt
                    )));
                }
            }
        }
        save_setting(&state, "recharge_promotions", &parsed).await?;
    }

    if currency_or_site_changed {
        crate::api::plugins::notify_marketplace_data_changed(&state).await;
    }
    if admin_path_changed {
        // 1. 全量吊销历史管理员会话与代入会话（配合 JWT admin_entry_hash 双保险，同时封堵 A->B->A 回切旧 Token 重放）
        let admin_ids: Vec<String> = sqlx::query_scalar(&state.db.format_query(
            "UPDATE users SET password_changed_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP WHERE role = 'admin' RETURNING id",
        ))
        .fetch_all(&state.db.pool)
        .await?;
        for admin_id in &admin_ids {
            crate::auth::totp::revoke_totp_sudo_session(admin_id);
        }
        // 2. 清空所有尚未完成的管理端 2FA 登录票据，阻断旧入口半程登录继续完成
        crate::auth::totp::revoke_all_admin_totp_login_tickets();
        // 3. 轮换随机管理端 API 路由前缀（未受 ADMIN_API_SEGMENT 锁定时）
        state.rotate_admin_api_prefix()?;
    }

    let mut all = load_all_settings(&state).await?;
    redact_payment_secrets(&ctx, &mut all);
    // timesystem 固定 UTC，与站点运营/管理展示时区解耦
    all.server_timezone = Some(crate::time_system::TIMESYSTEM_TZ.to_string());
    all.server_time = Some(crate::time_system::utc_naive_string());
    all.admin_api_prefix = Some(state.current_admin_api_prefix().to_string());
    Ok(Json(all))
}

/// 发送测试邮件
pub async fn test_email(
    State(state): State<Arc<AppState>>,
    Json(body): Json<serde_json::Value>,
) -> AppResult<Json<serde_json::Value>> {
    let to = body["to"]
        .as_str()
        .ok_or_else(|| AppError::BadRequest("缺少收件邮箱 to".to_string()))?;
    let smtp =
        get_setting::<SMTPSettings>(&state, "smtp_settings", default_smtp_settings()).await?;
    let svc = crate::services::email::EmailService::new(&smtp)?;
    svc.send_test_email(to).await?;
    Ok(Json(
        serde_json::json!({"success": true, "message": "测试邮件发送成功"}),
    ))
}

/// 发送测试短信
pub async fn test_sms(
    State(state): State<Arc<AppState>>,
    Json(body): Json<serde_json::Value>,
) -> AppResult<Json<serde_json::Value>> {
    let mobile = body["mobile"]
        .as_str()
        .ok_or_else(|| AppError::BadRequest("缺少手机号 mobile".to_string()))?;
    let sms = get_setting::<SmsSettings>(&state, "sms_settings", default_sms_settings()).await?;
    if !sms.credentials_configured() {
        return Err(AppError::BadRequest("请先完善短信通知配置".to_string()));
    }
    let svc = crate::services::sms::SmsService::new(&sms);
    let sent = svc.send_verification_code(mobile, "666666").await?;
    Ok(Json(serde_json::json!({
        "success": true,
        "message": sent.accepted_message(mobile, "测试短信"),
        "serial_no": sent.serial_no,
        "request_id": sent.request_id,
        "phone": sent.phone,
    })))
}

/// 测试发送余额不足提醒（邮件 / 短信）
/// body: { channel: "email"|"sms", to?: email, mobile?: phone, balance?: "88.0000", threshold?: "100.0000",
///         subject?: "...", html?: "..." }
/// — balance/threshold/subject/html 仅邮件用；短信为无变量模板，只传 mobile
pub async fn test_low_balance_notification(
    State(state): State<Arc<AppState>>,
    Json(body): Json<serde_json::Value>,
) -> AppResult<Json<serde_json::Value>> {
    let channel = body["channel"]
        .as_str()
        .unwrap_or("email")
        .to_ascii_lowercase();
    let balance = body["balance"].as_str().unwrap_or("88.0000").to_string();
    let threshold = body["threshold"].as_str().unwrap_or("100.0000").to_string();

    let notif = get_setting::<crate::models::NotificationSettings>(
        &state,
        "notification_settings",
        crate::models::NotificationSettings::default(),
    )
    .await?;

    match channel.as_str() {
        "email" => {
            let to = body["to"]
                .as_str()
                .ok_or_else(|| AppError::BadRequest("缺少收件邮箱 to".to_string()))?;
            let smtp =
                get_setting::<SMTPSettings>(&state, "smtp_settings", default_smtp_settings())
                    .await?;
            if smtp.host.trim().is_empty() || smtp.from_address.trim().is_empty() {
                return Err(AppError::BadRequest(
                    "请先在「邮件通知」中完善 SMTP 配置".to_string(),
                ));
            }
            let subject_tpl = body["subject"]
                .as_str()
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    if notif.low_balance_email_subject.trim().is_empty() {
                        crate::models::default_low_balance_email_subject()
                    } else {
                        notif.low_balance_email_subject.clone()
                    }
                });
            let html_tpl = body["html"]
                .as_str()
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    if notif.low_balance_email_html.trim().is_empty() {
                        crate::models::default_low_balance_email_html()
                    } else {
                        notif.low_balance_email_html.clone()
                    }
                });
            let svc = crate::services::email::EmailService::new(&smtp)?;
            svc.send_low_balance_alert(to, &balance, &threshold, &subject_tpl, &html_tpl)
                .await?;
            Ok(Json(serde_json::json!({
                "success": true,
                "message": "余额提醒测试邮件已发送"
            })))
        }
        "sms" => {
            let mobile = body["mobile"]
                .as_str()
                .ok_or_else(|| AppError::BadRequest("缺少手机号 mobile".to_string()))?;
            let sms =
                get_setting::<SmsSettings>(&state, "sms_settings", default_sms_settings()).await?;
            if !sms.credentials_configured() {
                return Err(AppError::BadRequest(
                    "请先在「短信通知」中完善短信配置".to_string(),
                ));
            }
            crate::services::sms::ensure_balance_sms_config(true, &sms)?;
            let svc = crate::services::sms::SmsService::new(&sms);
            let sent = svc
                .send_balance_alert(mobile, sms.balance_template_id_effective())
                .await?;
            Ok(Json(serde_json::json!({
                "success": true,
                "message": sent.accepted_message(mobile, "余额提醒测试短信"),
                "serial_no": sent.serial_no,
                "request_id": sent.request_id,
                "phone": sent.phone,
            })))
        }
        "bot" => {
            let platform = body["bot_platform"].as_str().unwrap_or("feishu");
            let webhook_url = body["webhook_url"]
                .as_str()
                .ok_or_else(|| AppError::BadRequest("缺少机器人 Webhook 地址或 Token".to_string()))?;
            let secret = body["secret"].as_str().unwrap_or("");
            let chat_id = body["chat_id"].as_str().unwrap_or("");
            let scene = body["scene"].as_str().unwrap_or("low_balance");

            let site = get_setting::<SiteSettings>(&state, "site_settings", default_site_settings())
                .await?;
            let smtp =
                get_setting::<SMTPSettings>(&state, "smtp_settings", default_smtp_settings())
                    .await?;
            let site_name = if !smtp.from_name.trim().is_empty() {
                smtp.from_name.trim().to_string()
            } else if !site.name.trim().is_empty() {
                site.name.trim().to_string()
            } else {
                "Tkeapi".to_string()
            };

            let text = if scene == "billing_digest" {
                let tpl = body["template"]
                    .as_str()
                    .map(|s| s.to_string())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        if notif.billing_digest_bot_template.trim().is_empty() {
                            crate::models::default_billing_digest_bot_template()
                        } else {
                            notif.billing_digest_bot_template.clone()
                        }
                    });
                crate::models::render_billing_digest_template(
                    &tpl,
                    &site_name,
                    "昨日",
                    "2026-11-05",
                    "12.5000",
                    "128",
                    "64000",
                    &balance,
                )
            } else {
                let tpl = body["template"]
                    .as_str()
                    .map(|s| s.to_string())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        if notif.low_balance_bot_template.trim().is_empty() {
                            crate::models::default_low_balance_bot_template()
                        } else {
                            notif.low_balance_bot_template.clone()
                        }
                    });
                crate::models::render_low_balance_template(&tpl, &site_name, &balance, &threshold)
            };

            crate::services::notification::send_bot_message(
                platform,
                webhook_url,
                secret,
                chat_id,
                &text,
            )
            .await?;

            Ok(Json(serde_json::json!({
                "success": true,
                "message": "机器人测试通知已发送"
            })))
        }
        _ => Err(AppError::BadRequest(
            "channel 仅支持 email、sms 或 bot".to_string(),
        )),
    }
}

pub async fn verify_database(
    State(state): State<Arc<AppState>>,
) -> AppResult<Json<serde_json::Value>> {
    let url = match parse_postgres_url(&state.config.database_url) {
        Some(settings) => build_postgres_url(&settings),
        None => state.config.database_url.clone(),
    };
    match PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .connect(&url)
        .await
    {
        Ok(_) => Ok(Json(
            serde_json::json!({"success": true, "message": "连接成功"}),
        )),
        Err(e) => Ok(Json(
            serde_json::json!({"success": false, "message": format!("连接失败: {}", e)}),
        )),
    }
}

fn format_uptime_zh(secs: i64) -> String {
    let secs = secs.max(0);
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let minutes = (secs % 3_600) / 60;
    if days > 0 {
        format!("{days} 天 {hours} 小时 {minutes} 分钟")
    } else if hours > 0 {
        format!("{hours} 小时 {minutes} 分钟")
    } else {
        format!("{minutes} 分钟")
    }
}

fn cache_hit_pct(hit: i64, read: i64) -> Option<f64> {
    let total = hit.saturating_add(read);
    if total <= 0 {
        None
    } else {
        Some((hit as f64 / total as f64) * 100.0)
    }
}

/// 当前库状态：目录 + pg_stat_database 共享内存快照（按需一次查询，不扫业务表）
#[derive(sqlx::FromRow)]
struct DatabaseInfoRow {
    database_name: String,
    server_version: String,
    started_at_utc: String,
    uptime_secs: i64,
    size_bytes: i64,
    size_pretty: String,
    table_count: i64,
    encoding: String,
    backends: i64,
    max_connections: i64,
    xact_commit: i64,
    xact_rollback: i64,
    blks_hit: i64,
    blks_read: i64,
    deadlocks: i64,
    temp_bytes: i64,
    stats_reset_utc: Option<String>,
}

pub async fn database_info(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<crate::auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    crate::admin_permission::require_admin_view(
        &state,
        &claims,
        "settings.database",
        "无存储设置查看权限",
    )
    .await?;
    let row: DatabaseInfoRow = sqlx::query_as(
        "SELECT \
            current_database() AS database_name, \
            current_setting('server_version') AS server_version, \
            to_char(pg_postmaster_start_time() AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS') AS started_at_utc, \
            EXTRACT(EPOCH FROM (now() - pg_postmaster_start_time()))::bigint AS uptime_secs, \
            s.size_bytes, \
            pg_size_pretty(s.size_bytes) AS size_pretty, \
            (SELECT count(*)::bigint \
               FROM pg_catalog.pg_class c \
               JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
              WHERE n.nspname = 'public' AND c.relkind = 'r') AS table_count, \
            pg_encoding_to_char(d.encoding) AS encoding, \
            st.numbackends::bigint AS backends, \
            current_setting('max_connections')::bigint AS max_connections, \
            st.xact_commit::bigint AS xact_commit, \
            st.xact_rollback::bigint AS xact_rollback, \
            st.blks_hit::bigint AS blks_hit, \
            st.blks_read::bigint AS blks_read, \
            st.deadlocks::bigint AS deadlocks, \
            st.temp_bytes::bigint AS temp_bytes, \
            to_char(st.stats_reset AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS') AS stats_reset_utc \
         FROM pg_catalog.pg_database d \
         CROSS JOIN LATERAL (SELECT pg_database_size(current_database()) AS size_bytes) s \
         JOIN pg_catalog.pg_stat_database st ON st.datname = d.datname \
         WHERE d.datname = current_database()",
    )
    .fetch_one(&state.db.pool)
    .await
    .map_err(|e| AppError::Internal(format!("读取数据库状态失败: {e}")))?;

    let cache_hit = cache_hit_pct(row.blks_hit, row.blks_read);
    let process_uptime_secs = crate::services::runtime_info::process_uptime_secs();

    Ok(Json(serde_json::json!({
        "database_name": row.database_name,
        "server_version": row.server_version,
        "started_at_utc": row.started_at_utc,
        "uptime_secs": row.uptime_secs,
        "uptime": format_uptime_zh(row.uptime_secs),
        "size_bytes": row.size_bytes,
        "size_pretty": row.size_pretty,
        "table_count": row.table_count,
        "encoding": row.encoding,
        "backends": row.backends,
        "max_connections": row.max_connections,
        "xact_commit": row.xact_commit,
        "xact_rollback": row.xact_rollback,
        "cache_hit_pct": cache_hit.map(|v| (v * 10.0).round() / 10.0),
        "deadlocks": row.deadlocks,
        "temp_bytes": row.temp_bytes,
        "temp_pretty": bytes_pretty(row.temp_bytes),
        "stats_reset_utc": row.stats_reset_utc,
        "process_started_at_utc": crate::services::runtime_info::process_started_at_utc(),
        "process_uptime_secs": process_uptime_secs,
        "process_uptime": format_uptime_zh(process_uptime_secs),
        "pool_size": state.db.pool.size(),
        "pool_idle": state.db.pool.num_idle(),
    })))
}

fn bytes_pretty(bytes: i64) -> String {
    const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
    let mut n = bytes.max(0) as f64;
    let mut i = 0;
    while n >= 1024.0 && i < UNITS.len() - 1 {
        n /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{} {}", bytes.max(0), UNITS[0])
    } else {
        format!("{n:.1} {}", UNITS[i])
    }
}

const DB_RESET_CONFIRM: &str = "确认清空当前数据";

fn is_db_reset_confirm(phrase: &str) -> bool {
    phrase.trim() == DB_RESET_CONFIRM
}

pub async fn initialize_database(
    State(state): State<Arc<AppState>>,
    Json(body): Json<serde_json::Value>,
) -> AppResult<Json<serde_json::Value>> {
    let phrase = body.get("confirm").and_then(|v| v.as_str()).unwrap_or("");
    if !is_db_reset_confirm(phrase) {
        return Err(AppError::BadRequest(
            "请输入确认文案：确认清空当前数据".to_string(),
        ));
    }

    let rebuild_err = {
        let mut conn = state
            .db
            .pool
            .acquire()
            .await
            .map_err(|e| AppError::Internal(format!("无法获取数据库连接: {e}")))?;
        let _ = sqlx::query(
            r#"SELECT pg_terminate_backend(pid)
               FROM pg_stat_activity
               WHERE datname = current_database()
                 AND pid <> pg_backend_pid()
                 AND backend_type = 'client backend'"#,
        )
        .execute(&mut *conn)
        .await;
        sqlx::query("DROP SCHEMA IF EXISTS public CASCADE")
            .execute(&mut *conn)
            .await
            .map_err(|e| AppError::Internal(format!("清空数据库失败: {e}")))?;

        let mut rebuild_err = sqlx::query("CREATE SCHEMA public")
            .execute(&mut *conn)
            .await
            .err()
            .map(|e| format!("重建 public schema 失败: {e}"));
        if rebuild_err.is_none() {
            if let Err(e) = sqlx::query("GRANT ALL ON SCHEMA public TO CURRENT_USER")
                .execute(&mut *conn)
                .await
            {
                rebuild_err = Some(format!("授权 schema 失败: {e}"));
            } else {
                let _ = sqlx::query("GRANT ALL ON SCHEMA public TO public")
                    .execute(&mut *conn)
                    .await;
            }
        }
        rebuild_err
    };

    let migrate_err = if rebuild_err.is_none() {
        crate::db::migrations::run_pg(&state.db.pool)
            .await
            .err()
            .map(|e| e.to_string())
    } else {
        rebuild_err
    };

    if migrate_err.is_none() {
        let _ = sync_registration_settings(&state.db, state.config.register_enabled).await;
        crate::config::reseed_encryption_key_anchor_if_auto(&state.config, &state.db).await;
    }
    state.reset_runtime_after_db_wipe().await;

    if let Some(e) = migrate_err {
        return Err(AppError::Internal(format!("重新初始化表结构失败: {e}")));
    }

    Ok(Json(serde_json::json!({
        "success": true,
        "message": "当前数据库已清空并重建表结构。请重新设置超级管理员，流程与全新安装相同。"
    })))
}

pub async fn backup_database(
    State(state): State<Arc<AppState>>,
) -> AppResult<Json<serde_json::Value>> {
    let parsed = match parse_postgres_url(&state.config.database_url) {
        Some(s) => s,
        None => {
            return Ok(Json(serde_json::json!({
                "success": false,
                "message": "当前数据库连接地址无法解析，无法备份"
            })));
        }
    };

    if parsed.host.starts_with('-')
        || parsed.database.starts_with('-')
        || parsed.username.starts_with('-')
    {
        return Ok(Json(serde_json::json!({
            "success": false,
            "message": "不合法的连接参数，拒绝执行备份"
        })));
    }

    let backup_dir = format!("{}/backups", state.config.data_dir);
    if let Err(e) = tokio::fs::create_dir_all(&backup_dir).await {
        return Ok(Json(serde_json::json!({
            "success": false,
            "message": format!("无法创建备份目录: {}", e)
        })));
    }

    let stamp = chrono::Utc::now().format("%Y%m%d_%H%M%S");
    let output_path = format!("{backup_dir}/postgres_{stamp}.sql");
    let host = parsed.host.clone();
    let port = parsed.port.to_string();
    let username = parsed.username.clone();
    let database = parsed.database.clone();
    let password = parsed.password.clone();
    let sslmode = if parsed.ssl_mode {
        "require"
    } else {
        "disable"
    };
    let dump_path = output_path.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut cmd = std::process::Command::new("pg_dump");
        cmd.arg("-h")
            .arg(&host)
            .arg("-p")
            .arg(&port)
            .arg("-U")
            .arg(&username)
            .arg("-d")
            .arg(&database)
            .arg("-f")
            .arg(&dump_path)
            .env("PGSSLMODE", sslmode)
            .env("PGCONNECT_TIMEOUT", "15");
        if !password.is_empty() {
            cmd.env("PGPASSWORD", password);
        }
        cmd.output()
    })
    .await;

    match result {
        Ok(Ok(out)) if out.status.success() => Ok(Json(serde_json::json!({
            "success": true,
            "message": format!("数据库备份成功，保存在 {}", output_path)
        }))),
        Ok(Ok(out)) => {
            let err_str = String::from_utf8_lossy(&out.stderr);
            Ok(Json(serde_json::json!({
                "success": false,
                "message": format!("pg_dump 执行失败: {}", err_str)
            })))
        }
        Ok(Err(e)) => Ok(Json(serde_json::json!({
            "success": false,
            "message": format!("无法启动 pg_dump（需安装 postgresql-client）: {}", e)
        }))),
        Err(e) => Ok(Json(serde_json::json!({
            "success": false,
            "message": format!("备份任务异常: {}", e)
        }))),
    }
}

#[derive(serde::Deserialize)]
pub struct TestStorageConnectionRequest {
    #[serde(default)]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub access_key: Option<String>,
    #[serde(default)]
    pub secret_key: Option<String>,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub bucket: Option<String>,
    #[serde(default)]
    pub path_prefix: Option<String>,
    #[serde(default)]
    pub custom_domain: Option<String>,
    #[serde(flatten)]
    pub storage: StorageSettings,
}

fn is_masked_storage_placeholder(val: &str) -> bool {
    let trimmed = val.trim();
    trimmed == "******" || trimmed.contains("****")
}

fn pick_test_secret(input: Option<&str>, saved: Option<&str>) -> String {
    match input {
        None => saved.unwrap_or_default().trim().to_string(),
        Some(raw) => {
            let trimmed = raw.trim();
            if is_masked_storage_placeholder(trimmed) {
                saved.unwrap_or_default().trim().to_string()
            } else {
                trimmed.to_string()
            }
        }
    }
}

fn pick_test_plain(input: Option<&str>, saved: Option<&str>) -> String {
    match input {
        None => saved.unwrap_or_default().trim().to_string(),
        Some(raw) => raw.trim().to_string(),
    }
}

pub async fn test_storage_connection(
    State(state): State<Arc<AppState>>,
    Json(req): Json<TestStorageConnectionRequest>,
) -> AppResult<Json<serde_json::Value>> {
    use crate::services::object_store::{ObjectStore, StoreKind};
    let has_profile_fields = req.profile_id.as_deref().is_some_and(|s| !s.trim().is_empty())
        || req.access_key.is_some()
        || req.secret_key.is_some()
        || req.bucket.is_some()
        || req.endpoint.is_some();

    let store = if has_profile_fields {
        let saved = crate::relay::tos_persist::load_storage_settings(&state).await;
        let saved_profile = req
            .profile_id
            .as_deref()
            .and_then(|id| saved.as_ref().and_then(|s| s.find_profile(id)));
        let req_provider = pick_test_plain(
            req.provider.as_deref(),
            saved_profile.map(|p| p.provider.as_str()),
        );
        if !req_provider.is_empty() && StoreKind::try_parse(&req_provider).is_none() {
            return Ok(Json(serde_json::json!({
                "success": false,
                "message": format!("不支持的对象存储服务商: {}", req_provider)
            })));
        }
        // 仅当未切换服务商时才允许从已保存配置回填脱敏密钥或省略字段，防止编辑态切换厂商/清空字段时误测旧凭据
        let same_vendor_saved = saved_profile.filter(|p| {
            req_provider.is_empty()
                || p.normalized_provider()
                    .eq_ignore_ascii_case(req_provider.trim())
        });
        let mut profile = StorageProfile {
            id: req.profile_id.clone().unwrap_or_default(),
            name: same_vendor_saved
                .map(|p| p.name.clone())
                .unwrap_or_default(),
            provider: req_provider,
            access_key: pick_test_secret(
                req.access_key.as_deref(),
                same_vendor_saved.map(|p| p.access_key.as_str()),
            ),
            secret_key: pick_test_secret(
                req.secret_key.as_deref(),
                same_vendor_saved.map(|p| p.secret_key.as_str()),
            ),
            endpoint: pick_test_plain(
                req.endpoint.as_deref(),
                same_vendor_saved.map(|p| p.endpoint.as_str()),
            ),
            region: pick_test_plain(
                req.region.as_deref(),
                same_vendor_saved.map(|p| p.region.as_str()),
            ),
            bucket: pick_test_plain(
                req.bucket.as_deref(),
                same_vendor_saved.map(|p| p.bucket.as_str()),
            ),
            path_prefix: pick_test_plain(
                req.path_prefix.as_deref(),
                same_vendor_saved.map(|p| p.path_prefix.as_str()),
            ),
            custom_domain: pick_test_plain(
                req.custom_domain.as_deref(),
                same_vendor_saved.map(|p| p.custom_domain.as_str()),
            ),
        };
        profile.normalize();
        ObjectStore::from_profile(&profile)
    } else {
        let raw = req
            .provider
            .as_deref()
            .unwrap_or(&req.storage.default_provider)
            .trim();
        let kind = if raw.is_empty() {
            StoreKind::Tos
        } else {
            let Some(k) = StoreKind::try_parse(raw) else {
                return Ok(Json(serde_json::json!({
                    "success": false,
                    "message": format!("不支持的对象存储服务商: {raw}")
                })));
            };
            k
        };
        ObjectStore::from_settings_for(&req.storage, kind)
    };

    let Some(store) = store else {
        return Ok(Json(serde_json::json!({
            "success": false,
            "message": "请先填写该存储的完整凭证（密钥、Endpoint、Bucket / 应用 ID）"
        })));
    };
    if let Err(msg) = crate::services::object_store::ensure_storage_kind_available(
        &state,
        StoreKind::parse(store.provider()),
    )
    .await
    {
        return Ok(Json(serde_json::json!({
            "success": false,
            "message": msg
        })));
    }
    if let Err(msg) = crate::services::object_store::validate_storage_endpoint_host(store.endpoint())
    {
        return Ok(Json(serde_json::json!({
            "success": false,
            "message": msg
        })));
    }
    match store.test_connection().await {
        Ok(msg) => Ok(Json(serde_json::json!({"success": true, "message": msg}))),
        Err(e) => Ok(Json(
            serde_json::json!({"success": false, "message": format!("测试失败: {}", e)}),
        )),
    }
}

pub type ListStorageBucketsRequest = crate::services::object_store::ListBucketsQuery;

/// 用 AK/SK 调用 TOS 或 COS ListBuckets，返回桶名、地域和内外网地址。
pub async fn list_storage_buckets(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ListStorageBucketsRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let kind = match crate::services::object_store::resolve_list_buckets_kind(&req) {
        Ok(k) => k,
        Err(e) => return Ok(Json(serde_json::json!({ "success": false, "message": e }))),
    };
    if let Err(e) = crate::services::object_store::ensure_storage_kind_available(&state, kind).await
    {
        return Ok(Json(serde_json::json!({ "success": false, "message": e })));
    }
    let saved = crate::relay::tos_persist::load_storage_settings(&state).await;
    let is_legacy_flat_req =
        req.profile_id.is_none() && req.access_key.is_none() && req.secret_key.is_none();
    let saved_profile = req
        .profile_id
        .as_deref()
        .and_then(|id| saved.as_ref().and_then(|s| s.find_profile(id)));
    // 仅在编辑已有 profile（按 ID 精确命中同厂商）或旧版扁平请求时才允许回填已保存密钥，
    // 杜绝「新增存储」或缺失 profile_id 时误借其他账号的已保存凭据。
    let res = crate::services::object_store::list_buckets_auto(&req, |kind| {
        if let Some(p) = saved_profile.filter(|p| p.normalized_provider() == kind.as_str()) {
            return Some((p.access_key.as_str(), p.secret_key.as_str()));
        }
        if is_legacy_flat_req {
            let s = saved.as_ref()?;
            return match kind {
                crate::services::object_store::StoreKind::Tos => {
                    Some((s.tos_access_key.as_str(), s.tos_secret_key.as_str()))
                }
                crate::services::object_store::StoreKind::Cos => {
                    Some((s.cos_secret_id.as_str(), s.cos_secret_key.as_str()))
                }
                #[cfg(feature = "plugin_third_party_storage")]
                crate::services::object_store::StoreKind::ThirdParty(_) => None,
            };
        }
        None
    })
    .await;
    match res {
        Ok(buckets) => Ok(Json(serde_json::json!({ "success": true, "buckets": buckets }))),
        Err(e) => Ok(Json(serde_json::json!({ "success": false, "message": e }))),
    }
}

/// 校验基础设置图片上传 MIME；部分系统/浏览器上传 `.ico` 时不带或仅带 `application/octet-stream`，按扩展名归一化为 `image/x-icon`
fn resolve_settings_image_mime<'a>(mime: &'a str, ext: &str) -> Option<&'a str> {
    if mime.starts_with("image/") {
        Some(mime)
    } else if ext == "ico" && (mime.is_empty() || mime == "application/octet-stream") {
        Some("image/x-icon")
    } else {
        None
    }
}

/// 基础设置图片（站点 Logo、Favicon 等）上传到站点存储 `settings/`；`slot` 为图片用途，用作文件名前缀
pub async fn upload_settings_image(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AdminContext>,
    mut multipart: axum::extract::Multipart,
) -> AppResult<Json<serde_json::Value>> {
    require_edit(&ctx, "settings.basic")?;
    let store = crate::relay::tos_persist::load_system_object_store(&state)
        .await
        .ok_or_else(|| {
            AppError::BadRequest(
                "上传图片需要先在「数据库/存储 → 存储设置」中配置对象存储".to_string(),
            )
        })?;

    let mut slot = String::new();
    let mut file: Option<(Vec<u8>, String, String)> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| AppError::BadRequest("读取上传内容失败".to_string()))?
    {
        match field.name().unwrap_or("") {
            "slot" => slot = field.text().await.unwrap_or_default(),
            "file" => {
                let mime = field.content_type().unwrap_or("").to_string();
                let name = field.file_name().unwrap_or("").to_string();
                let data = field
                    .bytes()
                    .await
                    .map_err(|_| AppError::BadRequest("读取文件失败".to_string()))?;
                file = Some((data.to_vec(), mime, name));
            }
            _ => {}
        }
    }

    let (data, mime, name) =
        file.ok_or_else(|| AppError::BadRequest("请选择要上传的图片".to_string()))?;
    let raw_ext = crate::services::object_store::upload_ext(&name, "png");
    if resolve_settings_image_mime(mime.trim(), &raw_ext).is_none() {
        return Err(AppError::BadRequest("只支持上传图片格式的文件".to_string()));
    }
    if data.len() > 5 * 1024 * 1024 {
        return Err(AppError::BadRequest("图片大小不能超过 5MB".to_string()));
    }
    let (ext, content_type) = crate::services::object_store::sniff_safe_upload_image(&data, true, true)
        .map_err(|msg| AppError::BadRequest(msg.to_string()))?;
    let slot: String = slot
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(32)
        .collect();
    let object_key = store.site_key(
        crate::services::object_store::SiteFolder::Settings,
        &format!(
            "{}_{}.{}",
            if slot.is_empty() { "image" } else { &slot },
            chrono::Utc::now().timestamp_millis(),
            ext
        ),
    );

    let file_url = store
        .upload_file(&object_key, data, content_type, None)
        .await
        .map_err(|e| {
            tracing::warn!("基础设置图片上传失败 {}: {}", object_key, e);
            AppError::Internal("图片上传失败，请稍后重试".to_string())
        })?;

    Ok(Json(serde_json::json!({
        "file_url": file_url,
        "object_key": object_key,
    })))
}

// ======================== 内部工具函数 ========================

fn postgres_host_for_url(host: &str) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    }
}

fn build_postgres_url(settings: &DatabaseSettings) -> String {
    let ssl_mode = if settings.ssl_mode {
        "require"
    } else {
        "disable"
    };
    let port = if settings.port == 0 {
        5432
    } else {
        settings.port
    };
    let mut url = format!("postgres://{}", urlencoding::encode(&settings.username));
    if !settings.password.is_empty() {
        url.push(':');
        url.push_str(&urlencoding::encode(&settings.password));
    }
    url.push('@');
    url.push_str(&postgres_host_for_url(&settings.host));
    url.push(':');
    url.push_str(&port.to_string());
    url.push('/');
    url.push_str(&urlencoding::encode(&settings.database));
    url.push_str("?sslmode=");
    url.push_str(ssl_mode);
    url
}

fn parse_postgres_url(url: &str) -> Option<DatabaseSettings> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = reqwest::Url::parse(trimmed).ok()?;
    match parsed.scheme() {
        "postgres" | "postgresql" => {}
        _ => return None,
    }
    let host = parsed.host_str()?.to_string();
    let port = parsed.port().unwrap_or(5432);
    let raw_db = parsed.path().trim_start_matches('/');
    if raw_db.is_empty() {
        return None;
    }
    let database = urlencoding::decode(raw_db).ok()?.into_owned();
    let username = urlencoding::decode(parsed.username()).ok()?.into_owned();
    let password = match parsed.password() {
        Some(p) => urlencoding::decode(p).ok()?.into_owned(),
        None => String::new(),
    };
    let ssl_mode = parsed.query_pairs().any(|(k, v)| {
        k == "sslmode" && matches!(v.as_ref(), "require" | "verify-ca" | "verify-full")
    });
    Some(DatabaseSettings {
        db_type: "postgres".to_string(),
        host,
        port,
        database,
        username,
        password,
        ssl_mode,
    })
}

/// None 表示没有启用的接入凭证；已配置的来源可以没有同步过授权币种。
pub(crate) async fn artsapi_currencies(state: &AppState) -> AppResult<Option<Vec<String>>> {
    Ok(sqlx::query_scalar("SELECT currencies FROM arts_sources WHERE active=1")
        .fetch_optional(&state.db.pool).await?)
}

/// 加载全部设置（统一入口）
pub async fn load_all_settings(state: &Arc<AppState>) -> AppResult<AllSettings> {
    let payment_wechat: Option<PaymentWechatSettings> =
        get_setting(state, "payment_wechat", None).await?;
    let payment_alipay: Option<PaymentAlipaySettings> =
        get_setting(state, "payment_alipay", None).await?;
    let payment_stripe: Option<PaymentStripeSettings> =
        get_setting(state, "payment_stripe", None).await?;
    let payment_hyperbc: Option<PaymentHyperbcSettings> =
        get_setting(state, "payment_hyperbc", None).await?;
    let payment_allinpay: Option<PaymentAllinpaySettings> =
        get_setting(state, "payment_allinpay", None).await?;
    let payment_lakala: Option<PaymentLakalaSettings> =
        get_setting(state, "payment_lakala", None).await?;
    let payment_anyway: Option<crate::models::PaymentAnywaySettings> =
        get_setting(state, "payment_anyway", None).await?;
    let payment_infini: Option<crate::models::PaymentInfiniSettings> =
        get_setting(state, "payment_infini", None).await?;
    let payment_antom: Option<crate::models::PaymentAntomSettings> =
        get_setting(state, "payment_antom", None).await?;
    let gateway = PaymentGatewayEnableFlags {
        wechat: payment_wechat.as_ref().is_some_and(|p| p.enabled),
        alipay: payment_alipay.as_ref().is_some_and(|p| p.enabled),
        stripe: payment_stripe.as_ref().is_some_and(|p| p.enabled),
        hyperbc: payment_hyperbc.as_ref().is_some_and(|p| p.enabled),
        allinpay: payment_allinpay.as_ref().is_some_and(|p| p.enabled),
        infini: payment_infini.as_ref().is_some_and(|p| p.enabled),
        anyway: payment_anyway.as_ref().is_some_and(|p| p.enabled),
        lakala: payment_lakala.as_ref().is_some_and(|p| p.enabled),
        artsapi_pay: artsapi_currencies(state).await?,
        antom: payment_antom.as_ref().is_some_and(|p| p.enabled),
    };

    let site = get_setting(state, "site_settings", default_site_settings()).await?;

    let mut currency = get_setting(state, "currency_settings", default_currency_settings()).await?;
    let fx_snapshot = crate::services::fx_rates::load_snapshot(state).await;
    crate::services::fx_rates::derive_auxiliary(
        &mut currency,
        fx_snapshot.as_ref(),
        chrono::Utc::now().timestamp(),
    );

    let payment_channel_faults: crate::models::PaymentChannelFaultsSettings =
        get_setting(state, "payment_channel_faults", Default::default()).await?;
    let mut merged_channels_ui = merge_payment_channels_ui(
        get_setting(state, "payment_channels_ui", None).await?,
        &gateway,
    );
    for item in &mut merged_channels_ui.channels {
        let fault_flag = payment_channel_faults
            .channels
            .get(&item.id)
            .is_some_and(|f| f.fault_offline);
        item.fault_offline = !item.enabled && (item.fault_offline || fault_flag);
    }

    let mut login =
        get_setting::<LoginSettings>(state, "login_settings", default_login_settings()).await?;
    crate::auth::totp::set_totp_sudo_window_minutes(login.effective_totp_sudo_minutes());
    let registration: RegistrationSettings = get_setting(
        state,
        "registration_settings",
        default_registration_settings(),
    )
    .await?;
    login.apply_legacy_password_recovery(registration.enable_password_recovery);

    Ok(AllSettings {
        site,
        currency,
        login,
        registration,
        smtp: get_setting(state, "smtp_settings", default_smtp_settings()).await?,
        sms: {
            let mut sms: Option<SmsSettings> = get_setting(state, "sms_settings", None).await?;
            if let Some(s) = sms.as_mut() {
                s.ensure_legacy_migrated();
            }
            sms
        },
        marketing: get_setting(state, "marketing_settings", default_marketing_settings()).await?,
        database: {
            let stored =
                get_setting(state, "database_settings", default_database_settings()).await?;
            // 页面必须展示正在使用的连接（DATABASE_URL / data/.database_url），而不是从未保存过的默认值
            parse_postgres_url(&state.config.database_url).unwrap_or(stored)
        },
        payment_wechat,
        payment_alipay,
        payment_stripe,
        payment_hyperbc,
        payment_allinpay,
        payment_lakala,
        payment_anyway,
        payment_infini,
        payment_antom,
        payment_channels_ui: Some(merged_channels_ui),
        payment_channel_faults: Some(payment_channel_faults),
        google_oauth: get_setting(state, "google_oauth", None).await?,
        wechat_oauth: get_setting(state, "wechat_oauth", None).await?,
        agreement: get_setting(state, "agreement_settings", default_agreement_settings()).await?,
        storage: {
            let mut st: Option<StorageSettings> =
                get_setting(state, "storage_settings", None).await?;
            if let Some(s) = st.as_mut() {
                s.ensure_legacy_migrated();
            }
            st
        },
        log_cleanup: Some(load_log_cleanup_settings(state).await?),
        menu_config: Some({
            let mut mc = get_setting(
                state,
                "menu_config_settings",
                default_menu_config_settings(),
            )
            .await?;
            mc.items
                .retain(|item| item.key != "/assets" && item.key != "/assets-intl");
            mc
        }),
        notification: get_setting(state, "notification_settings", Default::default()).await?,
        relay: get_setting(state, "relay_settings", default_relay_settings())
            .await?
            .prepared(),
        invoices: Some({
            let mut inv =
                get_setting(state, "invoice_settings", InvoiceSettings::default()).await?;
            inv.clear_placeholder_issuer();
            inv
        }),
        recharge_promotions: Some(load_recharge_promotions_with_stats(state).await?),
        server_timezone: None,
        server_time: None,
        system_version: Some(current_system_version()),
        is_open_source: cfg!(not(feature = "commercial_plugins")),
        admin_api_prefix: None,
    })
}

async fn load_recharge_promotions_with_stats(
    state: &Arc<AppState>,
) -> AppResult<crate::models::RechargePromotionSettings> {
    let mut promo = get_setting(
        state,
        "recharge_promotions",
        crate::models::RechargePromotionSettings::default(),
    )
    .await?;
    if promo.campaigns.is_empty() {
        return Ok(promo);
    }
    let rows: Vec<(Option<String>, f64)> = sqlx::query_as(
        &state.db.format_query(
            "SELECT remark, amount FROM recharge_records \
             WHERE wallet_type = 'gift' AND amount > 0 AND remark LIKE '充值活动赠送:%活动ID: %)'",
        ),
    )
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();

    let mut stats: std::collections::HashMap<String, (i64, f64)> = std::collections::HashMap::new();
    for (remark_opt, amount) in rows {
        let Some(remark) = remark_opt else {
            continue;
        };
        if let Some(pos) = remark.rfind("活动ID: ") {
            let tail = &remark[pos + "活动ID: ".len()..];
            let cid = tail.trim_end_matches(')').trim();
            if !cid.is_empty() {
                let entry = stats.entry(cid.to_string()).or_insert((0, 0.0));
                entry.0 += 1;
                entry.1 = crate::money::round_money(entry.1 + amount);
            }
        }
    }
    for c in &mut promo.campaigns {
        if let Some((cnt, amt)) = stats.get(c.id.trim()) {
            c.granted_count = *cnt;
            c.granted_amount = *amt;
        }
    }
    Ok(promo)
}

pub async fn load_log_cleanup_settings(state: &AppState) -> AppResult<LogCleanupSettings> {
    let val: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = ?"),
    )
    .bind("log_cleanup_settings")
    .fetch_optional(&state.db.pool)
    .await?;
    if let Some(v) = val {
        if let Ok(parsed) = serde_json::from_str::<LogCleanupSettings>(&v) {
            return Ok(parsed);
        }
    }
    let legacy: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = ?"),
    )
    .bind("storage_settings")
    .fetch_optional(&state.db.pool)
    .await?;
    Ok(legacy
        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
        .map(|v| LogCleanupSettings::from_legacy_storage_json(&v))
        .unwrap_or_default())
}

static SCHEDULE_NOTIFIER: std::sync::OnceLock<tokio::sync::watch::Sender<u64>> =
    std::sync::OnceLock::new();

/// 通知定时运维任务配置已变更，唤醒当前休眠对齐新时间
pub fn notify_schedule_changed() {
    if let Some(tx) = SCHEDULE_NOTIFIER.get() {
        tx.send_modify(|v| *v = v.wrapping_add(1));
    }
}

/// 订阅定时运维调度变更通知通道
pub fn subscribe_schedule_changed() -> tokio::sync::watch::Receiver<u64> {
    SCHEDULE_NOTIFIER
        .get_or_init(|| {
            let (tx, _) = tokio::sync::watch::channel(0);
            tx
        })
        .subscribe()
}

pub(crate) async fn load_site_settings(state: &AppState) -> AppResult<SiteSettings> {
    get_setting(state, "site_settings", default_site_settings()).await
}

pub(crate) async fn get_setting<T: serde::de::DeserializeOwned + Clone>(
    state: &AppState,
    key: &str,
    default: T,
) -> AppResult<T> {
    let val: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = ?"),
    )
    .bind(key)
    .fetch_optional(&state.db.pool)
    .await?;
    if let Some(v) = val {
        Ok(serde_json::from_str(&v).unwrap_or(default))
    } else {
        Ok(default)
    }
}

async fn save_setting<T: serde::Serialize>(
    state: &Arc<AppState>,
    key: &str,
    value: &T,
) -> AppResult<()> {
    let val = match serde_json::to_value(value) {
        Ok(mut json_val) => {
            crate::auth::upstream_crypto::encrypt_sensitive_setting_json(key, &mut json_val);
            serde_json::to_string(&json_val).unwrap_or_default()
        }
        Err(_) => serde_json::to_string(value).unwrap_or_default(),
    };
    sqlx::query(&state.db.format_query(
        "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = EXCLUDED.value"
    ))
    .bind(key)
    .bind(val)
    .execute(&state.db.pool)
    .await?;
    Ok(())
}

fn reject_invalid_channel_recharge_limits(
    v: &serde_json::Value,
) -> AppResult<Vec<crate::models::PaymentChannelUiItem>> {
    let Some(channels) = v.get("channels").and_then(|c| c.as_array()) else {
        return Ok(Vec::new());
    };
    let mut parsed = Vec::with_capacity(channels.len());
    for channel in channels {
        let item: crate::models::PaymentChannelUiItem = serde_json::from_value(channel.clone())
            .map_err(|e| AppError::BadRequest(format!("支付渠道配置格式错误: {}", e)))?;
        parsed.push(item);
    }
    crate::models::validate_channel_recharge_limits(&parsed).map_err(AppError::BadRequest)?;
    Ok(parsed)
}

/// 清空指定支付渠道的故障日志
pub async fn clear_payment_channel_faults(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AdminContext>,
    axum::extract::Path(channel_id): axum::extract::Path<String>,
) -> AppResult<Json<crate::models::PaymentChannelFaultState>> {
    require_edit(&ctx, "settings.payment")?;
    #[cfg(all(plugin_pay, plugin_payment))]
    {
        let cleared =
            crate::api::plugins::pay::failover::clear_channel_fault_logs(&state, &channel_id)
                .await;
        Ok(Json(
            cleared
                .channels
                .get(channel_id.trim())
                .cloned()
                .unwrap_or_default(),
        ))
    }
    #[cfg(not(all(plugin_pay, plugin_payment)))]
    {
        let _ = (state, channel_id);
        Ok(Json(crate::models::PaymentChannelFaultState::default()))
    }
}

/// 管理员点击「我知道了」关闭指定支付渠道的顶部熔断告警横幅（仅隐藏顶部提示，保持该渠道继续下线）
pub async fn dismiss_payment_channel_fault_alert(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AdminContext>,
    axum::extract::Path(channel_id): axum::extract::Path<String>,
) -> AppResult<Json<crate::models::PaymentChannelFaultState>> {
    require_edit(&ctx, "settings.payment")?;
    #[cfg(all(plugin_pay, plugin_payment))]
    {
        let updated =
            crate::api::plugins::pay::failover::dismiss_channel_fault_alert(&state, &channel_id)
                .await;
        Ok(Json(
            updated
                .channels
                .get(channel_id.trim())
                .cloned()
                .unwrap_or_default(),
        ))
    }
    #[cfg(not(all(plugin_pay, plugin_payment)))]
    {
        let _ = (state, channel_id);
        Ok(Json(crate::models::PaymentChannelFaultState::default()))
    }
}

fn is_masked_secret_field(key: &str, val: &serde_json::Value) -> bool {
    val.as_str()
        .is_some_and(|s| s == "******" || s.contains("******"))
        && matches!(
            key,
            "password"
                | "secret_key"
                | "client_secret"
                | "app_secret"
                | "merchant_private_key"
                | "webhook_secret"
                | "tos_access_key"
                | "tos_secret_key"
                | "cos_secret_id"
                | "cos_secret_key"
                | "api_v3_key"
                | "private_key"
                | "api_key"
        )
}

fn merge_json(old: &mut serde_json::Value, new: &serde_json::Value) {
    if let (Some(old_obj), Some(new_obj)) = (old.as_object_mut(), new.as_object()) {
        for (k, v) in new_obj {
            if is_masked_secret_field(k, v) {
                continue;
            }
            if v.is_object() {
                if !old_obj.contains_key(k) {
                    old_obj.insert(k.clone(), serde_json::json!({}));
                }
                merge_json(old_obj.get_mut(k).unwrap(), v);
            } else {
                old_obj.insert(k.clone(), v.clone());
            }
        }
    } else {
        *old = new.clone();
    }
}

/// 内存合并配置补丁（不落库），用于跨配置校验
fn merge_patch<T: serde::de::DeserializeOwned + serde::Serialize>(
    current: &T,
    patch: &serde_json::Value,
) -> AppResult<T> {
    let mut cur = serde_json::to_value(current)
        .map_err(|e| AppError::BadRequest(format!("配置序列化失败: {}", e)))?;
    merge_json(&mut cur, patch);
    serde_json::from_value(cur)
        .map_err(|e| AppError::BadRequest(format!("配置合并后数据格式错误: {}", e)))
}

/// 合并短信配置补丁：先懒迁移旧版扁平数据，合并补丁后将当前激活服务商镜像同步回顶层字段
fn resolve_merged_sms_settings(
    current: &SmsSettings,
    patch: &serde_json::Value,
) -> AppResult<SmsSettings> {
    let mut base = current.clone();
    base.ensure_legacy_migrated();
    let mut merged: SmsSettings = merge_patch(&base, patch)?;
    let active = merged.normalized_provider();
    merged.provider = active.clone();
    // 兼容热更新窗口期旧前端提交的扁平表单（未带 providers 字典时写入当前服务商槽位）
    if !patch
        .get("providers")
        .is_some_and(serde_json::Value::is_object)
    {
        merged.providers.insert(active, merged.top_level_config());
    }
    merged.sync_active_to_top_level();
    Ok(merged)
}

/// 校验对象存储配置 ID 合法性（禁止保留字与特殊路径字符）
fn validate_storage_profile_id(id: &str) -> Result<(), String> {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("对象存储配置 ID 长度必须在 1~64 字符之间".to_string());
    }
    if trimmed.eq_ignore_ascii_case("none")
        || trimmed.eq_ignore_ascii_case("global")
        || crate::services::object_store::StoreKind::try_parse(trimmed).is_some()
    {
        return Err(format!("对象存储配置 ID 不能使用系统保留字: {trimmed}"));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!(
            "对象存储配置 ID 仅支持字母、数字、下划线与连字符: {trimmed}"
        ));
    }
    Ok(())
}

/// 校验新增、修改或新设为默认的插件内置对象存储，归属插件必须处于启用状态（保留未改动的存量项以便移除或编辑其他系统存储）
async fn ensure_storage_plugins_enabled(
    state: &AppState,
    current: &StorageSettings,
    next: &StorageSettings,
) -> AppResult<()> {
    let mut prev = current.clone();
    prev.ensure_legacy_migrated();
    let next_def = next.default_profile_id.trim();
    let prev_def = prev.default_profile_id.trim();

    for profile in &next.profiles {
        let kind = crate::services::object_store::StoreKind::parse(&profile.provider);
        if !kind.is_plugin_provider() {
            continue;
        }
        let existing = prev
            .find_profile(&profile.id)
            .filter(|old| old.normalized_provider() == kind.as_str());
        let newly_set_default = !next_def.is_empty()
            && profile.id.eq_ignore_ascii_case(next_def)
            && !profile.id.eq_ignore_ascii_case(prev_def);
        let needs_plugin = match existing {
            None => true,
            Some(old) => old != profile || newly_set_default,
        };
        if needs_plugin {
            crate::services::object_store::ensure_storage_kind_available(state, kind)
                .await
                .map_err(AppError::BadRequest)?;
        }
    }
    Ok(())
}

/// 删除对象存储前校验是否仍有开启转存的模型渠道分组显式指定了该存储，防止生产渠道静默失效与临时文件成孤儿
async fn ensure_removed_storage_profiles_unused(
    state: &AppState,
    current: &StorageSettings,
    next: &StorageSettings,
) -> AppResult<()> {
    let mut prev = current.clone();
    prev.ensure_legacy_migrated();
    let removed: Vec<&StorageProfile> = prev
        .profiles
        .iter()
        .filter(|old| next.find_profile(&old.id).is_none())
        .collect();
    if removed.is_empty() {
        return Ok(());
    }

    let rows: Vec<(String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT name, COALESCE(config, '{}') FROM channels WHERE config LIKE '%tos_storage_enabled%'",
    ))
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();

    for old in removed {
        let old_vendor = old.normalized_provider();
        let vendor_still_available = next
            .profiles
            .iter()
            .any(|p| p.is_complete() && p.normalized_provider() == old_vendor);
        let mut bound_names: Vec<String> = Vec::new();
        for (ch_name, cfg_str) in &rows {
            let Ok(cfg) = serde_json::from_str::<serde_json::Value>(cfg_str) else {
                continue;
            };
            if cfg.get("tos_storage_enabled").and_then(|v| v.as_bool()) != Some(true) {
                continue;
            }
            let pinned = cfg
                .get("tos_storage_provider")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or_default();
            if pinned.is_empty() {
                continue;
            }
            let exact_match = pinned.eq_ignore_ascii_case(&old.id);
            let legacy_vendor_broken = !vendor_still_available
                && crate::services::object_store::StoreKind::try_parse(pinned)
                    .is_some_and(|k| k.as_str() == old_vendor);
            if exact_match || legacy_vendor_broken {
                bound_names.push(ch_name.clone());
            }
        }
        if !bound_names.is_empty() {
            let total = bound_names.len();
            let preview = bound_names
                .into_iter()
                .take(3)
                .collect::<Vec<_>>()
                .join("、");
            let suffix = if total > 3 {
                format!(" 等 {total} 个分组")
            } else {
                String::new()
            };
            return Err(AppError::BadRequest(format!(
                "无法移除对象存储「{}」：模型渠道分组（{}{}）正在指定使用该存储，请先前往「渠道管理」切换或改为跟随站点默认后再移除",
                old.display_name(),
                preview,
                suffix
            )));
        }
    }
    Ok(())
}

/// 合并站点对象存储多实例列表补丁：支持列表模式增删改与设为默认、按 `id` 保留脱敏密钥，并兼容热更新窗口期旧扁平提交
pub(crate) fn resolve_merged_storage_settings(
    current: &StorageSettings,
    patch: &serde_json::Value,
) -> AppResult<StorageSettings> {
    let mut base = current.clone();
    base.ensure_legacy_migrated();

    if let Some(profiles_val) = patch.get("profiles") {
        if !profiles_val.is_array() {
            return Err(AppError::BadRequest(
                "对象存储列表格式错误，应为数组".to_string(),
            ));
        }
        let existing_by_id: std::collections::HashMap<String, &StorageProfile> = base
            .profiles
            .iter()
            .map(|p| (p.id.to_ascii_lowercase(), p))
            .collect();

        let raw_profiles: Vec<StorageProfile> = serde_json::from_value(profiles_val.clone())
            .map_err(|e| AppError::BadRequest(format!("对象存储配置项格式错误: {}", e)))?;

        let mut next_profiles = Vec::with_capacity(raw_profiles.len());
        let mut seen_ids = std::collections::HashSet::with_capacity(raw_profiles.len());
        for mut profile in raw_profiles {
            let raw_vendor = profile.provider.trim();
            if !raw_vendor.is_empty()
                && crate::services::object_store::StoreKind::try_parse(raw_vendor).is_none()
            {
                return Err(AppError::BadRequest(format!(
                    "不支持的对象存储服务商: {}",
                    profile.provider
                )));
            }
            profile.normalize();
            if profile.id.is_empty() {
                let suffix = &ulid::Ulid::new().to_string().to_lowercase()[16..];
                profile.id = format!("{}_{}", profile.provider, suffix);
            }
            validate_storage_profile_id(&profile.id).map_err(AppError::BadRequest)?;
            crate::services::object_store::validate_storage_endpoint_host(&profile.endpoint)
                .map_err(AppError::BadRequest)?;
            let id_key = profile.id.to_ascii_lowercase();
            if !seen_ids.insert(id_key.clone()) {
                return Err(AppError::BadRequest(format!(
                    "对象存储配置 ID 重复: {}",
                    profile.id
                )));
            }
            if let Some(old) = existing_by_id.get(&id_key) {
                if old.normalized_provider() == profile.normalized_provider() {
                    if is_masked_storage_placeholder(&profile.access_key) {
                        profile.access_key = old.access_key.clone();
                    }
                    if is_masked_storage_placeholder(&profile.secret_key) {
                        profile.secret_key = old.secret_key.clone();
                    }
                }
            }
            next_profiles.push(profile);
        }

        let mut default_profile_id = match patch.get("default_profile_id") {
            Some(v) => v.as_str().unwrap_or_default().trim().to_string(),
            None => base.default_profile_id.clone(),
        };
        if default_profile_id.eq_ignore_ascii_case("none") {
            default_profile_id.clear();
        }
        if !default_profile_id.is_empty() {
            match next_profiles
                .iter()
                .find(|p| p.id == default_profile_id || p.id.eq_ignore_ascii_case(&default_profile_id))
            {
                Some(p) if !p.is_complete() => {
                    return Err(AppError::BadRequest(
                        "请先补全该存储的完整凭证（密钥、Endpoint、Bucket / 应用 ID）后再设为默认"
                            .to_string(),
                    ));
                }
                Some(p) => {
                    default_profile_id = p.id.clone();
                }
                None => default_profile_id.clear(),
            }
        }

        let mut merged = StorageSettings {
            default_profile_id,
            profiles: next_profiles,
            ..Default::default()
        };
        merged.sync_legacy_mirrors();
        return Ok(merged);
    }

    // 兼容热更新窗口期旧版前端扁平提交（未带 profiles 数组）；已有自定义多存储项时拒绝旧扁平覆盖，防误清空
    if !base
        .profiles
        .iter()
        .all(|p| p.id == "legacy_tos" || p.id == "legacy_cos")
    {
        return Err(AppError::BadRequest(
            "当前已配置多对象存储列表，请刷新页面后再保存".to_string(),
        ));
    }
    let mut merged: StorageSettings = merge_patch(&base, patch)?;
    crate::services::object_store::validate_storage_endpoint_host(&merged.tos_endpoint)
        .map_err(AppError::BadRequest)?;
    crate::services::object_store::validate_storage_endpoint_host(&merged.cos_endpoint)
        .map_err(AppError::BadRequest)?;
    merged.profiles.clear();
    merged.default_profile_id.clear();
    merged.ensure_legacy_migrated();
    merged.sync_legacy_mirrors();
    Ok(merged)
}

async fn merge_and_save_setting<T: serde::de::DeserializeOwned + serde::Serialize + Clone>(
    state: &Arc<AppState>,
    key: &str,
    new_val_json: &serde_json::Value,
    default_val: T,
) -> AppResult<T> {
    let mut current_json = if let Ok(Some(v)) = sqlx::query_scalar::<_, String>(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = ?"),
    )
    .bind(key)
    .fetch_optional(&state.db.pool)
    .await
    {
        serde_json::from_str(&v).unwrap_or_else(|_| serde_json::to_value(&default_val).unwrap())
    } else {
        serde_json::to_value(&default_val).unwrap()
    };

    merge_json(&mut current_json, new_val_json);

    let final_struct: T = serde_json::from_value(current_json)
        .map_err(|e| AppError::BadRequest(format!("配置合并后数据格式错误: {}", e)))?;
    save_setting(state, key, &final_struct).await?;
    Ok(final_struct)
}

// ======================== 默认值函数 ========================

static INITIAL_ADMIN_PATH_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// 判断随机候选后台入口是否零撞车：必含字母与数字、禁止 `v`+数字（覆盖 v1/v2/v3 及未来 v4+ 版本前缀），
/// 且不与 `RESERVED_ADMIN_PATHS` 存在任意前缀重叠（即使外部反代误配无边界 `location /v2`、`/api`、`/en` 也不撞车）。
fn is_safe_generated_admin_path(candidate: &str) -> bool {
    let bytes = candidate.as_bytes();
    if !bytes.iter().any(u8::is_ascii_lowercase)
        || !bytes.iter().any(u8::is_ascii_digit)
        || matches!(bytes, [b'v', b'0'..=b'9', ..])
    {
        return false;
    }
    !RESERVED_ADMIN_PATHS
        .iter()
        .copied()
        .any(|r| candidate.starts_with(r) || r.starts_with(candidate))
}

/// 生成 6 位随机小写字母 + 数字混合的专属后台入口（必含字母与数字，避开全部系统保留路径及无边界前缀）
pub(crate) fn generate_initial_admin_path() -> String {
    loop {
        let candidate = crate::config::random_alnum_segment("", 6);
        if is_safe_generated_admin_path(&candidate) {
            return candidate;
        }
    }
}

/// 首次安装初始化前/提交时幂等生成并持久化 6 位随机后台入口（若已自定义过合法非默认值则原样保留）
pub async fn ensure_initial_admin_path(state: &Arc<AppState>) -> AppResult<String> {
    let _guard = INITIAL_ADMIN_PATH_LOCK.lock().await;
    let mut current = get_setting::<SiteSettings>(state, "site_settings", default_site_settings())
        .await
        .unwrap_or_else(|_| default_site_settings());
    let normalized = current.admin_path.trim().trim_matches('/');
    if !normalized.is_empty()
        && normalized != "admin1688"
        && validate_new_admin_path(normalized).is_ok()
    {
        return Ok(normalized.to_string());
    }
    current.admin_path = generate_initial_admin_path();
    save_setting(state, "site_settings", &current).await?;
    Ok(current.admin_path)
}

/// 首次安装初始化管理员时，只写入站点运营时区。
/// 不改 timesystem：进程 TZ、数据库 TIME ZONE、`server_timezone` 仍固定 UTC。
pub async fn apply_initial_site_timezone(
    state: &Arc<AppState>,
    timezone: Option<&str>,
) -> AppResult<()> {
    let Some(name) = timezone.and_then(crate::time_system::try_iana_timezone_name) else {
        return Ok(());
    };
    let patch = serde_json::json!({ "default_timezone": name });
    let saved =
        merge_and_save_setting(state, "site_settings", &patch, default_site_settings()).await?;
    crate::relay::relay_settings::put_cached_site_timezones(&saved);
    tracing::info!("Initial site operation timezone set to {name}");
    Ok(())
}

pub fn default_site_settings() -> SiteSettings {
    SiteSettings {
        name: "Tkeapi".to_string(),
        title: "Tkeapi - LLM API Gateway".to_string(),
        intro: String::new(),
        keywords: "LLM, API, Gateway, Rust".to_string(),
        description: "Next-gen LLM API Distribution & Management Platform".to_string(),
        favicon: String::new(),
        logo: String::new(),
        logo_title_url: String::new(),
        login_title: String::new(),
        login_title_url: String::new(),
        login_subtitle: String::new(),
        enable_multilingual: true,
        supported_languages: vec!["zh".to_string(), "en".to_string()],
        default_language: "zh".to_string(),
        default_timezone: crate::time_system::DEFAULT_TIMEDISPLAY.to_string(),
        admin_display_timezone: String::new(),
        show_timezone: true,
        enable_theme_toggle: true,
        default_theme: "dark".to_string(),
        icp_number: String::new(),
        company_name: String::new(),
        contact_email: String::new(),
        contact_phone: String::new(),
        contact_wechat: String::new(),
        contact_wecom: String::new(),
        contact_qq: String::new(),
        contact_dingtalk: String::new(),
        contact_feishu: String::new(),
        contact_telegram: String::new(),
        contact_whatsapp: String::new(),
        contact_discord: String::new(),
        contact_line: String::new(),
        contact_skype: String::new(),
        analytics_js: String::new(),
        copyright: "© 2026 TkeAPI. All rights reserved.".to_string(),
        admin_path: "admin1688".to_string(),
        login_style: "split".to_string(),
        login_quote: String::new(),
        ip_blacklist_enabled: false,
        ip_blacklist: Vec::new(),
        ip_whitelist_enabled: true,
        ip_whitelist: crate::models::settings::default_registration_ip_whitelist(),
        site_mode: crate::models::settings::SITE_MODE_NORMAL.to_string(),
        site_maintenance: false,
    }
}

pub fn default_relay_settings() -> RelaySettings {
    RelaySettings::default()
}

/// 保存 relay：写入新 `inflight_limits` 时剥掉旧字段，避免 merge 把已关类别再次打开
async fn save_relay_settings(
    state: &Arc<AppState>,
    new_val: &serde_json::Value,
) -> AppResult<RelaySettings> {
    let mut current = sqlx::query_scalar::<_, String>(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = ?"),
    )
    .bind("relay_settings")
    .fetch_optional(&state.db.pool)
    .await?
    .and_then(|v| serde_json::from_str(&v).ok())
    .unwrap_or_else(|| serde_json::to_value(default_relay_settings()).unwrap_or_default());

    if new_val.get("inflight_limits").is_some() {
        if let Some(obj) = current.as_object_mut() {
            obj.remove("video_inflight_enabled");
            obj.remove("video_inflight_tiers");
        }
    }
    merge_json(&mut current, new_val);
    let saved = serde_json::from_value::<RelaySettings>(current)
        .map_err(|e| AppError::BadRequest(format!("配置合并后数据格式错误: {}", e)))?
        .prepared();
    save_setting(state, "relay_settings", &saved).await?;
    Ok(saved)
}

pub fn default_currency_settings() -> CurrencySettings {
    CurrencySettings {
        default_currency: "CNY".to_string(),
        currency_symbol: "¥".to_string(),
        currency_unit: "元".to_string(),
        token_ratio: 1.0,
        auxiliary_currencies: vec![],
        fx: Default::default(),
        quick_amounts: vec![20.0, 50.0, 100.0, 500.0, 1000.0, 5000.0],
        allow_custom_recharge_amount: true,
        min_recharge_amount: 5.0,
        max_recharge_amount: 10000.0,
    }
}

pub async fn get_currency_settings(state: &crate::AppState) -> CurrencySettings {
    crate::relay::relay_settings::get_cached_currency_settings(&state.db).await
}

async fn build_currency_fx_overview(
    state: &Arc<AppState>,
) -> AppResult<crate::services::fx_rates::FxOverview> {
    let currency = get_setting(state, "currency_settings", default_currency_settings()).await?;
    let channels_ui = merge_payment_channels_ui(
        get_setting(state, "payment_channels_ui", None).await?,
        &PaymentGatewayEnableFlags::default(),
    );
    let snapshot = crate::services::fx_rates::load_snapshot(state).await;
    Ok(crate::services::fx_rates::build_overview(
        &currency,
        snapshot.as_ref(),
        &channels_ui,
        chrono::Utc::now().timestamp(),
    ))
}

/// 汇率概览：可选货币目录、实时汇率与各支付渠道收款币种
pub async fn get_currency_fx(
    State(state): State<Arc<AppState>>,
) -> AppResult<Json<crate::services::fx_rates::FxOverview>> {
    Ok(Json(build_currency_fx_overview(&state).await?))
}

/// 立即从免费汇率源拉取一次
pub async fn refresh_currency_fx(
    State(state): State<Arc<AppState>>,
) -> AppResult<Json<crate::services::fx_rates::FxOverview>> {
    crate::services::fx_rates::refresh_manually(&state)
        .await
        .map_err(AppError::BadRequest)?;
    tokio::spawn(
        crate::api::plugins::tkeapi_model_source::resale::reconcile_all_sources_from_cached_snapshots(
            state.clone(),
        ),
    );
    Ok(Json(build_currency_fx_overview(&state).await?))
}

pub fn default_login_settings() -> LoginSettings {
    LoginSettings {
        enable_username_login: true,
        enable_mobile_login: false,
        enable_email_login: false,
        enable_wechat_login: false,
        enable_google_login: false,
        enable_mobile_password_recovery: false,
        enable_email_password_recovery: false,
        enable_totp_password_recovery: false,
        enable_totp: false,
        enable_totp_banner: false,
        totp_policy: crate::models::settings::default_totp_policy(),
        totp_enforced_actions: crate::models::settings::default_totp_enforced_actions(),
        enforce_admin_totp: false,
        totp_sudo_minutes: crate::models::settings::default_totp_sudo_minutes(),
    }
}

pub fn default_registration_settings() -> RegistrationSettings {
    RegistrationSettings::default()
}

/// 仅在站点首次初始化（配置键缺失）时写入默认登录与注册设置（默认仅开启用户名注册与用户名登录）；
/// 系统升级或重启时，对已存在的 `registration_settings` / `login_settings` 保持 0 改写，保留管理员配置。
pub(crate) async fn sync_registration_settings(
    db: &crate::db::Database,
    _register_enabled: bool,
) -> anyhow::Result<()> {
    let insert_sql =
        db.format_query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO NOTHING");

    let s = default_registration_settings();
    if sqlx::query(&insert_sql)
        .bind("registration_settings")
        .bind(serde_json::to_string(&s).unwrap_or_default())
        .execute(&db.pool)
        .await?
        .rows_affected()
        > 0
    {
        tracing::info!(
            "📝 Registration settings initialized: username={}, email={}, mobile={}, wechat={}, google={}, password_recovery={}",
            s.enable_username_registration,
            s.enable_email_registration,
            s.enable_mobile_registration,
            s.enable_wechat_registration,
            s.enable_google_registration,
            s.enable_password_recovery,
        );
    }

    let l = default_login_settings();
    if sqlx::query(&insert_sql)
        .bind("login_settings")
        .bind(serde_json::to_string(&l).unwrap_or_default())
        .execute(&db.pool)
        .await?
        .rows_affected()
        > 0
    {
        tracing::info!(
            "🔐 Login settings initialized: username={}, mobile={}, email={}, wechat={}, google={}, totp={}",
            l.enable_username_login,
            l.enable_mobile_login,
            l.enable_email_login,
            l.enable_wechat_login,
            l.enable_google_login,
            l.enable_totp,
        );
    }

    Ok(())
}

pub fn default_smtp_settings() -> SMTPSettings {
    SMTPSettings {
        host: "smtp.example.com".to_string(),
        port: 465,
        username: "".to_string(),
        password: "".to_string(),
        from_address: "noreply@example.com".to_string(),
        from_name: "Tkeapi".to_string(),
    }
}

pub fn default_sms_settings() -> SmsSettings {
    SmsSettings::default()
}

pub fn default_marketing_settings() -> MarketingSettings {
    MarketingSettings::default()
}

/// 校验并规范化营销设置（含充值直升用户等级阶梯规则与目标等级合法性）
async fn validate_and_normalize_marketing_settings(
    state: &AppState,
    m: &mut MarketingSettings,
) -> AppResult<()> {
    m.recharge_upgrade_basis = if m.recharge_upgrade_basis.trim() == "cumulative" {
        "cumulative".to_string()
    } else {
        "single".to_string()
    };

    let mut dedup_allowed = Vec::with_capacity(m.recharge_upgrade_allowed_groups.len());
    for g in &m.recharge_upgrade_allowed_groups {
        let t = g.trim();
        if !t.is_empty() && !dedup_allowed.iter().any(|x| x == t) {
            dedup_allowed.push(t.to_string());
        }
    }
    m.recharge_upgrade_allowed_groups = dedup_allowed;

    if !m.enable_recharge_level_upgrade && m.recharge_upgrade_rules.is_empty() {
        return Ok(());
    }

    let level_rows: Vec<(String, i64)> =
        sqlx::query_as(&state.db.format_query("SELECT group_key, is_default FROM user_levels"))
            .fetch_all(&state.db.pool)
            .await?;
    let level_map: std::collections::HashMap<String, i64> = level_rows.into_iter().collect();

    if m.enable_recharge_level_upgrade {
        if m.recharge_upgrade_rules.is_empty() {
            return Err(AppError::BadRequest(
                "开启充值直升用户等级时，请至少配置一条有效的阶梯规则".to_string(),
            ));
        }
        for rule in &mut m.recharge_upgrade_rules {
            let rt = effective_recharge_rule_type(rule, &m.recharge_upgrade_basis).to_string();
            rule.rule_type = rt;
            if !rule.min_amount.is_finite() || rule.min_amount <= 0.0 {
                return Err(AppError::BadRequest(
                    "充值直升阶梯规则的达标金额必须大于 0".to_string(),
                ));
            }
            let gk = rule.target_group_key.trim().to_string();
            if gk.is_empty() {
                return Err(AppError::BadRequest(
                    "充值直升阶梯规则必须选择目标用户等级".to_string(),
                ));
            }
            match level_map.get(&gk) {
                None => {
                    return Err(AppError::BadRequest(format!(
                        "充值直升目标用户等级「{}」不存在或已被删除",
                        gk
                    )));
                }
                Some(&is_def) if is_def == 1 || gk == "default" => {
                    return Err(AppError::BadRequest(
                        "充值直升目标等级不能选择默认注册等级".to_string(),
                    ));
                }
                _ => {}
            }
            rule.target_group_key = gk;
        }
    }
    Ok(())
}

pub fn default_database_settings() -> DatabaseSettings {
    DatabaseSettings {
        db_type: "postgres".to_string(),
        host: "localhost".to_string(),
        port: 5432,
        database: "postgres".to_string(),
        username: "postgres".to_string(),
        password: "postgres".to_string(),
        ssl_mode: false,
    }
}

pub fn default_agreement_settings() -> AgreementSettings {
    AgreementSettings::default()
}

fn format_commit_date(raw_date: &str) -> String {
    let trimmed = raw_date.trim();
    if trimmed.is_empty() {
        return "-".to_string();
    }
    if trimmed.contains("(UTC") || trimmed.ends_with("UTC") {
        return trimmed.to_string();
    }
    if let Some((dt, tz)) = trimmed.rsplit_once(' ') {
        if (tz.starts_with('+') || tz.starts_with('-')) && (tz.len() == 5 || tz.len() == 6) {
            let sign = &tz[0..1];
            let rest = &tz[1..];
            let parts: Vec<&str> = if rest.contains(':') {
                rest.split(':').collect()
            } else if rest.len() == 4 {
                vec![&rest[0..2], &rest[2..4]]
            } else {
                vec![]
            };
            if parts.len() == 2 {
                let hours: u32 = parts[0].parse().unwrap_or(0);
                let minutes: u32 = parts[1].parse().unwrap_or(0);
                let tz_suffix = if hours == 0 && minutes == 0 {
                    "(UTC)".to_string()
                } else if minutes == 0 {
                    format!("(UTC{}{})", sign, hours)
                } else {
                    format!("(UTC{}{}:{:02})", sign, hours, minutes)
                };
                return format!("{} {}", dt, tz_suffix);
            }
        }
    }
    trimmed.to_string()
}

fn extract_commit_ymd(raw_date: &str) -> Option<(i32, u32, u32)> {
    let date_part = raw_date.trim().split_whitespace().next()?;
    let mut segs = date_part.split('-');
    let year: i32 = segs.next()?.parse().ok()?;
    let month: u32 = segs.next()?.parse().ok()?;
    let day: u32 = segs.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((year, month, day))
}

/// 版本号规则：2026 基准年为 10，每跨一年递增 10（2027->20, 2028->30...），直接拼接两位月日；
/// 同一天多次提交时，从第 2 次起追加 `.序号`（如 v1.0.101110、v1.0.101110.2）。
fn format_commit_version(raw_date: &str, same_day_seq: usize) -> String {
    if let Some((year, month, day)) = extract_commit_ymd(raw_date) {
        let year_prefix = ((year - 2026).max(0) + 1) * 10;
        let base = format!("v1.0.{year_prefix}{month:02}{day:02}");
        if same_day_seq > 1 {
            format!("{base}.{same_day_seq}")
        } else {
            base
        }
    } else {
        "v1.0.10".to_string()
    }
}

fn parse_git_log_commits(raw: &str, limit: usize) -> Vec<serde_json::Value> {
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut day_totals: std::collections::HashMap<(i32, u32, u32), usize> =
        std::collections::HashMap::new();
    for line in &lines {
        let raw_date = line.split('\x1F').nth(3).unwrap_or("");
        if let Some(ymd) = extract_commit_ymd(raw_date) {
            *day_totals.entry(ymd).or_insert(0) += 1;
        }
    }

    let mut day_seen_newer: std::collections::HashMap<(i32, u32, u32), usize> =
        std::collections::HashMap::new();
    let mut commits = Vec::with_capacity(lines.len().min(limit));

    for (i, line) in lines.iter().enumerate() {
        let parts: Vec<&str> = line.split('\x1F').collect();
        let raw_date = *parts.get(3).unwrap_or(&"");
        let same_day_seq = if let Some(ymd) = extract_commit_ymd(raw_date) {
            let seen = day_seen_newer.entry(ymd).or_insert(0);
            let total = day_totals.get(&ymd).copied().unwrap_or(1);
            let seq = total.saturating_sub(*seen).max(1);
            *seen += 1;
            seq
        } else {
            1
        };

        if i >= limit {
            continue;
        }

        let version = parts
            .get(5)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format_commit_version(raw_date, same_day_seq));
        let hash = parts.first().unwrap_or(&"").to_string();
        let short_hash = parts.get(1).unwrap_or(&"").to_string();
        let raw_author = parts.get(2).unwrap_or(&"").to_string();
        let author = if raw_author.chars().count() > 2 {
            let chars: Vec<char> = raw_author.chars().collect();
            format!(
                "{}***{}",
                chars.first().unwrap_or(&'a'),
                chars.last().unwrap_or(&'z')
            )
        } else if raw_author.chars().count() == 2 {
            let chars: Vec<char> = raw_author.chars().collect();
            format!("{}*", chars.first().unwrap_or(&'a'))
        } else {
            raw_author
        };
        let date = format_commit_date(raw_date);
        let message = parts.get(4).unwrap_or(&"").replace('\n', " ");

        commits.push(serde_json::json!({
            "index": i,
            "is_current": i == 0,
            "version": version,
            "hash": hash,
            "short_hash": short_hash,
            "author": author,
            "date": date,
            "message": message
        }));
    }
    commits
}

fn load_system_commits() -> Vec<serde_json::Value> {
    // 优先动态调用 git log 获取最新提交记录（无论 debug/release 模式）
    if std::path::Path::new("../.git").exists() || std::path::Path::new(".git").exists() {
        if let Ok(out) = std::process::Command::new("git")
            .args([
                "log",
                "-200",
                "--format=%H\x1F%h\x1F%an\x1F%cd\x1F%s",
                "--date=format:%Y-%m-%d %H:%M:%S %z",
            ])
            .output()
        {
            if out.status.success() {
                let raw = String::from_utf8_lossy(&out.stdout);
                let commits = parse_git_log_commits(&raw, 10);
                if !commits.is_empty() {
                    return commits;
                }
            }
        }
    }

    // git 不可用时回退到编译期预生成的静态数据
    let static_commits_json = include_str!(concat!(env!("OUT_DIR"), "/git_commits.json"));
    let mut commits: Vec<serde_json::Value> =
        serde_json::from_str(static_commits_json).unwrap_or_else(|_| {
            vec![serde_json::json!({
                "index": 0,
                "is_current": true,
                "version": "unknown",
                "hash": "",
                "short_hash": "------",
                "author": "N/A",
                "date": "N/A",
                "message": "版本信息不可用",
            })]
        });

    // 兼容旧版编译产物（如 version 仍为短格式 v1.0.10）：按 date 自动升级为新规则版本号
    let mut day_totals: std::collections::HashMap<(i32, u32, u32), usize> =
        std::collections::HashMap::new();
    for item in &commits {
        let raw_date = item.get("date").and_then(|v| v.as_str()).unwrap_or("");
        if let Some(ymd) = extract_commit_ymd(raw_date) {
            *day_totals.entry(ymd).or_insert(0) += 1;
        }
    }
    let mut day_seen_newer: std::collections::HashMap<(i32, u32, u32), usize> =
        std::collections::HashMap::new();
    for item in &mut commits {
        let raw_date = item
            .get("date")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let Some(ymd) = extract_commit_ymd(&raw_date) else {
            continue;
        };
        let seen = day_seen_newer.entry(ymd).or_insert(0);
        let total = day_totals.get(&ymd).copied().unwrap_or(1);
        let seq = total.saturating_sub(*seen).max(1);
        *seen += 1;

        let cur_ver = item.get("version").and_then(|v| v.as_str()).unwrap_or("");
        if cur_ver.len() <= "v1.0.10".len() {
            item["version"] = serde_json::Value::String(format_commit_version(&raw_date, seq));
        }
    }

    commits
}

fn current_system_version() -> String {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    static CACHE: Mutex<Option<(Instant, String)>> = Mutex::new(None);
    if let Ok(guard) = CACHE.lock() {
        if let Some((ts, ref ver)) = *guard {
            if ts.elapsed() < Duration::from_secs(10) {
                return ver.clone();
            }
        }
    }

    let ver = load_system_commits()
        .first()
        .and_then(|c| c.get("version"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty() && *s != "unknown")
        .unwrap_or("v1.0.10")
        .to_string();

    if let Ok(mut guard) = CACHE.lock() {
        *guard = Some((Instant::now(), ver.clone()));
    }
    ver
}

pub async fn system_about(
    State(state): State<Arc<AppState>>,
    req: axum::extract::Request,
) -> AppResult<Json<serde_json::Value>> {
    let claims = req
        .extensions()
        .get::<crate::auth::Claims>()
        .ok_or(AppError::Unauthorized)?;
    crate::admin_permission::require_admin_view(
        &state,
        claims,
        "settings.basic|settings.database",
        "无系统信息查看权限",
    )
    .await?;
    let commits = load_system_commits();
    let current = commits.first().cloned().unwrap_or(serde_json::json!({}));
    let version = current
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("-");

    let headers = req.headers();
    let hdr_str = |name: &str| -> Option<String> {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
    };
    let peer = crate::services::runtime_info::RequestPeerContext {
        peer_ip: req
            .extensions()
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
            .map(|ci| ci.0.ip()),
        fe_id_header: hdr_str("x-tb-frontend-id"),
        fe_server_header: hdr_str("x-tb-frontend-server"),
        forwarded_for: hdr_str("x-forwarded-for").or_else(|| hdr_str("x-real-ip")),
    };
    let runtime =
        crate::services::runtime_info::collect_full_topology(version, &state.db.pool, peer).await;

    Ok(Json(serde_json::json!({
        "success": true,
        "current": current,
        "commits": commits,
        "runtime": runtime,
        "is_open_source": cfg!(not(feature = "commercial_plugins")),
    })))
}

pub fn default_menu_config_settings() -> crate::models::MenuConfigSettings {
    crate::models::MenuConfigSettings {
        items: vec![
            crate::models::MenuItemConfig {
                key: "/dashboard".to_string(),
                label_zh: "系统概览".to_string(),
                label_en: "Dashboard".to_string(),
                icon: "DashboardOutlined".to_string(),
                enabled: true,
                sort_order: 1,
                allowed_levels: "all".to_string(),
            },
            crate::models::MenuItemConfig {
                key: "/playground".to_string(),
                label_zh: "创作中心".to_string(),
                label_en: "Playground".to_string(),
                icon: "ExperimentOutlined".to_string(),
                enabled: true,
                sort_order: 2,
                allowed_levels: "all".to_string(),
            },
            crate::models::MenuItemConfig {
                key: "/playground-2026".to_string(),
                label_zh: "创作中心2026".to_string(),
                label_en: "Playground 2026".to_string(),
                icon: "ExperimentOutlined".to_string(),
                enabled: true,
                sort_order: 3,
                allowed_levels: "all".to_string(),
            },
            crate::models::MenuItemConfig {
                key: "/docs".to_string(),
                label_zh: "中继接口".to_string(),
                label_en: "Relay API".to_string(),
                icon: "RocketOutlined".to_string(),
                enabled: true,
                sort_order: 4,
                allowed_levels: "all".to_string(),
            },
            crate::models::MenuItemConfig {
                key: "/apikeys".to_string(),
                label_zh: "令牌管理".to_string(),
                label_en: "API Keys".to_string(),
                icon: "KeyOutlined".to_string(),
                enabled: true,
                sort_order: 5,
                allowed_levels: "all".to_string(),
            },
            crate::models::MenuItemConfig {
                key: "/logs".to_string(),
                label_zh: "调用日志".to_string(),
                label_en: "Logs".to_string(),
                icon: "HistoryOutlined".to_string(),
                enabled: true,
                sort_order: 6,
                allowed_levels: "all".to_string(),
            },
            crate::models::MenuItemConfig {
                key: "/task-logs".to_string(),
                label_zh: "任务日志".to_string(),
                label_en: "Task Logs".to_string(),
                icon: "ScheduleOutlined".to_string(),
                enabled: true,
                sort_order: 7,
                allowed_levels: "all".to_string(),
            },
            crate::models::MenuItemConfig {
                key: "/advanced-marketing".to_string(),
                label_zh: "高级推广".to_string(),
                label_en: "Advanced Marketing".to_string(),
                icon: "TeamOutlined".to_string(),
                enabled: true,
                sort_order: 10,
                allowed_levels: "all".to_string(),
            },
            crate::models::MenuItemConfig {
                key: "/wallet".to_string(),
                label_zh: "我的钱包".to_string(),
                label_en: "Wallet".to_string(),
                icon: "WalletOutlined".to_string(),
                enabled: true,
                sort_order: 11,
                allowed_levels: "all".to_string(),
            },
            crate::models::MenuItemConfig {
                key: "/profile".to_string(),
                label_zh: "个人中心".to_string(),
                label_en: "Profile".to_string(),
                icon: "UserOutlined".to_string(),
                enabled: true,
                sort_order: 12,
                allowed_levels: "all".to_string(),
            },
        ],
    }
}

/// 手动触发一次全量系统日常维护（用量统计/大字段清理/错误清理/冷行归档/临时存储清理）
pub async fn trigger_maintenance(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AdminContext>,
) -> AppResult<Json<serde_json::Value>> {
    require_edit(&ctx, "settings.database")?;

    let state_clone = state.clone();
    tokio::spawn(async move {
        crate::workers::run_daily_maintenance_job(&state_clone).await;
    });

    Ok(Json(serde_json::json!({
        "success": true,
        "message": "全量系统日常维护任务已在后台触发执行"
    })))
}

const DEFAULT_FAVICON_SVG: &str = include_str!("../../../frontend/public/favicon.svg");

/// `/favicon.ico` 与 `/favicon.svg`。站点设置了别的图标就跳过去，否则返回程序自带的图标；卡池模式下返回 404 防图标指纹暴露。
pub async fn site_favicon(State(state): State<Arc<AppState>>) -> axum::response::Response {
    let site = get_setting(&state, "site_settings", default_site_settings())
        .await
        .unwrap_or_else(|_| default_site_settings());
    if site.is_card_pool_mode() {
        return (
            axum::http::StatusCode::NOT_FOUND,
            [(axum::http::header::CACHE_CONTROL, "private, no-store")],
        )
            .into_response();
    }
    let favicon = site.favicon;
    if let Some(target) = favicon_redirect_target(favicon.trim()) {
        return Redirect::temporary(&target).into_response();
    }
    (
        [
            (axum::http::header::CONTENT_TYPE, "image/svg+xml"),
            (axum::http::header::CACHE_CONTROL, "public, max-age=300"),
        ],
        DEFAULT_FAVICON_SVG,
    )
        .into_response()
}

fn favicon_redirect_target(favicon: &str) -> Option<String> {
    if favicon.is_empty() || favicon.starts_with("data:") {
        return None;
    }
    let path = favicon.split('?').next().unwrap_or(favicon);
    let bare = path.trim_start_matches('/');
    if bare == "favicon.ico" || bare == "favicon.svg" {
        return None;
    }
    if favicon.starts_with("https://") || favicon.starts_with("http://") || favicon.starts_with('/')
    {
        return Some(favicon.to_string());
    }
    Some(format!("/{favicon}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infini_masked_edit_preserves_secrets_and_old_sites_start_disabled() {
        use crate::models::PaymentInfiniSettings;
        let flags = PaymentGatewayEnableFlags::default();
        let channels = merge_payment_channels_ui(None, &flags);
        let public = build_public_payment_channels(&channels, &flags);
        assert!(!public.iter().find(|item| item.id == "infini").unwrap().enabled);

        let current = PaymentInfiniSettings {
            key_id: "123456789ABCDEFGHJKLMNPQRSTUVWXY".into(),
            merchant_private_key: "test PEM".into(),
            webhook_secret: "test webhook secret".into(),
            ..Default::default()
        };
        let mut displayed = current.clone();
        mask_non_empty_secret(&mut displayed.merchant_private_key);
        mask_non_empty_secret(&mut displayed.webhook_secret);
        assert_eq!(displayed.merchant_private_key, "******");
        assert_eq!(displayed.webhook_secret, "******");
        displayed.enabled = true;
        let next = merge_patch(&current, &serde_json::to_value(displayed).unwrap()).unwrap();
        assert!(next.enabled && next.credentials_configured());
        assert_eq!(next.merchant_private_key, current.merchant_private_key);
        assert_eq!(next.webhook_secret, current.webhook_secret);
    }

    #[test]
    fn partial_blacklist_patch_heals_empty_enabled_whitelist() {
        let mut current = default_site_settings();
        current.ip_whitelist_enabled = true;
        current.ip_whitelist.clear();

        let patch = serde_json::json!({
            "ip_blacklist_enabled": true,
            "ip_blacklist": ["198.51.100.176"],
        });

        let merged = merge_and_validate_site_patch(&current, &patch).unwrap();
        assert!(merged.ip_blacklist_enabled);
        assert_eq!(merged.ip_blacklist, vec!["198.51.100.176".to_string()]);
        assert!(merged.ip_whitelist_enabled);
        assert_eq!(
            merged.ip_whitelist,
            crate::models::settings::default_registration_ip_whitelist()
        );
    }

    #[test]
    fn explicit_empty_whitelist_when_enabled_is_rejected() {
        let current = default_site_settings();
        let patch = serde_json::json!({
            "ip_whitelist_enabled": true,
            "ip_whitelist": [],
        });

        let err = merge_and_validate_site_patch(&current, &patch).unwrap_err();
        assert!(matches!(err, AppError::BadRequest(msg) if msg.contains("已开启注册 IP 白名单")));
    }

    #[test]
    fn empty_blacklist_when_enabled_is_allowed() {
        let current = default_site_settings();
        let patch = serde_json::json!({
            "ip_blacklist_enabled": true,
            "ip_blacklist": [],
        });

        let merged = merge_and_validate_site_patch(&current, &patch).unwrap();
        assert!(merged.ip_blacklist_enabled);
        assert!(merged.ip_blacklist.is_empty());
    }

    #[test]
    fn blacklist_and_whitelist_same_ip_or_cidr_is_rejected_while_sub_exception_is_allowed() {
        let current = default_site_settings();
        // 完全相同的网段（含非规范主机位 192.168.1.5/24）互斥拒绝
        let patch_same_subnet = serde_json::json!({
            "ip_blacklist_enabled": true,
            "ip_blacklist": ["192.168.1.5/24"],
        });
        let err = merge_and_validate_site_patch(&current, &patch_same_subnet).unwrap_err();
        assert!(matches!(err, AppError::BadRequest(msg) if msg.contains("黑白名单互斥")));

        // 白名单有 127.0.0.0/24、192.168.1.0/24，黑名单单独封禁具体单 IP 127.0.0.1（/32 例外）允许通过
        let patch_sub_exception = serde_json::json!({
            "ip_blacklist_enabled": true,
            "ip_blacklist": ["127.0.0.1"],
        });
        let merged = merge_and_validate_site_patch(&current, &patch_sub_exception).unwrap();
        assert_eq!(merged.ip_blacklist, vec!["127.0.0.1".to_string()]);
    }

    #[test]
    fn overlapping_entries_within_same_list_is_rejected() {
        let current = default_site_settings();
        let patch = serde_json::json!({
            "ip_blacklist_enabled": true,
            "ip_blacklist": ["203.0.113.0/24", "203.0.113.42"],
        });
        let err = merge_and_validate_site_patch(&current, &patch).unwrap_err();
        assert!(matches!(err, AppError::BadRequest(msg) if msg.contains("包含冗余")));
    }

    #[test]
    fn registration_ip_limits_consistency_check() {
        let mut reg = default_registration_settings();
        assert!(reg.ip_rate_limit_enabled);
        assert_eq!(reg.ip_daily_limit, 3);
        assert_eq!(reg.ip_window_days, 30);
        assert_eq!(reg.ip_window_limit, 10);
        assert!(validate_registration_settings(&reg).is_ok());

        reg.ip_daily_limit = 10;
        reg.ip_window_days = 30;
        reg.ip_window_limit = 5;
        let err = validate_registration_settings(&reg).unwrap_err();
        assert!(matches!(err, AppError::BadRequest(msg) if msg.contains("不能小于每日最多注册个数")));

        reg.ip_window_limit = 10;
        reg.ip_daily_limit = 3;
        assert!(validate_registration_settings(&reg).is_ok());
    }

    #[test]
    fn settings_image_mime_accepts_images_and_ico_fallback() {
        assert_eq!(
            super::resolve_settings_image_mime("image/png", "png"),
            Some("image/png")
        );
        assert_eq!(
            super::resolve_settings_image_mime("image/svg+xml", "svg"),
            Some("image/svg+xml")
        );
        assert_eq!(
            super::resolve_settings_image_mime("image/vnd.microsoft.icon", "ico"),
            Some("image/vnd.microsoft.icon")
        );
        assert_eq!(
            super::resolve_settings_image_mime("", "ico"),
            Some("image/x-icon")
        );
        assert_eq!(
            super::resolve_settings_image_mime("application/octet-stream", "ico"),
            Some("image/x-icon")
        );
        assert_eq!(super::resolve_settings_image_mime("text/html", "ico"), None);
        assert_eq!(
            super::resolve_settings_image_mime("application/octet-stream", "png"),
            None
        );
    }

    #[test]
    fn favicon_route_does_not_redirect_to_itself() {
        assert_eq!(super::favicon_redirect_target(""), None);
        assert_eq!(super::favicon_redirect_target("data:image/png;base64,aa"), None);
        assert_eq!(super::favicon_redirect_target("/favicon.ico"), None);
        assert_eq!(super::favicon_redirect_target("/favicon.svg"), None);
        assert_eq!(
            super::favicon_redirect_target("/uploads/logo.png").as_deref(),
            Some("/uploads/logo.png")
        );
        assert_eq!(
            super::favicon_redirect_target("https://cdn.example/a.png").as_deref(),
            Some("https://cdn.example/a.png")
        );
    }

    #[test]
    fn commit_version_format_follows_year_mmdd_and_same_day_seq() {
        assert_eq!(
            super::format_commit_version("2026-11-10 08:30:00 +0800", 1),
            "v1.0.101110"
        );
        assert_eq!(
            super::format_commit_version("2026-11-10 14:20:00 +0800", 2),
            "v1.0.101110.2"
        );
        assert_eq!(
            super::format_commit_version("2027-01-05 09:00:00 +0800", 1),
            "v1.0.200105"
        );
        assert_eq!(
            super::format_commit_version("2027-01-05 18:00:00 +0800", 3),
            "v1.0.200105.3"
        );
        assert_eq!(
            super::format_commit_version("2028-12-31 23:59:59 +0800", 1),
            "v1.0.301231"
        );

        let sample_log = concat!(
            "h3\x1Fs3\x1Falice\x1F2026-11-10 18:00:00 +0800\x1Fsecond today\n",
            "h2\x1Fs2\x1Falice\x1F2026-11-10 10:00:00 +0800\x1Ffirst today\n",
            "h1\x1Fs1\x1Fbob\x1F2026-11-09 20:00:00 +0800\x1Fyesterday single\n",
        );
        let parsed = super::parse_git_log_commits(sample_log, 10);
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0]["version"], "v1.0.101110.2");
        assert_eq!(parsed[1]["version"], "v1.0.101110");
        assert_eq!(parsed[2]["version"], "v1.0.101109");
    }

    #[test]
    fn initial_auth_defaults_only_enable_username_login_and_registration() {
        let reg = default_registration_settings();
        assert!(reg.enable_username_registration);
        assert!(!reg.enable_email_registration);
        assert!(!reg.enable_mobile_registration);
        assert!(!reg.enable_wechat_registration);
        assert!(!reg.enable_google_registration);
        assert!(!reg.enable_password_recovery);

        let login = default_login_settings();
        assert!(login.enable_username_login);
        assert!(!login.enable_mobile_login);
        assert!(!login.enable_email_login);
        assert!(!login.enable_wechat_login);
        assert!(!login.enable_google_login);
        assert!(!login.enable_mobile_password_recovery);
        assert!(!login.enable_email_password_recovery);
        assert!(!login.enable_totp_password_recovery);
        assert!(!login.enable_totp);
    }

    #[test]
    fn effective_password_recovery_respects_channel_flags_and_legacy_fallback() {
        let mut login = default_login_settings();
        // 默认全部关闭
        let off = login.effective_password_recovery(false);
        assert!(!off.any_enabled());

        // 存量老站点仅开 registration.enable_password_recovery 时平滑兼容旧前端规则
        let legacy_default = login.effective_password_recovery(true);
        assert!(legacy_default.email);
        assert!(!legacy_default.mobile);
        assert!(!legacy_default.totp);

        login.enable_mobile_login = true;
        let legacy_mobile = login.effective_password_recovery(true);
        assert!(legacy_mobile.mobile);
        assert!(!legacy_mobile.email);

        // 显式开启 2FA 找回但未启用用户端 2FA：不生效且不回退旧邮箱逻辑
        login.enable_totp_password_recovery = true;
        login.enable_totp = false;
        let totp_blocked = login.effective_password_recovery(true);
        assert!(!totp_blocked.any_enabled());
        assert!(!totp_blocked.totp);
        assert!(!totp_blocked.email);
        assert!(!totp_blocked.mobile);

        // 同时启用用户端 2FA 与 2FA 找回时生效
        login.enable_totp = true;
        let totp_active = login.effective_password_recovery(false);
        assert!(totp_active.any_enabled());
        assert!(totp_active.totp);
        assert!(!totp_active.mobile);
        assert!(!totp_active.email);
    }

    #[test]
    fn sms_settings_providers_are_independent_and_migrate_legacy_flat_config() {
        // 模拟旧库只有顶层扁平火山引擎配置、尚未落盘 providers 字典
        let legacy_volc = SmsSettings {
            provider: "volcengine".to_string(),
            secret_id: "AKLT_VOLC".to_string(),
            secret_key: "SK_VOLC_REAL".to_string(),
            sdk_app_id: "demo0001".to_string(),
            sign_name: "火山签名".to_string(),
            template_id: "ST_VOLC_CODE".to_string(),
            balance_template_id: "ST_VOLC_BAL".to_string(),
            code_param: "1".to_string(),
            providers: Default::default(),
        };

        // 切换到腾讯云并保存（新前端格式）
        let tx_patch = serde_json::json!({
            "provider": "tencent",
            "providers": {
                "tencent": {
                    "secret_id": "AKID_TX",
                    "secret_key": "SK_TX_REAL",
                    "sdk_app_id": "1400000001",
                    "sign_name": "腾讯签名",
                    "template_id": "123456",
                    "balance_template_id": "",
                    "code_param": "code"
                }
            }
        });
        let after_tx = super::resolve_merged_sms_settings(&legacy_volc, &tx_patch).unwrap();
        assert_eq!(after_tx.provider, "tencent");
        assert_eq!(after_tx.secret_id, "AKID_TX");
        assert_eq!(after_tx.secret_key, "SK_TX_REAL");
        assert_eq!(after_tx.sign_name, "腾讯签名");
        assert_eq!(after_tx.balance_template_id, "");
        // 旧火山引擎配置被无损保留在 providers["volcengine"]
        let saved_volc = after_tx.providers.get("volcengine").expect("volc preserved");
        assert_eq!(saved_volc.secret_id, "AKLT_VOLC");
        assert_eq!(saved_volc.secret_key, "SK_VOLC_REAL");
        assert_eq!(saved_volc.sdk_app_id, "demo0001");
        assert_eq!(saved_volc.balance_template_id, "ST_VOLC_BAL");
        assert_eq!(saved_volc.code_param, "1");
        // 若已开启余额短信提醒，切到无余额模板的腾讯云会被跨配置校验拦截
        assert!(crate::services::sms::ensure_balance_sms_config(true, &after_tx).is_err());

        // 切回火山引擎且密钥提交脱敏占位符 ******，原密钥不丢失、腾讯云槽位不受影响
        let volc_patch = serde_json::json!({
            "provider": "volcengine",
            "providers": {
                "volcengine": {
                    "secret_id": "AKLT_VOLC",
                    "secret_key": "******",
                    "sdk_app_id": "demo0001",
                    "sign_name": "火山新签名",
                    "template_id": "ST_VOLC_CODE",
                    "balance_template_id": "ST_VOLC_BAL",
                    "code_param": "1"
                }
            }
        });
        let after_volc = super::resolve_merged_sms_settings(&after_tx, &volc_patch).unwrap();
        assert_eq!(after_volc.provider, "volcengine");
        assert_eq!(after_volc.secret_key, "SK_VOLC_REAL");
        assert_eq!(after_volc.sign_name, "火山新签名");
        assert_eq!(after_volc.balance_template_id, "ST_VOLC_BAL");
        assert!(crate::services::sms::ensure_balance_sms_config(true, &after_volc).is_ok());
        assert_eq!(
            after_volc.providers.get("tencent").unwrap().secret_id,
            "AKID_TX"
        );
        assert_eq!(
            after_volc.providers.get("tencent").unwrap().secret_key,
            "SK_TX_REAL"
        );
    }

    #[test]
    fn public_settings_strips_invoice_secrets_and_anon_payment_keys() {
        let raw_inv = serde_json::json!({
            "invoice_enabled": true,
            "invoice_mode": "china",
            "invoice_currency_symbol": "¥",
            "invoice_show_invoices": true,
            "invoice_show_receipts": false,
            "invoice_company_name": "示例科技有限公司",
            "invoice_tax_id": "91110108MA00TEST99",
            "invoice_contact_email": "finance@example.com",
            "invoice_company_address": "北京市海淀区测试路 88 号",
            "invoice_company_phone": "010-88886666",
            "invoice_sellers": [{
                "id": "seller_1",
                "company_name": "示例科技有限公司",
                "tax_id": "91110108MA00TEST99",
                "bank_name": "招商银行北京分行",
                "bank_account": "6225880199998888"
            }]
        });
        let public_inv: crate::models::PublicInvoiceSettings =
            serde_json::from_value(raw_inv).unwrap();

        let mut anon = crate::models::PublicSettings {
            merchant: None,
            merchant_domain: false,
            is_open_source: false,
            system_version: String::new(),
            site: super::default_site_settings(),
            currency: super::default_currency_settings(),
            login: super::default_login_settings(),
            registration: crate::models::PublicRegistrationSettings::from(
                &super::default_registration_settings(),
            ),
            marketing: crate::models::PublicMarketingSettings::from(
                &super::default_marketing_settings(),
            ),
            payment: None,
            payment_channels: Vec::new(),
            payment_display_order: Vec::new(),
            agreement: super::default_agreement_settings(),
            wechat_oauth_app_id: None,
            wechat_oauth_callback_domain: None,
            google_oauth_client_id: None,
            menu_config: None,
            notification: crate::models::PublicNotificationSettings::from(
                &crate::models::NotificationSettings::default(),
            ),
            invoices: Some(public_inv),
            recharge_promotions: Vec::new(),
            admin_api_prefix: None,
            auth_invalid: false,
        };

        let val = serde_json::to_value(&anon).unwrap();
        assert_eq!(val["invoices"]["invoice_mode"], "china");
        assert_eq!(val["invoices"]["invoice_currency_symbol"], "¥");
        assert_eq!(val["invoices"]["invoice_show_receipts"], false);
        let obj = val.as_object().unwrap();
        for omitted in [
            "payment",
            "payment_channels",
            "payment_display_order",
            "recharge_promotions",
            "admin_api_prefix",
            "auth_invalid",
        ] {
            assert!(!obj.contains_key(omitted), "anon must omit {omitted}");
        }
        let raw = serde_json::to_string(&val).unwrap();
        for secret in [
            "invoice_sellers",
            "91110108MA00TEST99",
            "6225880199998888",
            "招商银行北京分行",
            "finance@example.com",
            "010-88886666",
            "北京市海淀区测试路",
        ] {
            assert!(!raw.contains(secret), "must not expose {secret}");
        }

        anon.payment = Some(crate::models::PublicPaymentStatus {
            alipay_enabled: true,
            ..Default::default()
        });
        assert_eq!(
            serde_json::to_value(&anon).unwrap()["payment"]["alipay_enabled"],
            true
        );
    }

    #[test]
    fn storage_settings_multi_profile_merge_preserves_secrets_and_validates() {
        let legacy: crate::models::StorageSettings = serde_json::from_value(serde_json::json!({
            "default_provider": "tos",
            "tos_access_key": "AK_OLD_TOS",
            "tos_secret_key": "SK_OLD_TOS_REAL",
            "tos_endpoint": "https://tos-cn-beijing.volces.com",
            "tos_region": "cn-beijing",
            "tos_bucket": "old-bj-bucket"
        }))
        .unwrap();

        // 新增第二个火山 TOS + 一个腾讯云 COS，保留旧 TOS 脱敏密钥并切换默认到第二个 TOS
        let patch = serde_json::json!({
            "default_profile_id": "tos_hk",
            "profiles": [
                {
                    "id": "legacy_tos",
                    "name": "火山北京主桶",
                    "provider": "tos",
                    "access_key": "******",
                    "secret_key": "******",
                    "endpoint": "https://tos-cn-beijing.volces.com",
                    "region": "cn-beijing",
                    "bucket": "old-bj-bucket"
                },
                {
                    "id": "tos_hk",
                    "name": "火山香港桶",
                    "provider": "tos",
                    "access_key": "AK_HK",
                    "secret_key": "SK_HK",
                    "endpoint": "https://tos-cn-hongkong.volces.com",
                    "region": "cn-hongkong",
                    "bucket": "hk-bucket"
                },
                {
                    "id": "cos_gz",
                    "name": "腾讯广州桶",
                    "provider": "cos",
                    "access_key": "COS_ID",
                    "secret_key": "COS_SK",
                    "endpoint": "https://cos.ap-guangzhou.myqcloud.com",
                    "region": "ap-guangzhou",
                    "bucket": "gz-1250000000"
                }
            ]
        });
        let merged = super::resolve_merged_storage_settings(&legacy, &patch).unwrap();
        assert_eq!(merged.profiles.len(), 3);
        assert_eq!(merged.default_profile_id, "tos_hk");
        assert_eq!(merged.default_provider, "tos");
        assert_eq!(merged.tos_bucket, "hk-bucket");
        assert_eq!(merged.cos_bucket, "gz-1250000000");
        assert_eq!(merged.find_profile("legacy_tos").unwrap().access_key, "AK_OLD_TOS");
        assert_eq!(merged.find_profile("legacy_tos").unwrap().secret_key, "SK_OLD_TOS_REAL");

        // 已有自定义多存储项时，拒绝旧版扁平提交防误清空
        let legacy_flat_patch = serde_json::json!({ "default_provider": "cos" });
        assert!(super::resolve_merged_storage_settings(&merged, &legacy_flat_patch).is_err());

        // 禁止把未配齐凭证的配置项设为站点默认
        let incomplete_default = serde_json::json!({
            "default_profile_id": "tos_bad",
            "profiles": [
                {
                    "id": "tos_bad",
                    "provider": "tos",
                    "access_key": "AK_ONLY",
                    "secret_key": "",
                    "endpoint": "",
                    "region": "",
                    "bucket": ""
                }
            ]
        });
        assert!(super::resolve_merged_storage_settings(&merged, &incomplete_default).is_err());

        // 删除当前默认项后自动清空 default_profile_id 与 legacy 镜像
        let removed_default = serde_json::json!({
            "default_profile_id": "tos_hk",
            "profiles": [
                {
                    "id": "cos_gz",
                    "name": "腾讯广州桶",
                    "provider": "cos",
                    "access_key": "COS_ID",
                    "secret_key": "******",
                    "endpoint": "https://cos.ap-guangzhou.myqcloud.com",
                    "region": "ap-guangzhou",
                    "bucket": "gz-1250000000"
                }
            ]
        });
        let after_del = super::resolve_merged_storage_settings(&merged, &removed_default).unwrap();
        assert_eq!(after_del.profiles.len(), 1);
        assert!(after_del.default_profile_id.is_empty());
        assert_eq!(after_del.default_provider, "none");
        assert!(after_del.tos_bucket.is_empty());
        assert_eq!(after_del.find_profile("cos_gz").unwrap().secret_key, "COS_SK");

        // 禁止保留字 ID、非法 Endpoint 主机名、以及大小写重复 ID
        for bad_id in ["none", "tos", "COS", "global", "bad/id"] {
            let bad = serde_json::json!({
                "default_profile_id": "",
                "profiles": [{
                    "id": bad_id,
                    "provider": "tos",
                    "access_key": "ak",
                    "secret_key": "sk",
                    "endpoint": "https://tos-cn-beijing.volces.com",
                    "region": "cn-beijing",
                    "bucket": "b1"
                }]
            });
            assert!(super::resolve_merged_storage_settings(&after_del, &bad).is_err(), "id={bad_id}");
        }
        // 未注册/未编译的对象存储服务商必须被拒绝
        let unknown_vendor = serde_json::json!({
            "default_profile_id": "x_1",
            "profiles": [{
                "id": "x_1",
                "name": "未知存储",
                "provider": "unknown_vendor",
                "access_key": "ID",
                "secret_key": "SK",
                "endpoint": "https://storage.example.com",
                "region": "",
                "bucket": "bucket-1"
            }]
        });
        assert!(super::resolve_merged_storage_settings(&after_del, &unknown_vendor).is_err());
        for bad_ep in [
            "https://evil.com@tos-cn-beijing.volces.com",
            "https://tos-cn-beijing.volces.com/extra",
            "localhost",
        ] {
            let bad = serde_json::json!({
                "default_profile_id": "",
                "profiles": [{
                    "id": "tos_ep_test",
                    "provider": "tos",
                    "access_key": "ak",
                    "secret_key": "sk",
                    "endpoint": bad_ep,
                    "region": "cn-beijing",
                    "bucket": "b1"
                }]
            });
            assert!(super::resolve_merged_storage_settings(&after_del, &bad).is_err(), "ep={bad_ep}");
        }
    }

    #[test]
    fn generate_initial_admin_path_avoids_predictable_default() {
        for _ in 0..256 {
            let p = super::generate_initial_admin_path();
            assert_ne!(p, "admin1688");
            assert_eq!(p.len(), 6);
            assert!(p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()));
            assert!(p.bytes().any(|b| b.is_ascii_lowercase()));
            assert!(p.bytes().any(|b| b.is_ascii_digit()));
            assert!(super::validate_new_admin_path(&p).is_ok(), "invalid generated path: {p}");
            assert!(
                !matches!(p.as_bytes(), [b'v', b'0'..=b'9', ..]),
                "collides with version prefix: {p}"
            );
            assert!(
                !super::RESERVED_ADMIN_PATHS
                    .iter()
                    .copied()
                    .any(|r| p.starts_with(r) || r.starts_with(p.as_str())),
                "collides with reserved path prefix: {p}"
            );
        }
        for bad in [
            "v2nqqx", "v1abc2", "v3xxxx", "v9xxxx", "v1beta", "api123", "mcp999", "ent888",
            "en1234", "zh9999", "vi8888", "ja1234", "ko1234", "home12", "docs12", "blog12",
            "portal", "static", "123456", "abcdef",
        ] {
            assert!(!super::is_safe_generated_admin_path(bad), "must reject candidate: {bad}");
        }
        for good in ["k7m2p9", "3x9q2a", "q8w4r6"] {
            assert!(super::is_safe_generated_admin_path(good), "must accept candidate: {good}");
        }
    }

    #[test]
    fn masked_payment_and_oauth_secrets_preserve_existing_values() {
        let stripe_sk = format!("{}{}", "sk_live_", "fixture_9999");
        let stripe_whsec = format!("{}{}", "whsec_", "fixture_8888");
        let cur_stripe = crate::models::PaymentStripeSettings {
            enabled: true,
            secret_key: stripe_sk.clone(),
            publishable_key: "pk_live_1234".to_string(),
            webhook_secret: stripe_whsec.clone(),
        };
        let patch = serde_json::json!({
            "enabled": true,
            "secret_key": "sk_l******9999",
            "publishable_key": "pk_live_5678",
            "webhook_secret": "whse******8888",
        });
        let merged = super::merge_patch(&cur_stripe, &patch).unwrap();
        assert_eq!(merged.secret_key, stripe_sk);
        assert_eq!(merged.webhook_secret, stripe_whsec);
        assert_eq!(merged.publishable_key, "pk_live_5678");

        let wechat_pem = format!(
            "-----BEGIN {}-----\nFIXTURE\n-----END {}-----",
            "PRIVATE KEY", "PRIVATE KEY"
        );
        let cur_wechat = crate::models::PaymentWechatSettings {
            api_v3_key: "fixture_v3_val_1234".to_string(),
            private_key: wechat_pem,
            ..Default::default()
        };
        let wechat_patch = serde_json::json!({
            "api_v3_key": "fixt******1234",
            "private_key": "******",
        });
        let merged_wechat = super::merge_patch(&cur_wechat, &wechat_patch).unwrap();
        assert_eq!(merged_wechat.api_v3_key, "fixture_v3_val_1234");
        assert!(merged_wechat.private_key.contains("FIXTURE"));

        let oauth_secret = format!("{}{}", "GOCSPX-", "fixture_9999");
        let cur_oauth = crate::models::GoogleOAuthSettings {
            client_id: "cid_1".to_string(),
            client_secret: oauth_secret.clone(),
        };
        let oauth_patch = serde_json::json!({
            "client_id": "cid_2",
            "client_secret": "GOCS******9999",
        });
        let merged_oauth = super::merge_patch(&cur_oauth, &oauth_patch).unwrap();
        assert_eq!(merged_oauth.client_secret, oauth_secret);
        assert_eq!(merged_oauth.client_id, "cid_2");
    }

    #[test]
    fn site_patch_normalizes_and_rejects_empty_admin_path() {
        let cur = super::default_site_settings();
        let merged =
            super::merge_and_validate_site_patch(&cur, &serde_json::json!({ "admin_path": " /ops-portal/ " }))
                .unwrap();
        assert_eq!(merged.admin_path, "ops-portal");

        assert!(
            super::merge_and_validate_site_patch(&cur, &serde_json::json!({ "admin_path": " / " }))
                .is_err()
        );
        for bad in [
            "login",
            "teams",
            "support",
            "ops/portal",
            "bad path",
            "api",
            "v1beta",
            "static",
            "kling",
            "anthropic",
            "compatible",
            "compatible-mode",
            "compatible-api",
            "text-to-video",
            "image-to-video",
            "omni-video",
            "draft-to-video",
            "zh-TW",
            "portal-root",
            "portal-published",
            "__tb_fe_runtime",
        ] {
            assert!(
                super::merge_and_validate_site_patch(
                    &cur,
                    &serde_json::json!({ "admin_path": bad })
                )
                .is_err(),
                "must reject invalid or reserved admin_path: {bad}"
            );
        }
    }

    #[test]
    fn login_settings_sudo_minutes_clamps_to_safe_bounds() {
        let mut s = super::default_login_settings();
        assert_eq!(s.effective_totp_sudo_minutes(), 15);
        s.totp_sudo_minutes = -5;
        assert_eq!(s.effective_totp_sudo_minutes(), 0);
        s.totp_sudo_minutes = 9999;
        assert_eq!(s.effective_totp_sudo_minutes(), 1440);
    }

    #[test]
    fn site_settings_mode_defaults_and_validation() {
        // 旧版 JSON 缺省 site_mode / site_maintenance 时自动回落为常规正常运行模式
        let legacy: crate::models::SiteSettings =
            serde_json::from_str(r#"{"name":"Legacy"}"#).unwrap();
        assert_eq!(legacy.resolved_site_mode(), "normal");
        assert!(!legacy.is_card_pool_mode());
        assert!(!legacy.is_maintenance_mode());

        let cur = super::default_site_settings();
        let maint = super::merge_and_validate_site_patch(
            &cur,
            &serde_json::json!({ "site_mode": "normal", "site_maintenance": true }),
        )
        .unwrap();
        assert_eq!(maint.site_mode, "normal");
        assert!(maint.is_maintenance_mode());
        assert!(!maint.is_card_pool_mode());

        // 切到卡池模式时运行时自动忽略 site_maintenance 开关
        let card_pool = super::merge_and_validate_site_patch(
            &maint,
            &serde_json::json!({ "site_mode": " CARD_POOL " }),
        )
        .unwrap();
        assert_eq!(card_pool.site_mode, "card_pool");
        assert!(card_pool.is_card_pool_mode());
        assert!(!card_pool.is_maintenance_mode());

        assert!(super::merge_and_validate_site_patch(
            &cur,
            &serde_json::json!({ "site_mode": "unknown_mode" }),
        )
        .is_err());
    }
}
