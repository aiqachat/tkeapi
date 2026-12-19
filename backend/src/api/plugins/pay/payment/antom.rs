/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::models::PaymentAntomSettings;
use anyhow::{anyhow, Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chrono::Utc;
use reqwest::Client;
use rsa::pkcs1::{DecodeRsaPrivateKey, DecodeRsaPublicKey};
use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey};
use rsa::sha2::Sha256;
use rsa::signature::{SignatureEncoding, Signer, Verifier};
use rsa::{PrivateKey as RsaPrivateKey, PublicKey as RsaPublicKey};
use serde::{Deserialize, Serialize};

pub struct AntomClient {
    settings: PaymentAntomSettings,
    http: Client,
}

#[derive(Debug, Serialize)]
pub struct AntomAmount {
    pub currency: String,
    pub value: String,
}

#[derive(Debug, Serialize)]
pub struct AntomOrderInfo {
    #[serde(rename = "referenceOrderId")]
    pub reference_order_id: String,
    #[serde(rename = "orderAmount")]
    pub order_amount: AntomAmount,
    #[serde(rename = "orderDescription")]
    pub order_description: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AntomEnv {
    #[serde(rename = "terminalType")]
    pub terminal_type: String,
    #[serde(rename = "osType", skip_serializing_if = "Option::is_none")]
    pub os_type: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AntomPaymentMethod {
    #[serde(rename = "paymentMethodType")]
    pub payment_method_type: String,
}

#[derive(Debug, Serialize)]
pub struct AntomPayRequest {
    #[serde(rename = "productCode")]
    pub product_code: String,
    #[serde(rename = "paymentRequestId")]
    pub payment_request_id: String,
    pub env: AntomEnv,
    pub order: AntomOrderInfo,
    #[serde(rename = "paymentAmount")]
    pub payment_amount: AntomAmount,
    #[serde(rename = "paymentMethod")]
    pub payment_method: AntomPaymentMethod,
    #[serde(rename = "paymentNotifyUrl")]
    pub payment_notify_url: String,
    #[serde(rename = "paymentRedirectUrl")]
    pub payment_redirect_url: String,
    /// 与屏幕二维码同步失效，超时 Antom 拒付
    #[serde(rename = "paymentExpiryTime", skip_serializing_if = "Option::is_none")]
    pub payment_expiry_time: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AntomResult {
    #[serde(rename = "resultCode")]
    pub result_code: Option<String>,
    #[serde(rename = "resultStatus")]
    pub result_status: Option<String>,
    #[serde(rename = "resultMessage")]
    pub result_message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AntomCashierLaunch {
    pub payment_url: String,
    pub qr_value: Option<String>,
    pub qr_image: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntomMethodOption {
    #[serde(rename = "paymentMethodType")]
    pub payment_method_type: String,
    pub name: String,
    #[serde(rename = "logoUrl", skip_serializing_if = "Option::is_none")]
    pub logo_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// 管理员勾选后才对用户展示。旧名单没有该字段时视为已勾选。
    #[serde(default = "default_method_enabled")]
    pub enabled: bool,
}

fn default_method_enabled() -> bool {
    true
}

/// 电脑走 WEB。手机按系统区分，iPhone 用 IOS，不再一律写成 ANDROID。
pub fn antom_env(client_os: &str) -> (&'static str, Option<&'static str>) {
    match client_os {
        "ios" => ("WAP", Some("IOS")),
        "android" => ("WAP", Some("ANDROID")),
        _ => ("WEB", None),
    }
}

#[derive(Debug, Serialize)]
pub struct AntomInquiryRequest {
    #[serde(rename = "paymentRequestId")]
    pub payment_request_id: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AntomAmountResponse {
    pub currency: Option<String>,
    pub value: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AntomInquiryResponse {
    pub result: Option<AntomResult>,
    #[serde(rename = "paymentStatus")]
    pub payment_status: Option<String>,
    #[serde(rename = "paymentId")]
    pub payment_id: Option<String>,
    #[serde(rename = "paymentAmount")]
    pub payment_amount: Option<AntomAmountResponse>,
    /// 查单原始报文，供财务详情展示。不参与反序列化。
    #[serde(skip)]
    pub raw_json: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AntomNotifyPayload {
    #[serde(rename = "notifyType")]
    pub notify_type: Option<String>,
    #[serde(rename = "paymentRequestId")]
    pub payment_request_id: Option<String>,
    #[serde(rename = "paymentId")]
    pub payment_id: Option<String>,
    #[serde(rename = "paymentStatus")]
    pub payment_status: Option<String>,
    pub result: Option<AntomResult>,
    #[serde(rename = "paymentAmount")]
    pub payment_amount: Option<AntomAmountResponse>,
}

impl AntomNotifyPayload {
    /// Antom `notifyPayment` 异步回调不返回 `paymentStatus`，而是以 `notifyType == "PAYMENT_RESULT"`
    /// 且 `result.resultStatus == "S"` 表示支付成功（`PAYMENT_PENDING` 的 `resultStatus == "S"` 仅表示处理中，不可入账）；
    /// 同时兼容不带 `notifyType` 但显式包含 `paymentStatus == "SUCCESS"` 的载荷。
    pub fn is_payment_success(&self) -> bool {
        let is_payment_result = self
            .notify_type
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("PAYMENT_RESULT"));
        let is_result_ok = self
            .result
            .as_ref()
            .and_then(|r| r.result_status.as_deref())
            .is_some_and(|s| s.eq_ignore_ascii_case("S"));
        if is_payment_result && is_result_ok {
            return true;
        }
        self.notify_type.is_none()
            && self
                .payment_status
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case("SUCCESS"))
    }
}

impl AntomClient {
    pub fn new(settings: PaymentAntomSettings) -> Self {
        let http = crate::services::http_client::safe_outbound_client().clone();
        Self { settings, http }
    }

    pub fn is_sandbox(&self) -> bool {
        let cid = self.settings.client_id.trim();
        let api_url = self.settings.api_url.to_lowercase();
        cid.starts_with("SANDBOX_") || api_url.contains("sandbox")
    }

    pub fn gateway_base_url(&self) -> String {
        let raw = self.settings.api_url.trim();
        if raw.is_empty() {
            "https://open-sea-global.alipay.com".to_string()
        } else {
            raw.trim_end_matches('/').to_string()
        }
    }

    pub fn pay_uri_path(&self) -> &'static str {
        if self.is_sandbox() {
            "/ams/sandbox/api/v1/payments/pay"
        } else {
            "/ams/api/v1/payments/pay"
        }
    }

    pub fn inquiry_uri_path(&self) -> &'static str {
        if self.is_sandbox() {
            "/ams/sandbox/api/v1/payments/inquiryPayment"
        } else {
            "/ams/api/v1/payments/inquiryPayment"
        }
    }

    fn decode_b64(raw: &str) -> Result<Vec<u8>> {
        let compact: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
        BASE64
            .decode(compact.as_bytes())
            .map_err(|e| anyhow!("Antom 密钥 Base64 解码失败: {}", e))
    }

    fn load_private_key(&self) -> Result<RsaPrivateKey> {
        let raw = self.settings.merchant_private_key.trim();
        if raw.is_empty() {
            return Err(anyhow!("Antom 商户私钥未配置"));
        }
        if raw.contains("-----BEGIN") {
            return RsaPrivateKey::from_pkcs8_pem(raw)
                .or_else(|_| RsaPrivateKey::from_pkcs1_pem(raw))
                .map_err(|e| anyhow!("解析 Antom 商户私钥失败: {}", e));
        }
        let der = Self::decode_b64(raw)?;
        RsaPrivateKey::from_pkcs8_der(&der)
            .or_else(|_| RsaPrivateKey::from_pkcs1_der(&der))
            .map_err(|e| anyhow!("解析 Antom 商户私钥 DER 失败: {}", e))
    }

    fn load_public_key(&self) -> Result<RsaPublicKey> {
        let raw = self.settings.antom_public_key.trim();
        if raw.is_empty() {
            return Err(anyhow!("Antom 平台公钥未配置"));
        }
        if raw.contains("-----BEGIN") {
            return RsaPublicKey::from_public_key_pem(raw)
                .or_else(|_| RsaPublicKey::from_pkcs1_pem(raw))
                .map_err(|e| anyhow!("解析 Antom 平台公钥失败: {}", e));
        }
        let der = Self::decode_b64(raw)?;
        RsaPublicKey::from_public_key_der(&der)
            .or_else(|_| RsaPublicKey::from_pkcs1_der(&der))
            .map_err(|e| anyhow!("解析 Antom 平台公钥 DER 失败: {}", e))
    }

    /// 按照 Antom 官方规范生成待签名内容：
    /// `format!("POST {}\n{}.{}.{}", uri, client_id, request_time, body)`
    pub fn build_sign_content(
        http_method: &str,
        uri: &str,
        client_id: &str,
        request_time: &str,
        body: &str,
    ) -> String {
        format!("{http_method} {uri}\n{client_id}.{request_time}.{body}")
    }

    /// 执行 SHA256withRSA 签名并进行 URL 编码
    pub fn sign(
        &self,
        http_method: &str,
        uri: &str,
        request_time: &str,
        body: &str,
    ) -> Result<String> {
        let client_id = self.settings.client_id.trim();
        let sign_content =
            Self::build_sign_content(http_method, uri, client_id, request_time, body);
        let private_key = self.load_private_key()?;
        let signing_key = rsa::pkcs1v15::SigningKey::<Sha256>::new(private_key);
        let signature = signing_key.sign(sign_content.as_bytes());
        let signature_b64 = BASE64.encode(signature.to_bytes());
        let encoded_sig = urlencoding::encode(&signature_b64);

        let key_version = if self.settings.key_version.trim().is_empty() {
            "1"
        } else {
            self.settings.key_version.trim()
        };

        Ok(format!(
            "algorithm=RSA256,keyVersion={key_version},signature={encoded_sig}"
        ))
    }

    /// 提取 Header Signature 中的 signature 字段值并验签
    pub fn verify_signature(
        &self,
        http_method: &str,
        uri: &str,
        client_id: &str,
        time_str: &str,
        body: &str,
        signature_header: &str,
    ) -> Result<()> {
        let raw_sig_val = Self::extract_signature_field(signature_header)
            .ok_or_else(|| anyhow!("Signature Header 中缺少 signature 字段"))?;
        let decoded_sig_str = urlencoding::decode(&raw_sig_val)
            .map_err(|e| anyhow!("URL 解码 signature 失败: {}", e))?;
        let sig_bytes = Self::decode_b64(&decoded_sig_str)?;

        let sign_content = Self::build_sign_content(http_method, uri, client_id, time_str, body);
        let public_key = self.load_public_key()?;
        let verifying_key = rsa::pkcs1v15::VerifyingKey::<Sha256>::new(public_key);
        let signature = rsa::pkcs1v15::Signature::try_from(sig_bytes.as_slice())
            .map_err(|e| anyhow!("无效的 RSA 签名字节: {}", e))?;

        verifying_key
            .verify(sign_content.as_bytes(), &signature)
            .map_err(|e| anyhow!("Antom 验签失败: {}", e))
    }

    fn extract_signature_field(header_val: &str) -> Option<String> {
        for part in header_val.split(',') {
            let part = part.trim();
            if let Some(val) = part.strip_prefix("signature=") {
                return Some(val.trim_matches('"').to_string());
            }
        }
        None
    }

    /// 将货币金额转换为 minor unit 字符串
    pub fn to_minor_units_str(amount: f64, currency: &str) -> String {
        let minor = crate::api::plugins::pay::payment::stripe::currency_minor_decimals(currency);
        if minor == 0 {
            format!("{}", amount.round() as i64)
        } else {
            format!("{}", (amount * 100.0).round() as i64)
        }
    }

    /// 咨询当前商户、币种、终端下已开通的支付方式。只返回 enabled 的项。
    pub async fn consult_methods(
        &self,
        amount: f64,
        currency: &str,
        client_os: &str,
    ) -> Result<Vec<AntomMethodOption>> {
        let uri = if self.is_sandbox() {
            "/ams/sandbox/api/v1/payments/consult"
        } else {
            "/ams/api/v1/payments/consult"
        };
        let (terminal_type, os_type) = antom_env(client_os);
        let mut env = serde_json::json!({ "terminalType": terminal_type });
        if let Some(os) = os_type {
            env["osType"] = serde_json::json!(os);
        }
        let body = serde_json::json!({
            "productCode": "CASHIER_PAYMENT",
            "env": env,
            "paymentAmount": {
                "currency": currency.to_uppercase(),
                "value": Self::to_minor_units_str(amount, currency),
            },
            "paymentFactor": { "presentmentMode": "TILE" },
        });
        let body_str = serde_json::to_string(&body)?;
        let parsed = self.post_signed(uri, &body_str).await?;
        let status = parsed
            .pointer("/result/resultStatus")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if status != "S" {
            let code = parsed
                .pointer("/result/resultCode")
                .and_then(|v| v.as_str())
                .unwrap_or("UNKNOWN");
            let msg = parsed
                .pointer("/result/resultMessage")
                .and_then(|v| v.as_str())
                .unwrap_or("咨询支付方式失败");
            return Err(anyhow!("Antom 咨询失败 [{code}]: {msg}"));
        }
        methods_from_consult(&parsed)
    }

    /// 发起收银台支付。有二维码内容时由本站展示，否则使用 normalUrl。
    pub async fn create_cashier_payment(
        &self,
        out_trade_no: &str,
        amount: f64,
        currency: &str,
        subject: &str,
        notify_url: &str,
        redirect_url: &str,
        is_mobile: bool,
        payment_method_type: &str,
        client_os: Option<&str>,
        expiry_secs: Option<i64>,
    ) -> Result<AntomCashierLaunch> {
        let uri = self.pay_uri_path();
        let full_url = format!("{}{}", self.gateway_base_url(), uri);
        let request_time = Utc::now().to_rfc3339();
        let value_str = Self::to_minor_units_str(amount, currency);

        let os_key = client_os.unwrap_or(if is_mobile { "android" } else { "web" });
        let (terminal_type, os_type) = antom_env(os_key);
        let terminal_type = terminal_type.to_string();
        let os_type = os_type.map(str::to_string);

        let req_body = AntomPayRequest {
            product_code: "CASHIER_PAYMENT".to_string(),
            payment_request_id: out_trade_no.to_string(),
            env: AntomEnv {
                terminal_type,
                os_type,
            },
            order: AntomOrderInfo {
                reference_order_id: out_trade_no.to_string(),
                order_amount: AntomAmount {
                    currency: currency.to_uppercase(),
                    value: value_str.clone(),
                },
                order_description: subject.to_string(),
            },
            payment_amount: AntomAmount {
                currency: currency.to_uppercase(),
                value: value_str,
            },
            payment_method: AntomPaymentMethod {
                payment_method_type: payment_method_type.trim().to_string(),
            },
            payment_notify_url: notify_url.to_string(),
            payment_redirect_url: redirect_url.to_string(),
            payment_expiry_time: expiry_secs.map(|s| {
                (Utc::now() + chrono::Duration::seconds(s))
                    .to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
            }),
        };

        let body_str = serde_json::to_string(&req_body)?;
        let sig_header = self.sign("POST", uri, &request_time, &body_str)?;

        let resp = self
            .http
            .post(&full_url)
            .header("Client-Id", self.settings.client_id.trim())
            .header("Request-Time", &request_time)
            .header("Signature", &sig_header)
            .header("Content-Type", "application/json; charset=UTF-8")
            .body(body_str)
            .send()
            .await
            .context("调用 Antom 下单接口网络超时")?;

        let status = resp.status();
        let resp_text = resp
            .text()
            .await
            .unwrap_or_else(|_| "<empty>".to_string());

        if !status.is_success() {
            return Err(anyhow!(
                "Antom 下单 HTTP 状态码异常 {}: {}",
                status,
                resp_text
            ));
        }

        let parsed: serde_json::Value = serde_json::from_str(&resp_text).map_err(|e| {
            anyhow!(
                "解析 Antom 下单响应失败: {}, 响应内容: {}",
                e,
                resp_text
            )
        })?;

        if let Some(st) = parsed.pointer("/result/resultStatus").and_then(|v| v.as_str()) {
            if st != "S" && st != "U" {
                let code = parsed
                    .pointer("/result/resultCode")
                    .and_then(|v| v.as_str())
                    .unwrap_or("UNKNOWN");
                let msg = parsed
                    .pointer("/result/resultMessage")
                    .and_then(|v| v.as_str())
                    .unwrap_or("支付创建失败");
                return Err(anyhow!("Antom 下单失败 [{code}]: {msg}"));
            }
        }

        let mut launch = launch_from_pay_response(&parsed)?;
        self.unwrap_qr_image(&mut launch).await;
        Ok(launch)
    }

    /// 支付宝这类码地址返回的是包着 data URI 的 HTML，浏览器不能当图片加载。
    async fn unwrap_qr_image(&self, launch: &mut AntomCashierLaunch) {
        let Some(url) = launch.qr_image.clone() else {
            return;
        };
        if !url.starts_with("https://") && !url.starts_with("http://") {
            return;
        }
        if !crate::services::http_client::is_safe_outbound_url_fast(&url) {
            return;
        }
        let Ok(resp) = crate::services::http_client::with_download_timeout(
            crate::services::http_client::safe_outbound_client().get(&url),
        )
        .send()
        .await
        else {
            tracing::warn!("[Antom] 支付码页面请求失败");
            return;
        };
        let ctype = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ctype.starts_with("image/") {
            return;
        }
        let Ok(body) = resp.text().await else {
            return;
        };
        if let Some(data) = extract_embedded_image(&body) {
            launch.qr_image = Some(data);
        } else {
            tracing::warn!("[Antom] 支付码页面里没有图片");
        }
    }

    async fn post_signed(&self, uri: &str, body_str: &str) -> Result<serde_json::Value> {
        let full_url = format!("{}{}", self.gateway_base_url(), uri);
        if !crate::services::http_client::is_safe_outbound_url_fast(&full_url) {
            return Err(anyhow!("Antom 网关地址不安全，已拦截请求"));
        }
        let request_time = Utc::now().to_rfc3339();
        let sig_header = self.sign("POST", uri, &request_time, body_str)?;
        let resp = self
            .http
            .post(&full_url)
            .timeout(std::time::Duration::from_secs(30))
            .header("Client-Id", self.settings.client_id.trim())
            .header("Request-Time", &request_time)
            .header("Signature", &sig_header)
            .header("Content-Type", "application/json; charset=UTF-8")
            .body(body_str.to_string())
            .send()
            .await
            .context("调用 Antom 接口网络超时")?;
        let status = resp.status();
        let resp_text = resp.text().await.unwrap_or_else(|_| "<empty>".to_string());
        if !status.is_success() {
            return Err(anyhow!("Antom HTTP 状态码异常 {status}: {resp_text}"));
        }
        serde_json::from_str(&resp_text)
            .map_err(|e| anyhow!("解析 Antom 响应失败: {e}, 响应内容: {resp_text}"))
    }

    /// 主动查单
    pub async fn query_payment(&self, payment_request_id: &str) -> Result<AntomInquiryResponse> {
        let uri = self.inquiry_uri_path();
        let full_url = format!("{}{}", self.gateway_base_url(), uri);
        if !crate::services::http_client::is_safe_outbound_url_fast(&full_url) {
            return Err(anyhow!("Antom 网关地址不安全，已拦截查单请求"));
        }
        let request_time = Utc::now().to_rfc3339();

        let req_body = AntomInquiryRequest {
            payment_request_id: payment_request_id.to_string(),
        };

        let body_str = serde_json::to_string(&req_body)?;
        let sig_header = self.sign("POST", uri, &request_time, &body_str)?;

        let resp = self
            .http
            .post(&full_url)
            .timeout(std::time::Duration::from_secs(30))
            .header("Client-Id", self.settings.client_id.trim())
            .header("Request-Time", &request_time)
            .header("Signature", &sig_header)
            .header("Content-Type", "application/json; charset=UTF-8")
            .body(body_str)
            .send()
            .await
            .context("调用 Antom 查单接口网络超时")?;

        let status = resp.status();
        let resp_text = resp
            .text()
            .await
            .unwrap_or_else(|_| "<empty>".to_string());

        if !status.is_success() {
            return Err(anyhow!(
                "Antom 查单 HTTP 状态码异常 {}: {}",
                status,
                resp_text
            ));
        }

        let raw_json: serde_json::Value = serde_json::from_str(&resp_text).map_err(|e| {
            anyhow!(
                "解析 Antom 查单响应失败: {}, 响应内容: {}",
                e,
                resp_text
            )
        })?;
        let mut parsed: AntomInquiryResponse =
            serde_json::from_value(raw_json.clone()).unwrap_or_else(|_| AntomInquiryResponse {
                result: None,
                payment_status: None,
                payment_id: None,
                payment_amount: None,
                raw_json: None,
            });
        parsed.raw_json = Some(raw_json);
        Ok(parsed)
    }
}

fn https_logo(raw: Option<&str>) -> Option<String> {
    let url = raw?.trim();
    if url.starts_with("https://") && url.len() <= 2048 {
        Some(url.to_string())
    } else {
        None
    }
}

pub fn methods_from_consult(parsed: &serde_json::Value) -> Result<Vec<AntomMethodOption>> {
    let Some(options) = parsed.get("paymentOptions").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for opt in options {
        if !json_flag_true(opt.get("enabled")) {
            continue;
        }
        let Some(kind) = opt.get("paymentMethodType").and_then(|v| v.as_str()) else {
            continue;
        };
        let kind = kind.trim();
        if kind.is_empty()
            || !kind
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
            || kind.len() > 64
        {
            continue;
        }
        let logo_name = opt
            .pointer("/logo/logoName")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let region = opt
            .get("paymentMethodRegion")
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.iter().find_map(|v| v.as_str()))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let category = opt
            .get("paymentMethodCategory")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        out.push(AntomMethodOption {
            name: logo_name.unwrap_or(kind).to_string(),
            logo_url: https_logo(opt.pointer("/logo/logoUrl").and_then(|v| v.as_str())),
            region,
            category,
            payment_method_type: kind.to_string(),
            enabled: true,
        });
    }
    Ok(out)
}

fn json_flag_true(v: Option<&serde_json::Value>) -> bool {
    match v {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

fn extract_embedded_image(html: &str) -> Option<String> {
    let start = html.find("data:image/")?;
    let rest = &html[start..];
    let end = rest.find(['\'', '"', ' ', '>']).unwrap_or(rest.len());
    let uri = &rest[..end];
    let comma = uri.find(',')?;
    let payload = &uri[comma + 1..];
    if payload.is_empty() {
        return None;
    }
    let mime = if payload.starts_with("iVBORw0KGgo") {
        "image/png"
    } else if payload.starts_with("/9j/") {
        "image/jpeg"
    } else if payload.starts_with("R0lGOD") {
        "image/gif"
    } else if payload.starts_with("UklGR") {
        "image/webp"
    } else {
        // 拒绝 SVG 或未知 MIME，防止支付码页面注入脚本型 data URI
        return None;
    };
    Some(format!("data:{mime};base64,{payload}"))
}

fn launch_from_pay_response(parsed: &serde_json::Value) -> Result<AntomCashierLaunch> {
    let normal = parsed
        .get("normalUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let mut qr_value = None;
    let mut qr_image = None;
    if let Some(details) = parsed
        .pointer("/orderCodeForm/codeDetails")
        .and_then(|v| v.as_array())
    {
        for detail in details {
            let display = detail
                .get("displayType")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let code = detail
                .get("codeValue")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if code.is_empty() || display.eq_ignore_ascii_case("TEXT") {
                continue;
            }
            if display.to_ascii_uppercase().contains("IMAGE")
                && (code.starts_with("http") || code.starts_with("data:image"))
            {
                qr_image = Some(code.to_string());
            } else {
                qr_value = Some(code.to_string());
            }
        }
    }
    if qr_value.is_none() && qr_image.is_none() && normal.is_empty() {
        return Err(anyhow!("Antom 返回成功但没有二维码或收银台链接"));
    }
    let payment_url = if !normal.is_empty() {
        normal
    } else {
        qr_value.clone().or(qr_image.clone()).unwrap_or_default()
    };
    Ok(AntomCashierLaunch {
        payment_url,
        qr_value,
        qr_image,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consult_keeps_enabled_https_logos_only() {
        let parsed = serde_json::json!({
            "paymentOptions": [
                {"enabled": true, "paymentMethodType": "ALIPAY_CN", "logo": {"logoName": "支付宝", "logoUrl": "https://cdn.example/alipay.png"}, "paymentMethodRegion": ["CN"]},
                {"enabled": false, "paymentMethodType": "CARD", "disableReason": "CURRENT_CHANNEL_NOT_EXIST"},
                {"enabled": "true", "paymentMethodType": "MPAY", "logo": {"logoUrl": "http://insecure.example/a.png"}},
                {"enabled": true, "paymentMethodType": "bad type"}
            ]
        });
        let methods = methods_from_consult(&parsed).unwrap();
        assert_eq!(methods.len(), 2);
        assert_eq!(methods[0].name, "支付宝");
        assert_eq!(methods[0].logo_url.as_deref(), Some("https://cdn.example/alipay.png"));
        assert!(methods[1].logo_url.is_none());
        assert_eq!(antom_env("ios"), ("WAP", Some("IOS")));
        assert_eq!(antom_env("android"), ("WAP", Some("ANDROID")));
        assert_eq!(antom_env("web"), ("WEB", None));
    }

    #[test]
    fn alipay_html_wrapper_becomes_png_data_uri() {
        let html = "<html><body><img src='data:image/jpeg;base64,iVBORw0KGgoAAAANS'></body></html>";
        let got = extract_embedded_image(html).unwrap();
        assert_eq!(got, "data:image/png;base64,iVBORw0KGgoAAAANS");
    }

    #[test]
    fn qr_code_stays_in_page_and_image_url_is_separate() {
        let qr = launch_from_pay_response(&serde_json::json!({
            "normalUrl": "https://checkout.example/pay",
            "orderCodeForm": { "codeDetails": [{ "displayType": "TEXT", "codeValue": "9988" }, { "displayType": "MIDDLEIMAGE", "codeValue": "https://cdn.example/qr.png" }] }
        })).unwrap();
        assert_eq!(qr.payment_url, "https://checkout.example/pay");
        assert_eq!(qr.qr_image.as_deref(), Some("https://cdn.example/qr.png"));
        assert!(qr.qr_value.is_none());

        let code = launch_from_pay_response(&serde_json::json!({
            "orderCodeForm": { "codeDetails": [{ "displayType": "QRCODE", "codeValue": "alipay://pay" }] }
        })).unwrap();
        assert_eq!(code.qr_value.as_deref(), Some("alipay://pay"));
    }

    #[test]
    fn test_build_sign_content() {
        let content = AntomClient::build_sign_content(
            "POST",
            "/ams/sandbox/api/v1/payments/pay",
            "SANDBOX_TEST_CLIENT_ID",
            "2026-11-06T09:00:00Z",
            r#"{"productCode":"CASHIER_PAYMENT"}"#,
        );
        assert_eq!(
            content,
            "POST /ams/sandbox/api/v1/payments/pay\nSANDBOX_TEST_CLIENT_ID.2026-11-06T09:00:00Z.{\"productCode\":\"CASHIER_PAYMENT\"}"
        );
    }

    #[test]
    fn test_to_minor_units_str() {
        assert_eq!(AntomClient::to_minor_units_str(10.50, "USD"), "1050");
        assert_eq!(AntomClient::to_minor_units_str(300.00, "EUR"), "30000");
        assert_eq!(AntomClient::to_minor_units_str(1000.0, "JPY"), "1000");
        assert_eq!(AntomClient::to_minor_units_str(88.88, "CNY"), "8888");
    }

    #[test]
    fn notify_payload_recognizes_antom_payment_result() {
        // 标准 Antom notifyPayment 成功报文（无 paymentStatus 字段）
        let paid: AntomNotifyPayload = serde_json::from_str(
            r#"{
                "notifyType": "PAYMENT_RESULT",
                "paymentRequestId": "T20260101000000R00000001",
                "paymentId": "20260101000000000000000000000000001",
                "paymentAmount": {"currency": "USD", "value": "20000"},
                "result": {"resultCode": "SUCCESS", "resultStatus": "S", "resultMessage": "success."}
            }"#,
        )
        .unwrap();
        assert!(paid.is_payment_success());
        assert_eq!(paid.payment_request_id.as_deref(), Some("T20260101000000R00000001"));
        assert_eq!(paid.payment_amount.as_ref().and_then(|a| a.value.as_deref()), Some("20000"));

        // PAYMENT_PENDING 即使 resultStatus == "S" 也仅表示处理中，不可入账
        let pending: AntomNotifyPayload = serde_json::from_str(
            r#"{
                "notifyType": "PAYMENT_PENDING",
                "paymentRequestId": "T20261201061356Rf2be8e80",
                "result": {"resultCode": "PAYMENT_IN_PROCESS", "resultStatus": "S"}
            }"#,
        )
        .unwrap();
        assert!(!pending.is_payment_success());

        // PAYMENT_RESULT 失败不可入账
        let failed: AntomNotifyPayload = serde_json::from_str(
            r#"{
                "notifyType": "PAYMENT_RESULT",
                "paymentRequestId": "T20261201061356Rf2be8e80",
                "result": {"resultCode": "ORDER_IS_CLOSED", "resultStatus": "F"}
            }"#,
        )
        .unwrap();
        assert!(!failed.is_payment_success());

        // 非支付终态通知类型不可入账
        let other: AntomNotifyPayload = serde_json::from_str(
            r#"{
                "notifyType": "UPDATE_AMOUNT_RESULT",
                "paymentRequestId": "T20261201061356Rf2be8e80",
                "result": {"resultCode": "SUCCESS", "resultStatus": "S"}
            }"#,
        )
        .unwrap();
        assert!(!other.is_payment_success());

        // 无 notifyType 但显式携带 paymentStatus == "SUCCESS" 仍兼容
        let legacy: AntomNotifyPayload = serde_json::from_str(
            r#"{
                "paymentRequestId": "T20261201061356Rf2be8e80",
                "paymentStatus": "SUCCESS"
            }"#,
        )
        .unwrap();
        assert!(legacy.is_payment_success());

        // 既无 notifyType 也无 paymentStatus 时不误判为成功
        let ambiguous: AntomNotifyPayload = serde_json::from_str(
            r#"{
                "paymentRequestId": "T20261201061356Rf2be8e80",
                "result": {"resultCode": "SUCCESS", "resultStatus": "S"}
            }"#,
        )
        .unwrap();
        assert!(!ambiguous.is_payment_success());
    }

    #[test]
    fn test_sign_and_verify_cycle() {
        use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey};

        struct TestRng;
        impl rsa::rand_core::TryRng for TestRng {
            type Error = core::convert::Infallible;
            fn try_next_u32(&mut self) -> std::result::Result<u32, Self::Error> {
                Ok(rand::RngCore::next_u32(&mut rand::rngs::OsRng))
            }
            fn try_next_u64(&mut self) -> std::result::Result<u64, Self::Error> {
                Ok(rand::RngCore::next_u64(&mut rand::rngs::OsRng))
            }
            fn try_fill_bytes(&mut self, dst: &mut [u8]) -> std::result::Result<(), Self::Error> {
                rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, dst);
                Ok(())
            }
        }
        impl rsa::rand_core::TryCryptoRng for TestRng {}

        let priv_key = RsaPrivateKey::new(&mut TestRng, 2048).expect("generate ephemeral rsa-2048");
        let test_priv = BASE64.encode(priv_key.to_pkcs8_der().unwrap().as_bytes());
        let test_pub = BASE64.encode(priv_key.to_public_key().to_public_key_der().unwrap().as_bytes());

        let settings = PaymentAntomSettings {
            enabled: true,
            client_id: "SANDBOX_TEST_CLIENT_ID".to_string(),
            merchant_private_key: test_priv,
            antom_public_key: test_pub,
            key_version: "1".to_string(),
            api_url: "https://open-sea-global.alipay.com".to_string(),
        };

        let client = AntomClient::new(settings);
        let uri = "/ams/sandbox/api/v1/payments/pay";
        let time_str = "2026-11-06T09:00:00Z";
        let body = r#"{"test":"ok"}"#;

        let sig_header = client.sign("POST", uri, time_str, body).unwrap();
        assert!(sig_header.contains("algorithm=RSA256"));
        assert!(sig_header.contains("signature="));

        // 用配对公钥验签
        let verify_res = client.verify_signature(
            "POST",
            uri,
            "SANDBOX_TEST_CLIENT_ID",
            time_str,
            body,
            &sig_header,
        );
        assert!(verify_res.is_ok(), "验签应成功: {:?}", verify_res);
    }
}
