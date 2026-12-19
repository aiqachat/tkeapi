/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::api::settings::default_registration_settings;
use crate::auth;
use crate::error::{AppError, AppResult};
use crate::models::{
    normalize_company_doc_type, normalize_id_doc_type, normalize_kyc_status, normalize_kyc_type,
    normalize_validity_type, RegistrationSettings, UpsertUserKycRequest, UserKyc,
};
use crate::time_system::DbTs;
use crate::AppState;
use axum::{
    extract::{Extension, Multipart, Path, Query, State},
    http::{header, StatusCode},
    response::Response,
    Json,
};
use std::sync::Arc;

async fn load_registration(state: &AppState) -> AppResult<RegistrationSettings> {
    let val: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = ?"),
    )
    .bind("registration_settings")
    .fetch_optional(&state.db.pool)
    .await?;
    Ok(val
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_else(default_registration_settings))
}

pub(crate) fn decrypt_kyc_in_place(kyc: &mut UserKyc) {
    if let Some(ref mut v) = kyc.id_doc_number {
        if crate::auth::upstream_crypto::is_encrypted_secret(v) {
            *v = crate::auth::upstream_crypto::decrypt_secret(v);
        }
    }
    if let Some(ref mut v) = kyc.company_doc_number {
        if crate::auth::upstream_crypto::is_encrypted_secret(v) {
            *v = crate::auth::upstream_crypto::decrypt_secret(v);
        }
    }
}

fn encrypt_opt_doc_number(opt: Option<&str>) -> Option<String> {
    opt.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(crate::auth::upstream_crypto::encrypt_secret_if_ready)
}

async fn fetch_user_kyc_list(state: &AppState, user_id: &str) -> AppResult<Vec<UserKyc>> {
    let mut rows: Vec<UserKyc> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM user_kyc WHERE user_id = ? ORDER BY id ASC"),
    )
    .bind(user_id)
    .fetch_all(&state.db.pool)
    .await?;
    for row in &mut rows {
        decrypt_kyc_in_place(row);
    }
    Ok(rows)
}

async fn fetch_kyc_by_id(
    state: &AppState,
    user_id: &str,
    kyc_id: i64,
) -> AppResult<Option<UserKyc>> {
    let mut row: Option<UserKyc> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM user_kyc WHERE id = ? AND user_id = ?"),
    )
    .bind(kyc_id)
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;
    if let Some(ref mut kyc) = row {
        decrypt_kyc_in_place(kyc);
    }
    Ok(row)
}

async fn fetch_kyc(state: &AppState, user_id: &str) -> AppResult<UserKyc> {
    let mut row: Option<UserKyc> = sqlx::query_as(&state.db.format_query(
        "SELECT * FROM user_kyc WHERE user_id = ? ORDER BY is_default DESC, id DESC LIMIT 1",
    ))
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;
    if let Some(ref mut kyc) = row {
        decrypt_kyc_in_place(kyc);
    }
    Ok(row.unwrap_or_else(|| UserKyc::empty_for(user_id)))
}

fn empty_to_none(s: String) -> Option<String> {
    let t = s.trim().to_string();
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

/// 证件号 / 税号展示脱敏（与前端 maskDocNumber 规则一致且满足幂等性）：
/// 优先保留首尾各 4 位，中间按原字符数替换为 `*`；长度不足时对称缩短，≤ 2 位时全部掩码，绝不暴露明文。
pub(crate) fn mask_doc_number(raw: &str) -> String {
    let chars: Vec<char> = raw.trim().chars().collect();
    let n = chars.len();
    if n == 0 {
        return String::new();
    }
    if n <= 2 {
        return "*".repeat(n);
    }
    let mut keep = 4usize;
    while keep > 1 && keep * 2 >= n {
        keep -= 1;
    }
    let mut out = String::with_capacity(n);
    out.extend(&chars[..keep]);
    for _ in 0..(n - keep * 2) {
        out.push('*');
    }
    out.extend(&chars[n - keep..]);
    out
}

/// 用户端返回实名记录前统一脱敏：屏蔽真实证件号，去掉证件照片地址，并清理管理员内部备注与审核人字段。
fn sanitize_kyc_for_user(mut kyc: UserKyc) -> UserKyc {
    kyc.id_doc_number = kyc
        .id_doc_number
        .as_deref()
        .map(mask_doc_number)
        .filter(|s| !s.is_empty());
    kyc.company_doc_number = kyc
        .company_doc_number
        .as_deref()
        .map(mask_doc_number)
        .filter(|s| !s.is_empty());
    kyc.id_doc_front_url = None;
    kyc.id_doc_back_url = None;
    kyc.business_license_url = None;
    kyc.tax_registration_url = None;
    kyc.legal_notarization_url = None;
    kyc.admin_remark = None;
    kyc.reviewed_by = None;
    kyc
}

/// 解析写入时的证件号字段：
/// - 管理端直接按原样写入/保留；
/// - 用户端只接受当前激活主体字段（忽略表单附带的非激活主体脱敏回显，防跨主体脏写）；
/// - 用户端将脱敏回显值原样交回时，自动沿用数据库中的原真实证件号，防止用 `*` 覆盖真实数据；
/// - 用户端若提交包含 `*` 且与原脱敏串不匹配的残缺值，直接拒绝。
fn resolve_user_doc_number(
    incoming: Option<String>,
    existing: Option<String>,
    is_active_type: bool,
    is_admin: bool,
) -> AppResult<Option<String>> {
    if is_admin {
        return Ok(incoming.and_then(empty_to_none).or(existing));
    }
    if !is_active_type {
        return Ok(existing);
    }
    let Some(val) = incoming.and_then(empty_to_none) else {
        return Ok(existing);
    };
    if existing
        .as_deref()
        .is_some_and(|orig| mask_doc_number(orig) == val)
    {
        return Ok(existing);
    }
    if val.contains('*') {
        return Err(AppError::BadRequest(
            "如需修改证件号码，请重新输入完整的证件号码".to_string(),
        ));
    }
    Ok(Some(val))
}

fn parse_expire_at(raw: Option<&String>, validity_type: &str) -> AppResult<Option<DbTs>> {
    if validity_type != "expire_date" {
        return Ok(None);
    }
    let Some(s) = raw.map(|v| v.trim()).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    // 允许日期或完整时间戳
    let normalized = if s.len() == 10 {
        format!("{s}T23:59:59.000Z")
    } else {
        s.to_string()
    };
    let ts = DbTs::new(normalized);
    if ts.to_utc().is_none() {
        return Err(AppError::BadRequest("无效的证件到期日期".to_string()));
    }
    Ok(Some(ts))
}

fn validate_payload(
    kyc_type: &str,
    id_doc_type: Option<&str>,
    id_doc_number: Option<&str>,
    real_name: Option<&str>,
    personal_email: Option<&str>,
    _personal_phone: Option<&str>,
    company_name: Option<&str>,
    company_doc_type: Option<&str>,
    company_doc_number: Option<&str>,
    company_email: Option<&str>,
    _company_phone: Option<&str>,
    for_submit: bool,
) -> AppResult<()> {
    if !for_submit {
        match kyc_type {
            "personal" => {
                if let Some(email) = personal_email.map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    if !email.contains('@') {
                        return Err(AppError::BadRequest("联系邮箱格式不正确".to_string()));
                    }
                }
            }
            "enterprise" => {
                if let Some(email) = company_email.map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    if !email.contains('@') {
                        return Err(AppError::BadRequest("企业联系邮箱格式不正确".to_string()));
                    }
                }
            }
            _ => return Err(AppError::BadRequest("无效的实名类型".to_string())),
        }
        return Ok(());
    }
    match kyc_type {
        "personal" => {
            if real_name.map(|s| s.trim().is_empty()).unwrap_or(true) {
                return Err(AppError::BadRequest("请填写真实姓名".to_string()));
            }
            if id_doc_type.map(|s| s.trim().is_empty()).unwrap_or(true) {
                return Err(AppError::BadRequest("请选择证件类型".to_string()));
            }
            if id_doc_number.map(|s| s.trim().is_empty()).unwrap_or(true) {
                return Err(AppError::BadRequest("请填写证件号码".to_string()));
            }
            // 个人用户：联系邮箱必填，并校验格式
            let email = personal_email.map(|s| s.trim()).unwrap_or("");
            if email.is_empty() {
                return Err(AppError::BadRequest("请填写联系邮箱".to_string()));
            }
            if !email.contains('@') {
                return Err(AppError::BadRequest("联系邮箱格式不正确".to_string()));
            }
            // 个人用户：联系电话选填
        }
        "enterprise" => {
            if company_name.map(|s| s.trim().is_empty()).unwrap_or(true) {
                return Err(AppError::BadRequest("请填写企业名称".to_string()));
            }
            if company_doc_type
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
            {
                return Err(AppError::BadRequest("请选择企业证件类型".to_string()));
            }
            if company_doc_number
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
            {
                return Err(AppError::BadRequest("请填写企业证件号码".to_string()));
            }
            // 企业用户：企业联系邮箱必填，并校验格式
            let email = company_email.map(|s| s.trim()).unwrap_or("");
            if email.is_empty() {
                return Err(AppError::BadRequest("请填写企业联系邮箱".to_string()));
            }
            if !email.contains('@') {
                return Err(AppError::BadRequest("企业联系邮箱格式不正确".to_string()));
            }
            // 企业用户：企业联系电话选填
        }
        _ => return Err(AppError::BadRequest("无效的实名类型".to_string())),
    }
    Ok(())
}

async fn resolve_user_id(state: &AppState, user_id_or_uid: &str) -> AppResult<String> {
    let id: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM users WHERE id = ? OR uid = ? LIMIT 1"),
    )
    .bind(user_id_or_uid)
    .bind(user_id_or_uid)
    .fetch_optional(&state.db.pool)
    .await?;
    id.ok_or_else(|| AppError::NotFound("用户不存在".to_string()))
}

async fn insert_kyc_record(
    state: &AppState,
    user_id: &str,
    req: UpsertUserKycRequest,
    is_admin: bool,
    operator: Option<&str>,
    kyc_enabled: bool,
) -> AppResult<UserKyc> {
    let kyc_type = req
        .kyc_type
        .as_deref()
        .and_then(normalize_kyc_type)
        .unwrap_or("personal")
        .to_string();

    let validity_type = req
        .validity_type
        .as_deref()
        .and_then(normalize_validity_type)
        .unwrap_or("long_term")
        .to_string();

    let resolved_p_email = req.resolved_personal_email();
    let resolved_p_phone = req.resolved_personal_phone();
    let resolved_c_email = req.resolved_company_email();
    let resolved_c_phone = req.resolved_company_phone();

    let id_doc_number =
        resolve_user_doc_number(req.id_doc_number, None, kyc_type == "personal", is_admin)?;
    let company_doc_number = resolve_user_doc_number(
        req.company_doc_number,
        None,
        kyc_type == "enterprise",
        is_admin,
    )?;

    let (
        real_name,
        id_doc_type,
        personal_email,
        personal_phone,
        id_doc_front_url,
        id_doc_back_url,
        company_name,
        company_doc_type,
        company_email,
        company_phone,
        business_license_url,
        tax_registration_url,
        legal_notarization_url,
    ) = (
        req.real_name.and_then(empty_to_none),
        req.id_doc_type
            .as_deref()
            .and_then(normalize_id_doc_type)
            .map(|s| s.to_string()),
        resolved_p_email.and_then(empty_to_none),
        resolved_p_phone.and_then(empty_to_none),
        req.id_doc_front_url.and_then(empty_to_none),
        req.id_doc_back_url.and_then(empty_to_none),
        req.company_name.and_then(empty_to_none),
        req.company_doc_type
            .as_deref()
            .and_then(normalize_company_doc_type)
            .map(|s| s.to_string()),
        resolved_c_email.and_then(empty_to_none),
        resolved_c_phone.and_then(empty_to_none),
        req.business_license_url.and_then(empty_to_none),
        req.tax_registration_url.and_then(empty_to_none),
        req.legal_notarization_url.and_then(empty_to_none),
    );

    let expire_at = parse_expire_at(req.expire_at.as_ref(), &validity_type)?;

    let (status, reject_reason, admin_remark, reviewed_by, reviewed_at, submitted_at) = if is_admin
    {
        let status = match req.status.as_deref() {
            Some(v) => normalize_kyc_status(v)
                .ok_or_else(|| AppError::BadRequest("实名状态无效".to_string()))?
                .to_string(),
            None => "approved".to_string(),
        };
        let reject_reason = req.reject_reason.and_then(empty_to_none);
        let admin_remark = req.admin_remark.and_then(empty_to_none);
        let (reviewed_by, reviewed_at) = if matches!(status.as_str(), "approved" | "rejected") {
            (operator.map(|s| s.to_string()), Some(DbTs::now()))
        } else {
            (None, None)
        };
        let submitted_at = if status != "none" {
            Some(DbTs::now())
        } else {
            None
        };
        (
            status,
            reject_reason,
            admin_remark,
            reviewed_by,
            reviewed_at,
            submitted_at,
        )
    } else {
        validate_payload(
            &kyc_type,
            id_doc_type.as_deref(),
            id_doc_number.as_deref(),
            real_name.as_deref(),
            personal_email.as_deref(),
            personal_phone.as_deref(),
            company_name.as_deref(),
            company_doc_type.as_deref(),
            company_doc_number.as_deref(),
            company_email.as_deref(),
            company_phone.as_deref(),
            kyc_enabled,
        )?;
        let (status, submitted_at) = if kyc_enabled {
            ("pending".to_string(), Some(DbTs::now()))
        } else {
            ("none".to_string(), None)
        };
        (status, None, None, None, None, submitted_at)
    };

    if is_admin && matches!(status.as_str(), "approved" | "pending") {
        validate_payload(
            &kyc_type,
            id_doc_type.as_deref(),
            id_doc_number.as_deref(),
            real_name.as_deref(),
            personal_email.as_deref(),
            personal_phone.as_deref(),
            company_name.as_deref(),
            company_doc_type.as_deref(),
            company_doc_number.as_deref(),
            company_email.as_deref(),
            company_phone.as_deref(),
            true,
        )?;
    }

    let has_default: bool = sqlx::query_scalar(&state.db.format_query(
        "SELECT EXISTS(SELECT 1 FROM user_kyc WHERE user_id = ? AND is_default = TRUE)",
    ))
    .bind(user_id)
    .fetch_one(&state.db.pool)
    .await
    .unwrap_or(false);

    let is_default = req.is_default.unwrap_or(!has_default);
    if is_default {
        let _ = sqlx::query(
            &state
                .db
                .format_query("UPDATE user_kyc SET is_default = FALSE WHERE user_id = ?"),
        )
        .bind(user_id)
        .execute(&state.db.pool)
        .await;
    }

    let stored_id_doc_number = encrypt_opt_doc_number(id_doc_number.as_deref());
    let stored_company_doc_number = encrypt_opt_doc_number(company_doc_number.as_deref());

    let inserted_id: i64 = sqlx::query_scalar(
        &state.db.format_query(
            r#"INSERT INTO user_kyc (
                user_id, kyc_type, status, real_name, id_doc_type, id_doc_number, personal_email, personal_phone,
                id_doc_front_url, id_doc_back_url,
                company_name, company_doc_type, company_doc_number, company_email, company_phone,
                business_license_url, tax_registration_url, legal_notarization_url,
                validity_type, expire_at, reject_reason, admin_remark, is_default, reviewed_by, reviewed_at,
                submitted_at, created_at, updated_at
            ) VALUES (
                ?, ?, ?, ?, ?, ?, ?, ?,
                ?, ?,
                ?, ?, ?, ?, ?,
                ?, ?, ?,
                ?, ?, ?, ?, ?, ?, ?,
                ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
            ) RETURNING id"#,
        ),
    )
    .bind(user_id)
    .bind(&kyc_type)
    .bind(&status)
    .bind(&real_name)
    .bind(&id_doc_type)
    .bind(&stored_id_doc_number)
    .bind(&personal_email)
    .bind(&personal_phone)
    .bind(&id_doc_front_url)
    .bind(&id_doc_back_url)
    .bind(&company_name)
    .bind(&company_doc_type)
    .bind(&stored_company_doc_number)
    .bind(&company_email)
    .bind(&company_phone)
    .bind(&business_license_url)
    .bind(&tax_registration_url)
    .bind(&legal_notarization_url)
    .bind(&validity_type)
    .bind(&expire_at)
    .bind(&reject_reason)
    .bind(&admin_remark)
    .bind(is_default)
    .bind(&reviewed_by)
    .bind(&reviewed_at)
    .bind(&submitted_at)
    .fetch_one(&state.db.pool)
    .await?;

    fetch_kyc_by_id(state, user_id, inserted_id)
        .await?
        .ok_or_else(|| AppError::Internal("创建实名记录失败".to_string()))
}

async fn update_kyc_record(
    state: &AppState,
    user_id: &str,
    kyc_id: i64,
    req: UpsertUserKycRequest,
    is_admin: bool,
    operator: Option<&str>,
    kyc_enabled: bool,
) -> AppResult<UserKyc> {
    let existing = fetch_kyc_by_id(state, user_id, kyc_id)
        .await?
        .ok_or_else(|| AppError::NotFound("实名记录不存在".to_string()))?;

    let kyc_type = match req.kyc_type.as_deref() {
        Some(v) => normalize_kyc_type(v)
            .ok_or_else(|| AppError::BadRequest("实名类型仅支持个人或企业".to_string()))?
            .to_string(),
        None => existing.kyc_type.clone(),
    };

    let validity_type = match req.validity_type.as_deref() {
        Some(v) => normalize_validity_type(v)
            .ok_or_else(|| AppError::BadRequest("有效期类型无效".to_string()))?
            .to_string(),
        None => existing.validity_type.clone(),
    };

    let resolved_p_email = req.resolved_personal_email();
    let resolved_p_phone = req.resolved_personal_phone();
    let resolved_c_email = req.resolved_company_email();
    let resolved_c_phone = req.resolved_company_phone();

    let id_doc_number = resolve_user_doc_number(
        req.id_doc_number,
        existing.id_doc_number,
        kyc_type == "personal",
        is_admin,
    )?;
    let company_doc_number = resolve_user_doc_number(
        req.company_doc_number,
        existing.company_doc_number,
        kyc_type == "enterprise",
        is_admin,
    )?;

    let (
        real_name,
        id_doc_type,
        personal_email,
        personal_phone,
        id_doc_front_url,
        id_doc_back_url,
        company_name,
        company_doc_type,
        company_email,
        company_phone,
        business_license_url,
        tax_registration_url,
        legal_notarization_url,
    ) = (
        req.real_name.and_then(empty_to_none).or(existing.real_name),
        req.id_doc_type
            .as_deref()
            .and_then(|v| {
                if v.is_empty() {
                    None
                } else {
                    normalize_id_doc_type(v).map(|s| s.to_string())
                }
            })
            .or(existing.id_doc_type),
        resolved_p_email
            .and_then(empty_to_none)
            .or(existing.personal_email),
        resolved_p_phone
            .and_then(empty_to_none)
            .or(existing.personal_phone),
        req.id_doc_front_url
            .and_then(empty_to_none)
            .or(existing.id_doc_front_url),
        req.id_doc_back_url
            .and_then(empty_to_none)
            .or(existing.id_doc_back_url),
        req.company_name
            .and_then(empty_to_none)
            .or(existing.company_name),
        req.company_doc_type
            .as_deref()
            .and_then(|v| {
                if v.is_empty() {
                    None
                } else {
                    normalize_company_doc_type(v).map(|s| s.to_string())
                }
            })
            .or(existing.company_doc_type),
        resolved_c_email
            .and_then(empty_to_none)
            .or(existing.company_email),
        resolved_c_phone
            .and_then(empty_to_none)
            .or(existing.company_phone),
        req.business_license_url
            .and_then(empty_to_none)
            .or(existing.business_license_url),
        req.tax_registration_url
            .and_then(empty_to_none)
            .or(existing.tax_registration_url),
        req.legal_notarization_url
            .and_then(empty_to_none)
            .or(existing.legal_notarization_url),
    );

    let expire_at = if req.validity_type.is_some() || req.expire_at.is_some() {
        parse_expire_at(req.expire_at.as_ref(), &validity_type)?
    } else if validity_type == "long_term" {
        None
    } else {
        existing.expire_at.clone()
    };

    let (status, reject_reason, admin_remark, reviewed_by, reviewed_at, submitted_at) = if is_admin
    {
        let status = match req.status.as_deref() {
            Some(v) => normalize_kyc_status(v)
                .ok_or_else(|| AppError::BadRequest("实名状态无效".to_string()))?
                .to_string(),
            None => {
                if existing.status == "none" {
                    "approved".to_string()
                } else {
                    existing.status.clone()
                }
            }
        };
        let reject_reason = match req.reject_reason {
            Some(s) => empty_to_none(s),
            None => existing.reject_reason.clone(),
        };
        let admin_remark = match req.admin_remark {
            Some(s) => empty_to_none(s),
            None => existing.admin_remark.clone(),
        };
        let (reviewed_by, reviewed_at) = if matches!(status.as_str(), "approved" | "rejected") {
            (
                operator
                    .map(|s| s.to_string())
                    .or(existing.reviewed_by.clone()),
                Some(DbTs::now()),
            )
        } else {
            (existing.reviewed_by.clone(), existing.reviewed_at.clone())
        };
        let submitted_at = if status != "none" {
            existing.submitted_at.clone().or_else(|| Some(DbTs::now()))
        } else {
            existing.submitted_at.clone()
        };
        (
            status,
            reject_reason,
            admin_remark,
            reviewed_by,
            reviewed_at,
            submitted_at,
        )
    } else {
        validate_payload(
            &kyc_type,
            id_doc_type.as_deref(),
            id_doc_number.as_deref(),
            real_name.as_deref(),
            personal_email.as_deref(),
            personal_phone.as_deref(),
            company_name.as_deref(),
            company_doc_type.as_deref(),
            company_doc_number.as_deref(),
            company_email.as_deref(),
            company_phone.as_deref(),
            kyc_enabled,
        )?;
        let (status, submitted_at) = if kyc_enabled {
            ("pending".to_string(), Some(DbTs::now()))
        } else {
            ("none".to_string(), None)
        };
        (
            status,
            None,
            existing.admin_remark.clone(),
            None,
            None,
            submitted_at,
        )
    };

    if is_admin && matches!(status.as_str(), "approved" | "pending") {
        validate_payload(
            &kyc_type,
            id_doc_type.as_deref(),
            id_doc_number.as_deref(),
            real_name.as_deref(),
            personal_email.as_deref(),
            personal_phone.as_deref(),
            company_name.as_deref(),
            company_doc_type.as_deref(),
            company_doc_number.as_deref(),
            company_email.as_deref(),
            company_phone.as_deref(),
            true,
        )?;
    }

    let is_default = match req.is_default {
        Some(true) => {
            let _ = sqlx::query(
                &state
                    .db
                    .format_query("UPDATE user_kyc SET is_default = FALSE WHERE user_id = ?"),
            )
            .bind(user_id)
            .execute(&state.db.pool)
            .await;
            true
        }
        Some(false) => false,
        None => existing.is_default,
    };

    let stored_id_doc_number = encrypt_opt_doc_number(id_doc_number.as_deref());
    let stored_company_doc_number = encrypt_opt_doc_number(company_doc_number.as_deref());

    sqlx::query(&state.db.format_query(
        r#"UPDATE user_kyc SET
                kyc_type = ?,
                status = ?,
                real_name = ?,
                id_doc_type = ?,
                id_doc_number = ?,
                personal_email = ?,
                personal_phone = ?,
                id_doc_front_url = ?,
                id_doc_back_url = ?,
                company_name = ?,
                company_doc_type = ?,
                company_doc_number = ?,
                company_email = ?,
                company_phone = ?,
                business_license_url = ?,
                tax_registration_url = ?,
                legal_notarization_url = ?,
                validity_type = ?,
                expire_at = ?,
                reject_reason = ?,
                admin_remark = ?,
                is_default = ?,
                reviewed_by = ?,
                reviewed_at = ?,
                submitted_at = ?,
                updated_at = CURRENT_TIMESTAMP
            WHERE id = ? AND user_id = ?"#,
    ))
    .bind(&kyc_type)
    .bind(&status)
    .bind(&real_name)
    .bind(&id_doc_type)
    .bind(&stored_id_doc_number)
    .bind(&personal_email)
    .bind(&personal_phone)
    .bind(&id_doc_front_url)
    .bind(&id_doc_back_url)
    .bind(&company_name)
    .bind(&company_doc_type)
    .bind(&stored_company_doc_number)
    .bind(&company_email)
    .bind(&company_phone)
    .bind(&business_license_url)
    .bind(&tax_registration_url)
    .bind(&legal_notarization_url)
    .bind(&validity_type)
    .bind(&expire_at)
    .bind(&reject_reason)
    .bind(&admin_remark)
    .bind(is_default)
    .bind(&reviewed_by)
    .bind(&reviewed_at)
    .bind(&submitted_at)
    .bind(kyc_id)
    .bind(user_id)
    .execute(&state.db.pool)
    .await?;

    fetch_kyc_by_id(state, user_id, kyc_id)
        .await?
        .ok_or_else(|| AppError::Internal("获取更新后实名记录失败".to_string()))
}

async fn delete_kyc_record(state: &AppState, user_id: &str, kyc_id: i64) -> AppResult<()> {
    let existing = fetch_kyc_by_id(state, user_id, kyc_id).await?;
    let was_default = existing.map(|e| e.is_default).unwrap_or(false);

    let result = sqlx::query(
        &state
            .db
            .format_query("DELETE FROM user_kyc WHERE id = ? AND user_id = ?"),
    )
    .bind(kyc_id)
    .bind(user_id)
    .execute(&state.db.pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("实名记录不存在或已被删除".to_string()));
    }

    if was_default {
        let _ = sqlx::query(
            &state.db.format_query(
                "UPDATE user_kyc SET is_default = TRUE WHERE id = (SELECT id FROM user_kyc WHERE user_id = ? ORDER BY id DESC LIMIT 1)"
            ),
        )
        .bind(user_id)
        .execute(&state.db.pool)
        .await;
    }

    Ok(())
}

pub async fn set_kyc_default_record(
    state: &AppState,
    user_id: &str,
    kyc_id: i64,
) -> AppResult<UserKyc> {
    let _existing = fetch_kyc_by_id(state, user_id, kyc_id)
        .await?
        .ok_or_else(|| AppError::NotFound("实名记录不存在".to_string()))?;

    let _ = sqlx::query(
        &state
            .db
            .format_query("UPDATE user_kyc SET is_default = FALSE WHERE user_id = ?"),
    )
    .bind(user_id)
    .execute(&state.db.pool)
    .await;

    sqlx::query(
        &state
            .db
            .format_query("UPDATE user_kyc SET is_default = TRUE WHERE id = ? AND user_id = ?"),
    )
    .bind(kyc_id)
    .bind(user_id)
    .execute(&state.db.pool)
    .await?;

    fetch_kyc_by_id(state, user_id, kyc_id)
        .await?
        .ok_or_else(|| AppError::Internal("获取实名记录失败".to_string()))
}

#[derive(serde::Deserialize)]
pub struct GetMyKycQuery {
    pub kyc_type: Option<String>,
}

/// 用户获取自己的实名/详细信息（可根据 kyc_type 获取指定主体，未传则返回默认/最近主体）
pub async fn get_my_kyc(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    axum::extract::Query(query): axum::extract::Query<GetMyKycQuery>,
) -> AppResult<Json<UserKyc>> {
    if let Some(kt) = query.kyc_type.as_deref().and_then(normalize_kyc_type) {
        let mut row: Option<UserKyc> = sqlx::query_as(
            &state.db.format_query(
                "SELECT * FROM user_kyc WHERE user_id = ? AND kyc_type = ? ORDER BY is_default DESC, id DESC LIMIT 1",
            ),
        )
        .bind(&claims.sub)
        .bind(kt)
        .fetch_optional(&state.db.pool)
        .await?;
        if let Some(ref mut kyc) = row {
            decrypt_kyc_in_place(kyc);
        }
        Ok(Json(sanitize_kyc_for_user(row.unwrap_or_else(|| {
            let mut empty = UserKyc::empty_for(&claims.sub);
            empty.kyc_type = kt.to_string();
            empty
        }))))
    } else {
        Ok(Json(sanitize_kyc_for_user(
            fetch_kyc(&state, &claims.sub).await?,
        )))
    }
}

/// 用户获取自己的所有实名记录列表
pub async fn get_my_kyc_list(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<Vec<UserKyc>>> {
    let list = fetch_user_kyc_list(&state, &claims.sub)
        .await?
        .into_iter()
        .map(sanitize_kyc_for_user)
        .collect();
    Ok(Json(list))
}

/// 用户将自己的某条实名记录设为默认
pub async fn user_set_default_kyc(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(kyc_id): Path<i64>,
) -> AppResult<Json<UserKyc>> {
    Ok(Json(sanitize_kyc_for_user(
        set_kyc_default_record(&state, &claims.sub, kyc_id).await?,
    )))
}

/// 用户提交实名/详细信息（个人实名与企业实名独立保存，互不覆盖，对应管理后台 2 条记录）
pub async fn submit_my_kyc(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(mut req): Json<UpsertUserKycRequest>,
) -> AppResult<Json<UserKyc>> {
    let reg = load_registration(&state).await?;
    let kyc_enabled = reg.enable_user_kyc;

    let target_kyc_type = req
        .kyc_type
        .as_deref()
        .and_then(normalize_kyc_type)
        .unwrap_or("personal")
        .to_string();

    req.kyc_type = Some(target_kyc_type.clone());

    // 精确查询该用户同类型的现有实名记录（个人对应个人，企业对应企业，互不覆盖）
    let mut existing_row: Option<UserKyc> = sqlx::query_as(
        &state.db.format_query(
            "SELECT * FROM user_kyc WHERE user_id = ? AND kyc_type = ? ORDER BY is_default DESC, id DESC LIMIT 1",
        ),
    )
    .bind(&claims.sub)
    .bind(&target_kyc_type)
    .fetch_optional(&state.db.pool)
    .await?;
    if let Some(ref mut kyc) = existing_row {
        decrypt_kyc_in_place(kyc);
    }

    // 站点关闭自助实名时，禁止用户覆盖或降级管理员已审核通过的实名主体
    if !kyc_enabled
        && existing_row
            .as_ref()
            .is_some_and(|e| e.status == "approved")
    {
        return Err(AppError::Forbidden(
            "当前主体已通过实名认证，暂不支持自行修改".to_string(),
        ));
    }

    // 已通过实名的用户允许重新提交变更资料，提交后 update_kyc_record 会将其状态自动重置为 pending 待重新审核

    // 检查用户是否已有其他默认主体
    let has_other_default: bool = sqlx::query_scalar(
        &state.db.format_query(
            "SELECT EXISTS(SELECT 1 FROM user_kyc WHERE user_id = ? AND is_default = TRUE AND kyc_type != ?)",
        ),
    )
    .bind(&claims.sub)
    .bind(&target_kyc_type)
    .fetch_one(&state.db.pool)
    .await
    .unwrap_or(false);

    // 如果用户显式传递了 is_default 则优先遵循；
    // 如果没有其他默认主体，则强制将本条设为默认；
    // 否则保持本记录现有的 is_default 或默认为 true
    let should_be_default = match req.is_default {
        Some(explicit) => explicit || !has_other_default,
        None => existing_row.as_ref().map(|e| e.is_default).unwrap_or(true),
    };
    req.is_default = Some(should_be_default);

    let result = if let Some(existing) = existing_row {
        update_kyc_record(
            &state,
            &claims.sub,
            existing.id,
            req,
            false,
            None,
            kyc_enabled,
        )
        .await?
    } else {
        insert_kyc_record(&state, &claims.sub, req, false, None, kyc_enabled).await?
    };

    if should_be_default {
        let _ =
            sqlx::query(&state.db.format_query(
                "UPDATE user_kyc SET is_default = FALSE WHERE user_id = ? AND id != ?",
            ))
            .bind(&claims.sub)
            .bind(result.id)
            .execute(&state.db.pool)
            .await;

        let _ =
            sqlx::query(&state.db.format_query(
                "UPDATE user_kyc SET is_default = TRUE WHERE user_id = ? AND id = ?",
            ))
            .bind(&claims.sub)
            .bind(result.id)
            .execute(&state.db.pool)
            .await;
    }

    fetch_kyc_by_id(&state, &claims.sub, result.id)
        .await?
        .ok_or_else(|| AppError::Internal("获取实名记录失败".to_string()))
        .map(sanitize_kyc_for_user)
        .map(Json)
}

/// 管理员获取指定用户的所有实名信息列表（不受站点开关限制，便于后台录入与管理）
pub async fn admin_get_user_kyc(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(user_id): Path<String>,
) -> AppResult<Json<Vec<UserKyc>>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if !crate::admin_permission::can_view(&ctx, "users.list") {
        return Err(AppError::Forbidden("无用户查看权限".to_string()));
    }
    let user_id = resolve_user_id(&state, &user_id).await?;
    Ok(Json(fetch_user_kyc_list(&state, &user_id).await?))
}

/// 管理员为指定用户新增实名记录
pub async fn admin_create_user_kyc(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Extension(ctx): Extension<crate::admin_permission::AdminContext>,
    Path(user_id): Path<String>,
    Json(req): Json<UpsertUserKycRequest>,
) -> AppResult<Json<UserKyc>> {
    crate::admin_permission::require_edit(&ctx, "users.list")?;
    let user_id = resolve_user_id(&state, &user_id).await?;
    Ok(Json(
        insert_kyc_record(&state, &user_id, req, true, Some(&claims.username), true).await?,
    ))
}

/// 管理员修改/审核指定的单条实名记录
pub async fn admin_update_user_kyc_item(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Extension(ctx): Extension<crate::admin_permission::AdminContext>,
    Path((user_id, kyc_id)): Path<(String, i64)>,
    Json(req): Json<UpsertUserKycRequest>,
) -> AppResult<Json<UserKyc>> {
    crate::admin_permission::require_edit(&ctx, "users.list")?;
    let user_id = resolve_user_id(&state, &user_id).await?;
    Ok(Json(
        update_kyc_record(
            &state,
            &user_id,
            kyc_id,
            req,
            true,
            Some(&claims.username),
            true,
        )
        .await?,
    ))
}

/// 管理员删除指定的单条实名记录
pub async fn admin_delete_user_kyc_item(
    State(state): State<Arc<AppState>>,
    Extension(_claims): Extension<auth::Claims>,
    Extension(ctx): Extension<crate::admin_permission::AdminContext>,
    Path((user_id, kyc_id)): Path<(String, i64)>,
) -> AppResult<Json<serde_json::Value>> {
    crate::admin_permission::require_edit(&ctx, "users.list")?;
    let user_id = resolve_user_id(&state, &user_id).await?;
    delete_kyc_record(&state, &user_id, kyc_id).await?;
    Ok(Json(serde_json::json!({
        "success": true,
        "message": "实名记录已删除"
    })))
}

/// 管理员将用户的某条实名记录设为默认
pub async fn admin_set_default_user_kyc(
    State(state): State<Arc<AppState>>,
    Extension(_claims): Extension<auth::Claims>,
    Extension(ctx): Extension<crate::admin_permission::AdminContext>,
    Path((user_id, kyc_id)): Path<(String, i64)>,
) -> AppResult<Json<UserKyc>> {
    crate::admin_permission::require_edit(&ctx, "users.list")?;
    let user_id = resolve_user_id(&state, &user_id).await?;
    Ok(Json(
        set_kyc_default_record(&state, &user_id, kyc_id).await?,
    ))
}

/// 管理员保存/审核用户实名（兼容旧接口：传 id 则更新，未传按类型更新或新增）
pub async fn admin_upsert_user_kyc(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Extension(ctx): Extension<crate::admin_permission::AdminContext>,
    Path(user_id): Path<String>,
    Json(req): Json<UpsertUserKycRequest>,
) -> AppResult<Json<UserKyc>> {
    crate::admin_permission::require_edit(&ctx, "users.list")?;
    let user_id = resolve_user_id(&state, &user_id).await?;

    if let Some(kyc_id) = req.id {
        if kyc_id > 0 {
            return Ok(Json(
                update_kyc_record(
                    &state,
                    &user_id,
                    kyc_id,
                    req,
                    true,
                    Some(&claims.username),
                    true,
                )
                .await?,
            ));
        }
    }

    // 未指定特定 kyc_id 时，优先查找并更新该用户同类型的现有主体记录（个人或企业），互不覆盖
    let target_kyc_type = req
        .kyc_type
        .as_deref()
        .and_then(normalize_kyc_type)
        .unwrap_or("personal")
        .to_string();

    let mut existing_row: Option<UserKyc> = sqlx::query_as(
        &state.db.format_query(
            "SELECT * FROM user_kyc WHERE user_id = ? AND kyc_type = ? ORDER BY is_default DESC, id DESC LIMIT 1",
        ),
    )
    .bind(&user_id)
    .bind(&target_kyc_type)
    .fetch_optional(&state.db.pool)
    .await?;
    if let Some(ref mut kyc) = existing_row {
        decrypt_kyc_in_place(kyc);
    }

    if let Some(existing) = existing_row {
        Ok(Json(
            update_kyc_record(
                &state,
                &user_id,
                existing.id,
                req,
                true,
                Some(&claims.username),
                true,
            )
            .await?,
        ))
    } else {
        Ok(Json(
            insert_kyc_record(&state, &user_id, req, true, Some(&claims.username), true).await?,
        ))
    }
}

const KYC_DOC_MAX_BYTES: usize = 5 * 1024 * 1024;

/// 按文件头识别证件：仅 JPG/JPEG、PNG、PDF。扩展名与 MIME 只取自魔数，拒绝 WebP/SVG 等伪装。
fn classify_kyc_document(data: &[u8]) -> Result<(&'static str, &'static str), &'static str> {
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Ok(("jpg", "image/jpeg"))
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Ok(("png", "image/png"))
    } else if data.starts_with(b"%PDF-") {
        Ok(("pdf", "application/pdf"))
    } else {
        Err("证件文件格式校验失败，仅支持真实 JPG、JPEG、PNG 图片或 PDF")
    }
}

fn kyc_upload_mime_allowed(raw_mime: &str) -> bool {
    matches!(
        raw_mime.to_ascii_lowercase().as_str(),
        "image/jpeg"
            | "image/jpg"
            | "image/pjpeg"
            | "image/png"
            | "application/pdf"
            | "application/x-pdf"
            | "application/octet-stream"
    )
}

/// 从对象键取出 `users/{uid}/kyc/{filename}.pdf` 的归属 uid（允许存储路径前缀，拒绝任何 `..` 穿越、多级子路径与注入字符）。
fn kyc_pdf_owner_uid(object_key: &str) -> Option<&str> {
    let key = object_key.trim_start_matches('/');
    if key.contains(['?', '#', '\\', '%']) || key.split('/').any(|s| s == "." || s == "..") {
        return None;
    }
    let rest = key
        .strip_prefix("users/")
        .or_else(|| key.split_once("/users/").map(|(_, r)| r))?;
    let (uid, tail) = rest.split_once('/')?;
    let filename = tail.strip_prefix("kyc/")?;
    (!uid.is_empty()
        && !filename.contains('/')
        && !filename.starts_with('.')
        && filename.to_ascii_lowercase().ends_with(".pdf"))
    .then_some(uid)
}

#[derive(serde::Deserialize)]
pub struct KycFileQuery {
    pub file_url: String,
}

async fn read_kyc_pdf_response(
    state: &AppState,
    file_url: &str,
    expected_owner_uid: Option<&str>,
) -> AppResult<Response> {
    let file_url = file_url.trim();
    if file_url.is_empty() {
        return Err(AppError::BadRequest("请提供证件地址".to_string()));
    }
    let store = crate::relay::tos_persist::load_system_object_store(state)
        .await
        .ok_or_else(|| AppError::BadRequest("证件存储未配置".to_string()))?;
    let object_key = store
        .extract_object_key(file_url)
        .ok_or_else(|| AppError::BadRequest("无效的证件地址".to_string()))?;
    let owner_uid = kyc_pdf_owner_uid(&object_key)
        .ok_or_else(|| AppError::BadRequest("无效的证件地址".to_string()))?;

    if expected_owner_uid.is_some_and(|expected| expected != owner_uid) {
        return Err(AppError::Forbidden("无权查看该证件".to_string()));
    }

    let bytes = store
        .get_object_head_bytes(&object_key, KYC_DOC_MAX_BYTES)
        .await
        .map_err(|e| {
            tracing::warn!("KYC PDF preview read failed: {}", e);
            AppError::BadRequest("证件预览读取失败".to_string())
        })?;
    if bytes.len() > KYC_DOC_MAX_BYTES || !bytes.starts_with(b"%PDF-") {
        return Err(AppError::BadRequest("证件文件不是可预览的 PDF".to_string()));
    }

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/pdf")
        .header(header::CONTENT_DISPOSITION, "inline")
        .header(header::CACHE_CONTROL, "private, max-age=300")
        .body(axum::body::Body::from(bytes))
        .map_err(|_| AppError::Internal("证件预览失败".to_string()))
}

/// 用户端以内联方式读出本人证件 PDF。存储侧默认 `Content-Disposition: attachment`，直接嵌页面会空白并触发下载。
pub async fn preview_kyc_file(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<KycFileQuery>,
) -> AppResult<Response> {
    let my_uid: String = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT uid FROM users WHERE id = ?"),
    )
    .bind(&claims.sub)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::Forbidden("无权查看该证件".to_string()))?;

    read_kyc_pdf_response(state.as_ref(), &query.file_url, Some(&my_uid)).await
}

/// 管理端以内联方式读出用户证件 PDF（物理隔离于管理端路由组，校验 `users.list` 权限）。
pub async fn admin_preview_kyc_file(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<KycFileQuery>,
) -> AppResult<Response> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if !crate::admin_permission::can_view(&ctx, "users.list") {
        return Err(AppError::Forbidden("无用户查看权限".to_string()));
    }
    read_kyc_pdf_response(state.as_ref(), &query.file_url, None).await
}

/// 上传 KYC 证件（用户与管理员共用；管理员可传 target_user_id）
pub async fn upload_kyc_document(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    mut multipart: Multipart,
) -> AppResult<Json<serde_json::Value>> {
    let is_admin = claims.role == "admin";

    let tos_config = crate::relay::tos_persist::load_system_object_store(&state)
        .await
        .ok_or_else(|| {
            AppError::BadRequest(
                "证件上传需要先配置对象存储，请管理员在「站点设置 → 数据库/存储」中完成 TOS 配置"
                    .to_string(),
            )
        })?;

    let mut file_data: Option<axum::body::Bytes> = None;
    let mut original_name = String::from("document");
    let mut target_user_id = claims.sub.clone();
    let mut doc_field = String::from("doc");

    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        let name = field.name().unwrap_or("").to_string();
        if name == "file" {
            original_name = field
                .file_name()
                .unwrap_or("document")
                .chars()
                .take(120)
                .collect();
            let raw_mime = field
                .content_type()
                .unwrap_or("application/octet-stream");
            if !kyc_upload_mime_allowed(raw_mime) {
                return Err(AppError::BadRequest(
                    "仅支持上传 JPG、JPEG、PNG 图片或 PDF".to_string(),
                ));
            }
            file_data = Some(
                field
                    .bytes()
                    .await
                    .map_err(|_| AppError::BadRequest("读取文件失败".to_string()))?,
            );
        } else if name == "target_user_id" {
            let tid = field.text().await.unwrap_or_default();
            if is_admin && !tid.trim().is_empty() {
                target_user_id = tid.trim().to_string();
            }
        } else if name == "doc_field" {
            doc_field = field.text().await.unwrap_or_else(|_| "doc".to_string());
        }
    }

    if is_admin && target_user_id != claims.sub {
        crate::admin_permission::require_admin_edit(&state, &claims, "users.list").await?;
    }

    let data = file_data.ok_or_else(|| AppError::BadRequest("请选择要上传的文件".to_string()))?;
    if data.len() > KYC_DOC_MAX_BYTES {
        return Err(AppError::BadRequest("证件文件不能超过 5MB".to_string()));
    }

    let (ext, safe_mime) = classify_kyc_document(&data)
        .map_err(|msg| AppError::BadRequest(msg.to_string()))?;
    let mime_type = safe_mime.to_string();
    let _ = &original_name;
    let safe_field = doc_field
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(40)
        .collect::<String>();
    let target_uid: String = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT uid FROM users WHERE id = ? OR uid = ?"),
    )
    .bind(&target_user_id)
    .bind(&target_user_id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::BadRequest("用户不存在".to_string()))?;
    let object_key = tos_config.user_key(
        &target_uid,
        crate::services::object_store::UserFolder::Kyc,
        &format!(
            "{}_{}.{}",
            if safe_field.is_empty() {
                "doc"
            } else {
                &safe_field
            },
            chrono::Utc::now().timestamp_millis(),
            ext
        ),
    );

    let file_url = tos_config
        .upload_file(&object_key, data.to_vec(), &mime_type, None)
        .await
        .map_err(|e| {
            tracing::warn!("KYC TOS upload failed: {}", e);
            AppError::Internal("证件上传失败，请稍后重试".to_string())
        })?;

    Ok(Json(serde_json::json!({
        "file_url": file_url,
        "object_key": object_key,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_kyc_document_allows_jpeg_png_pdf_only() {
        assert_eq!(
            classify_kyc_document(&[0xFF, 0xD8, 0xFF, 0xE0]).unwrap(),
            ("jpg", "image/jpeg")
        );
        assert_eq!(
            classify_kyc_document(b"\x89PNG\r\n\x1a\nrest").unwrap(),
            ("png", "image/png")
        );
        assert_eq!(
            classify_kyc_document(b"%PDF-1.7").unwrap(),
            ("pdf", "application/pdf")
        );
        assert!(classify_kyc_document(b"RIFF\x00\x00\x00\x00WEBP").is_err());
        assert!(classify_kyc_document(b"GIF89a").is_err());
        assert!(classify_kyc_document(b"<svg").is_err());
        assert!(kyc_upload_mime_allowed("image/jpeg"));
        assert!(kyc_upload_mime_allowed("IMAGE/PNG"));
        assert!(kyc_upload_mime_allowed("application/pdf"));
        assert!(!kyc_upload_mime_allowed("image/webp"));
        assert!(!kyc_upload_mime_allowed("image/gif"));
        assert!(!kyc_upload_mime_allowed("image/svg+xml"));
        assert_eq!(KYC_DOC_MAX_BYTES, 5 * 1024 * 1024);
        assert_eq!(
            kyc_pdf_owner_uid("prefix/users/1005989573/kyc/business_license_1.pdf"),
            Some("1005989573")
        );
        assert_eq!(
            kyc_pdf_owner_uid("users/u1/kyc/id_doc_front_2.PDF"),
            Some("u1")
        );
        assert!(kyc_pdf_owner_uid("users/u1/avatar/a.pdf").is_none());
        assert!(kyc_pdf_owner_uid("users/u1/kyc/a.jpg").is_none());
    }

    #[test]
    fn mask_doc_number_hides_middle_and_is_idempotent() {
        assert_eq!(mask_doc_number(""), "");
        assert_eq!(mask_doc_number("1"), "*");
        assert_eq!(mask_doc_number("12"), "**");
        assert_eq!(mask_doc_number("123"), "1*3");
        assert_eq!(mask_doc_number("1234"), "1**4");
        assert_eq!(mask_doc_number("12345"), "12*45");
        assert_eq!(mask_doc_number("12345678"), "123**678");
        assert_eq!(mask_doc_number("324214234"), "3242*4234");
        assert_eq!(mask_doc_number("110101199001011234"), "1101**********1234");

        // 幂等性校验：二次脱敏结果完全不变
        for sample in ["12", "123", "12345678", "324214234", "110101199001011234"] {
            let once = mask_doc_number(sample);
            assert_eq!(mask_doc_number(&once), once);
        }
    }

    #[test]
    fn sanitize_kyc_for_user_masks_doc_numbers_and_strips_admin_fields() {
        let mut kyc = UserKyc::empty_for("u-1");
        kyc.id_doc_number = Some("110101199001011234".to_string());
        kyc.company_doc_number = Some("91310000123456789X".to_string());
        kyc.id_doc_front_url = Some("https://cdn.example/id-front.jpg".to_string());
        kyc.id_doc_back_url = Some("https://cdn.example/id-back.jpg".to_string());
        kyc.business_license_url = Some("https://cdn.example/license.pdf".to_string());
        kyc.tax_registration_url = Some("https://cdn.example/tax.png".to_string());
        kyc.legal_notarization_url = Some("https://cdn.example/legal.pdf".to_string());
        kyc.admin_remark = Some("内部备注".to_string());
        kyc.reviewed_by = Some("admin".to_string());

        let sanitized = sanitize_kyc_for_user(kyc);
        assert_eq!(
            sanitized.id_doc_number.as_deref(),
            Some("1101**********1234")
        );
        assert_eq!(
            sanitized.company_doc_number.as_deref(),
            Some("9131**********789X")
        );
        assert!(sanitized.id_doc_front_url.is_none());
        assert!(sanitized.id_doc_back_url.is_none());
        assert!(sanitized.business_license_url.is_none());
        assert!(sanitized.tax_registration_url.is_none());
        assert!(sanitized.legal_notarization_url.is_none());
        assert!(sanitized.admin_remark.is_none());
        assert!(sanitized.reviewed_by.is_none());
    }

    #[test]
    fn resolve_user_doc_number_preserves_original_on_masked_echo_and_rejects_partial_mask() {
        // 用户原样回传脱敏值时保留原真实证件号
        let kept = resolve_user_doc_number(
            Some("1101**********1234".to_string()),
            Some("110101199001011234".to_string()),
            true,
            false,
        )
        .unwrap();
        assert_eq!(kept.as_deref(), Some("110101199001011234"));

        // 用户提交新完整证件号时正常覆盖
        let updated = resolve_user_doc_number(
            Some("E12345678".to_string()),
            Some("110101199001011234".to_string()),
            true,
            false,
        )
        .unwrap();
        assert_eq!(updated.as_deref(), Some("E12345678"));

        // 用户修改了残缺带星号的值时拦截报错
        let err = resolve_user_doc_number(
            Some("1101**********9999".to_string()),
            Some("110101199001011234".to_string()),
            true,
            false,
        );
        assert!(err.is_err());

        // 非激活主体字段携带的另一主体脱敏回显被忽略，不误报也不脏写
        let cross = resolve_user_doc_number(
            Some("1101**********1234".to_string()),
            None,
            false,
            false,
        )
        .unwrap();
        assert!(cross.is_none());
    }

    #[test]
    fn kyc_pdf_owner_uid_blocks_traversal_and_nested_paths() {
        assert_eq!(kyc_pdf_owner_uid("users/U123/kyc/doc.pdf"), Some("U123"));
        assert_eq!(
            kyc_pdf_owner_uid("prefix/sub/users/U123/kyc/license.PDF"),
            Some("U123")
        );
        assert!(kyc_pdf_owner_uid("users/U123/kyc/../../U456/kyc/doc.pdf").is_none());
        assert!(kyc_pdf_owner_uid("users/U123/kyc/./doc.pdf").is_none());
        assert!(kyc_pdf_owner_uid("users/U123/kyc/sub/doc.pdf").is_none());
        assert!(kyc_pdf_owner_uid("users/U123/kyc/doc.pdf?x=1").is_none());
        assert!(kyc_pdf_owner_uid("users/U123/kyc/doc.pdf#frag").is_none());
        assert!(kyc_pdf_owner_uid("users/U123/kyc/doc%2e.pdf").is_none());
        assert!(kyc_pdf_owner_uid("users/U123/kyc/.pdf").is_none());
        assert!(kyc_pdf_owner_uid("my_users/U123/kyc/doc.pdf").is_none());
    }
}
