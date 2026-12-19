/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::models::PaymentLakalaSettings;
use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use reqwest::Client;
use rsa::pkcs1::{DecodeRsaPrivateKey, DecodeRsaPublicKey};
use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey};
use rsa::sha2::Sha256;
use rsa::signature::{SignatureEncoding, Signer, Verifier};
use rsa::{PrivateKey as RsaPrivateKey, PublicKey as RsaPublicKey};
use serde::{Deserialize, Serialize};

pub struct LakalaClient {
    settings: PaymentLakalaSettings,
    http: Client,
}

#[derive(Debug, Serialize)]
pub struct LakalaSpecialCreateReqData {
    pub out_order_no: String,
    pub merchant_no: String,
    pub total_amount: i64,
    pub order_efficient_time: String,
    pub order_info: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notify_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub callback_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub support_cancel: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub support_refund: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub support_repeat_pay: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counter_param: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LakalaSpecialCreateRequest {
    pub version: String,
    pub req_time: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out_org_code: Option<String>,
    pub req_data: LakalaSpecialCreateReqData,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct LakalaSpecialCreateRespData {
    pub merchant_no: Option<String>,
    pub out_order_no: Option<String>,
    pub pay_order_no: Option<String>,
    pub counter_url: Option<String>,
    pub code_url: Option<String>,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct LakalaSpecialCreateResponse {
    pub code: Option<String>,
    pub msg: Option<String>,
    pub resp_data: Option<LakalaSpecialCreateRespData>,
}

#[derive(Debug, Serialize)]
pub struct LakalaQueryReqData {
    pub merchant_no: String,
    pub out_order_no: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub term_no: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LakalaQueryRequest {
    pub version: String,
    pub req_time: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out_org_code: Option<String>,
    pub req_data: LakalaQueryReqData,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct LakalaQueryRespData {
    pub merchant_no: Option<String>,
    pub trade_state: Option<String>,
    pub total_amount: Option<serde_json::Value>,
    pub out_trade_no: Option<String>,
    pub out_order_no: Option<String>,
    pub trade_no: Option<String>,
    pub pay_order_no: Option<String>,
    pub pay_time: Option<String>,
    pub order_status: Option<serde_json::Value>,
}

impl LakalaQueryRespData {
    pub fn normalized_order_status(&self) -> Option<String> {
        self.order_status.as_ref().and_then(|v| {
            v.as_str()
                .map(|s| s.to_string())
                .or_else(|| v.as_i64().map(|n| n.to_string()))
        })
    }
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct LakalaQueryResponse {
    pub code: Option<String>,
    pub msg: Option<String>,
    pub resp_data: Option<LakalaQueryRespData>,
    #[serde(skip)]
    pub raw_json: Option<serde_json::Value>,
}

impl LakalaClient {
    pub fn new(settings: PaymentLakalaSettings) -> Self {
        Self {
            settings,
            http: Client::new(),
        }
    }

    fn api_base(&self) -> String {
        let base = self.settings.api_url.trim().trim_end_matches('/');
        let is_valid = reqwest::Url::parse(base).is_ok_and(|u| {
            u.scheme() == "https"
                && u.username().is_empty()
                && u.password().is_none()
                && u.host_str().is_some_and(|h| {
                    let h = h.to_ascii_lowercase();
                    h.ends_with(".lakala.com") || h.ends_with(".wsmsd.cn")
                })
        });
        if !is_valid {
            tracing::warn!(
                "[拉卡拉支付] 发现非法 API_URL 配置: {}，强制回退至官方网关",
                base
            );
            return "https://s2.lakala.com".to_string();
        }
        base.to_string()
    }

    fn random_str() -> String {
        uuid::Uuid::new_v4().simple().to_string()[..16].to_string()
    }

    fn beijing_now() -> chrono::DateTime<chrono::FixedOffset> {
        let east8 = chrono::FixedOffset::east_opt(8 * 3600).unwrap();
        chrono::Utc::now().with_timezone(&east8)
    }

    fn req_time() -> String {
        Self::beijing_now().format("%Y%m%d%H%M%S").to_string()
    }

    fn timestamp_secs() -> String {
        chrono::Utc::now().timestamp().to_string()
    }

    fn order_efficient_time(expire_secs: i64) -> String {
        let secs = expire_secs.clamp(60, 7_200);
        (Self::beijing_now() + chrono::Duration::seconds(secs))
            .format("%Y%m%d%H%M%S")
            .to_string()
    }

    #[allow(dead_code)]
    fn total_amount_fen(amount: f64) -> String {
        ((amount * 100.0).round() as i64).to_string()
    }

    fn total_amount_fen_i64(amount: f64) -> i64 {
        (amount * 100.0).round() as i64
    }

    fn decode_b64(raw: &str) -> Result<Vec<u8>> {
        let compact: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
        BASE64
            .decode(compact.as_bytes())
            .map_err(|e| anyhow!("密钥 Base64 解码失败: {}", e))
    }

    fn load_private_key(&self) -> Result<RsaPrivateKey> {
        let raw = self.settings.merchant_private_key.trim();
        if raw.contains("-----BEGIN") {
            return RsaPrivateKey::from_pkcs8_pem(raw)
                .or_else(|_| RsaPrivateKey::from_pkcs1_pem(raw))
                .map_err(|e| anyhow!("解析拉卡拉商户私钥失败: {}", e));
        }
        let der = Self::decode_b64(raw)?;
        RsaPrivateKey::from_pkcs8_der(&der)
            .or_else(|_| RsaPrivateKey::from_pkcs1_der(&der))
            .map_err(|e| anyhow!("解析拉卡拉商户私钥失败: {}", e))
    }

    fn load_public_key(&self) -> Result<RsaPublicKey> {
        let raw = self.settings.lakala_public_key.trim();
        if raw.contains("-----BEGIN") {
            return RsaPublicKey::from_public_key_pem(raw)
                .or_else(|_| RsaPublicKey::from_pkcs1_pem(raw))
                .map_err(|e| anyhow!("解析拉卡拉平台公钥失败: {}", e));
        }
        let der = Self::decode_b64(raw)?;
        RsaPublicKey::from_public_key_der(&der)
            .or_else(|_| RsaPublicKey::from_pkcs1_der(&der))
            .map_err(|e| anyhow!("解析拉卡拉平台公钥失败: {}", e))
    }

    /// 构造请求头中的 Authorization 字段，并完成 SHA256withRSA 数字签名
    fn build_auth_header(&self, timestamp: &str, nonce_str: &str, body: &str) -> Result<String> {
        let appid = self.settings.appid.trim();
        let serial_no = self.settings.serial_no.trim();

        // 待签名串严格5行，每行必须以 \n 结尾
        let sign_content = format!("{appid}\n{serial_no}\n{timestamp}\n{nonce_str}\n{body}\n");
        let private_key = self.load_private_key()?;
        let signing_key = rsa::pkcs1v15::SigningKey::<Sha256>::new(private_key);
        let signature = signing_key.sign(sign_content.as_bytes());
        let signature_b64 = BASE64.encode(signature.to_bytes());

        Ok(format!(
            "LKLAPI-SHA256withRSA appid=\"{appid}\",serial_no=\"{serial_no}\",timestamp=\"{timestamp}\",nonce_str=\"{nonce_str}\",signature=\"{signature_b64}\""
        ))
    }

    /// 聚合收银台订单创建专用（/api/v3/ccss/counter/order/special_create）
    pub async fn create_preorder(
        &self,
        out_trade_no: &str,
        amount_yuan: f64,
        subject: &str,
        notify_url: &str,
        sub_channel: Option<&str>,
        expire_secs: i64,
    ) -> Result<String> {
        let counter_param = match sub_channel {
            Some("lakala_wechat") => Some(r#"{"pay_mode":"WECHAT"}"#.to_string()),
            Some("lakala_alipay") => Some(r#"{"pay_mode":"ALIPAY"}"#.to_string()),
            Some("lakala_unionpay") => Some(r#"{"pay_mode":"UNION"}"#.to_string()),
            Some("lakala_dcpay") => Some(r#"{"pay_mode":"DCPAY"}"#.to_string()),
            Some("lakala_bestpay") => Some(r#"{"pay_mode":"BESTPAY"}"#.to_string()),
            Some("lakala_unioncard") => Some(r#"{"pay_mode":"UPCARD"}"#.to_string()),
            Some(s) if s.starts_with("lakala_") => {
                let mode = s.strip_prefix("lakala_").unwrap_or("").trim().to_ascii_uppercase();
                if mode.is_empty()
                    || mode.len() > 32
                    || !mode.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                {
                    None
                } else {
                    Some(serde_json::json!({ "pay_mode": mode }).to_string())
                }
            }
            _ => None,
        };

        let org_no = self.settings.org_no.trim();
        let out_org_code = if org_no.is_empty() {
            None
        } else {
            Some(org_no.to_string())
        };

        let req_payload = LakalaSpecialCreateRequest {
            version: "3.0".to_string(),
            req_time: Self::req_time(),
            out_org_code,
            req_data: LakalaSpecialCreateReqData {
                out_order_no: out_trade_no.to_string(),
                merchant_no: self.settings.merchant_no.trim().to_string(),
                total_amount: Self::total_amount_fen_i64(amount_yuan),
                order_efficient_time: Self::order_efficient_time(expire_secs),
                order_info: subject.to_string(),
                notify_url: Some(notify_url.to_string()),
                callback_url: None,
                support_cancel: Some(0),
                support_refund: Some(1),
                support_repeat_pay: Some(0),
                counter_param,
            },
        };

        let json_body = serde_json::to_string(&req_payload)
            .map_err(|e| anyhow!("序列化拉卡拉收银台下单报文失败: {e}"))?;
        let timestamp = Self::timestamp_secs();
        let nonce_str = Self::random_str();
        let auth_header = self.build_auth_header(&timestamp, &nonce_str, &json_body)?;

        let url = format!("{}/api/v3/ccss/counter/order/special_create", self.api_base());
        tracing::debug!(
            "[拉卡拉下单] POST {}, body_len={}",
            url,
            json_body.len()
        );

        let resp = self
            .http
            .post(&url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .header("Authorization", auth_header)
            .body(json_body)
            .send()
            .await
            .map_err(|e| anyhow!("请求拉卡拉收银台下单网关失败: {e}"))?;

        let status = resp.status();
        let resp_text = resp
            .text()
            .await
            .unwrap_or_else(|_| "无法读取响应内容".to_string());

        tracing::debug!(
            "[拉卡拉下单] HTTP 响应状态: {}, body_len={}",
            status.as_u16(),
            resp_text.len()
        );

        if !status.is_success() {
            return Err(anyhow!(
                "拉卡拉下单网关返回 HTTP {} 错误: {}",
                status.as_u16(),
                resp_text
            ));
        }

        let order_resp: LakalaSpecialCreateResponse = serde_json::from_str(&resp_text)
            .map_err(|e| anyhow!("解析拉卡拉响应 JSON 失败: {e}, 原文: {resp_text}"))?;

        let code = order_resp.code.as_deref().unwrap_or("");
        if code != "BBS00000" && code != "000000" && code != "SUCCESS" {
            let msg = order_resp
                .msg
                .as_deref()
                .unwrap_or("拉卡拉返回非成功状态码");
            return Err(anyhow!("拉卡拉下单失败 [{code}]: {msg}"));
        }

        let resp_data = order_resp
            .resp_data
            .ok_or_else(|| anyhow!("拉卡拉返回响应体缺失 resp_data 字段"))?;

        let pay_url = resp_data
            .counter_url
            .or(resp_data.code_url)
            .ok_or_else(|| anyhow!("拉卡拉响应缺失 counter_url 支付收银台链接"))?;

        // 同步预检拉卡拉 H5 收银台权限（拦截 special_create 仅生壳订单但商户未开通支付终端权限的静默故障）
        self.verify_cashier_permission(&pay_url, sub_channel).await?;

        Ok(pay_url)
    }

    /// 从拉卡拉 `counter_url` 中解码提取收银台 `token` 参数（兼容单/双层 URL 编码）
    pub(crate) fn extract_counter_token(pay_url: &str) -> Option<String> {
        let mut decoded = pay_url.to_string();
        for _ in 0..2 {
            if let Ok(d) = urlencoding::decode(&decoded) {
                if d == decoded {
                    break;
                }
                decoded = d.into_owned();
            }
        }
        let query = decoded.split_once('?')?.1;
        for pair in query.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if k.trim() == "token" && !v.trim().is_empty() {
                    return Some(v.trim().to_string());
                }
            }
        }
        None
    }

    /// 校验拉卡拉 `queryOrderPermission` 响应 JSON 是否具备有效收银台支付终端权限
    pub(crate) fn validate_permission_json(
        val: &serde_json::Value,
        merchant_no: &str,
        sub_channel: Option<&str>,
    ) -> Result<()> {
        let code = val.get("code").and_then(|v| v.as_str()).unwrap_or("");
        if code == "999999" {
            // token 解析格式偶发不兼容时不误杀已创建的收银台链接
            return Ok(());
        }
        if !code.is_empty() && code != "000000" {
            let msg = val
                .get("msg")
                .and_then(|v| v.as_str())
                .unwrap_or("收银台权限校验失败");
            return Err(anyhow!(
                "拉卡拉收银台权限校验失败 [{code}]: {msg} (merchant_no={merchant_no})"
            ));
        }

        let Some(resp_data) = val.get("respData").or_else(|| val.get("resp_data")) else {
            return Ok(());
        };
        let Some(term_infos) = resp_data.get("termInfos").and_then(|v| v.as_array()) else {
            return Ok(());
        };

        // 与拉卡拉 H5 收银台 (chunk-14c1da76) 判定完全对齐：termInfos 为空即弹窗「当前商户未开通支付业务，请联系商户添加支付权限」
        if term_infos.is_empty() {
            return Err(anyhow!(
                "拉卡拉收银台权限校验失败: 当前商户未开通支付业务，请联系商户添加支付权限 (merchant_no={merchant_no})"
            ));
        }

        // 若指定了聚合收银台具体子渠道（微信/支付宝/云闪付/翼支付），进一步核对扫码终端 (bizType="3") 对应 payModeInfos
        let has_mode = |mode_key: &str| -> bool {
            term_infos.iter().any(|t| {
                let biz_type = t.get("bizType").and_then(|v| v.as_str()).unwrap_or("");
                if biz_type != "3" {
                    return false;
                }
                t.get("payModeInfos")
                    .and_then(|m| m.get(mode_key))
                    .is_some_and(|v| match v {
                        serde_json::Value::Null => false,
                        serde_json::Value::Bool(b) => *b,
                        serde_json::Value::String(s) => !s.trim().is_empty(),
                        serde_json::Value::Array(a) => !a.is_empty(),
                        serde_json::Value::Object(o) => !o.is_empty(),
                        serde_json::Value::Number(_) => true,
                    })
            })
        };

        match sub_channel {
            Some("lakala_wechat") if !has_mode("wechat") => {
                return Err(anyhow!(
                    "拉卡拉收银台权限校验失败: 当前商户未开通微信支付业务，请联系商户添加支付权限 (merchant_no={merchant_no})"
                ));
            }
            Some("lakala_alipay") if !has_mode("alipay") => {
                return Err(anyhow!(
                    "拉卡拉收银台权限校验失败: 当前商户未开通支付宝支付业务，请联系商户添加支付权限 (merchant_no={merchant_no})"
                ));
            }
            Some("lakala_bestpay") if !has_mode("bestpay") => {
                return Err(anyhow!(
                    "拉卡拉收银台权限校验失败: 当前商户未开通翼支付业务，请联系商户添加支付权限 (merchant_no={merchant_no})"
                ));
            }
            Some("lakala_unionpay") => {
                let has_union_other = term_infos.iter().any(|t| {
                    matches!(
                        t.get("bizType").and_then(|v| v.as_str()),
                        Some("11" | "12" | "15")
                    )
                });
                if !has_mode("unionpay") && !has_union_other {
                    return Err(anyhow!(
                        "拉卡拉收银台权限校验失败: 当前商户未开通云闪付支付业务，请联系商户添加支付权限 (merchant_no={merchant_no})"
                    ));
                }
            }
            _ => {}
        }

        Ok(())
    }

    /// 预检拉卡拉 H5 收银台订单权限（调用 `/m/ccss/counter/order/queryOrderPermission`）
    async fn verify_cashier_permission(
        &self,
        pay_url: &str,
        sub_channel: Option<&str>,
    ) -> Result<()> {
        let Some(token) = Self::extract_counter_token(pay_url) else {
            return Ok(());
        };
        let base = self.api_base();
        let perm_url = if base.contains(".wsmsd.cn") {
            format!(
                "{}/m/ccss/counter/order/queryOrderPermission",
                base.trim_end_matches('/')
            )
        } else {
            "https://payment.lakala.com/m/ccss/counter/order/queryOrderPermission".to_string()
        };

        let body = serde_json::json!({
            "version": "1.0",
            "reqTime": Self::req_time(),
            "reqData": {
                "token": token,
            }
        });

        let resp = match self
            .http
            .post(&perm_url)
            .timeout(std::time::Duration::from_secs(4))
            .header("Content-Type", "application/json;charset=UTF-8")
            .json(&body)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                let safe_url = perm_url.split(['?', '#']).next().unwrap_or(&perm_url);
                tracing::warn!(
                    "[拉卡拉收银台权限预检] 请求 {} 网络超时或异常，跳过预检放行: {}",
                    safe_url,
                    e
                );
                return Ok(());
            }
        };

        if !resp.status().is_success() {
            tracing::warn!(
                "[拉卡拉收银台权限预检] HTTP 状态码 {} 非 200，跳过预检放行",
                resp.status().as_u16()
            );
            return Ok(());
        }

        let Ok(val) = resp.json::<serde_json::Value>().await else {
            return Ok(());
        };

        Self::validate_permission_json(&val, self.settings.merchant_no.trim(), sub_channel)
    }

    /// 主动查单（聚合收银台订单查询3.0）
    pub async fn query_order(&self, out_trade_no: &str) -> Result<LakalaQueryResponse> {
        let org_no = self.settings.org_no.trim();
        let out_org_code = if org_no.is_empty() {
            None
        } else {
            Some(org_no.to_string())
        };

        let req_payload = LakalaQueryRequest {
            version: "3.0".to_string(),
            req_time: Self::req_time(),
            out_org_code,
            req_data: LakalaQueryReqData {
                merchant_no: self.settings.merchant_no.trim().to_string(),
                out_order_no: out_trade_no.to_string(),
                term_no: None,
            },
        };

        let json_body = serde_json::to_string(&req_payload)
            .map_err(|e| anyhow!("序列化拉卡拉查单报文失败: {e}"))?;
        let timestamp = Self::timestamp_secs();
        let nonce_str = Self::random_str();
        let auth_header = self.build_auth_header(&timestamp, &nonce_str, &json_body)?;

        let url = format!("{}/api/v3/ccss/counter/order/query", self.api_base());
        let resp = self
            .http
            .post(&url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .header("Authorization", auth_header)
            .body(json_body)
            .send()
            .await
            .map_err(|e| anyhow!("请求拉卡拉查单网关失败: {e}"))?;

        let resp_text = resp.text().await.unwrap_or_default();
        let raw_val: serde_json::Value = serde_json::from_str(&resp_text)
            .map_err(|e| anyhow!("解析拉卡拉查单 JSON 失败: {e}"))?;
        let mut query_resp: LakalaQueryResponse = serde_json::from_value(raw_val.clone())
            .map_err(|e| anyhow!("解析拉卡拉查单 JSON 失败: {e}"))?;
        query_resp.raw_json = raw_val
            .get("resp_data")
            .filter(|v| !v.is_null())
            .cloned()
            .or(Some(raw_val));

        // 状态平滑对齐映射：使上层 reconcile 与主动轮询无缝适配聚合收银台体系
        if let Some(ref mut data) = query_resp.resp_data {
            if data.trade_state.is_none() {
                if let Some(status) = data.normalized_order_status() {
                    match status.as_str() {
                        "2" => data.trade_state = Some("SUCCESS".to_string()),
                        "7" | "4" | "3" => data.trade_state = Some("CLOSED".to_string()),
                        _ => data.trade_state = Some("PENDING".to_string()),
                    }
                }
            }
            if data.trade_no.is_none() {
                data.trade_no = data.pay_order_no.clone();
            }
            if data.out_trade_no.is_none() {
                data.out_trade_no = data.out_order_no.clone();
            }
        }

        Ok(query_resp)
    }

    /// 回调通知底层验签：支持 3 行标准拼串与 4/5 行扩展拼串
    pub fn verify_signature_from_parts(
        &self,
        timestamp: &str,
        nonce_str: &str,
        signature_b64: &str,
        serial_no: Option<&str>,
        appid: Option<&str>,
        raw_body: &str,
    ) -> Result<bool> {
        let sign_clean: String = signature_b64.chars().filter(|c| !c.is_whitespace()).collect();
        let signature_bytes = BASE64
            .decode(sign_clean.as_bytes())
            .map_err(|e| anyhow!("拉卡拉签名 Base64 解码失败: {e}"))?;

        let public_key = self.load_public_key()?;
        let verifying_key = rsa::pkcs1v15::VerifyingKey::<Sha256>::new(public_key);
        let sig = rsa::pkcs1v15::Signature::try_from(signature_bytes.as_slice())
            .map_err(|e| anyhow!("无效的拉卡拉签名格式: {e}"))?;

        // 1. 尝试标准 3 行拼串（拉卡拉响应/异步通知推荐标准）：timestamp\nnonce_str\nraw_body\n
        let sign_str_3 = format!("{timestamp}\n{nonce_str}\n{raw_body}\n");
        if verifying_key.verify(sign_str_3.as_bytes(), &sig).is_ok() {
            return Ok(true);
        }

        // 2. 尝试 5 行拼串（含 appid 和 serial_no）
        if let (Some(a), Some(s)) = (appid, serial_no) {
            let sign_str_5 = format!("{a}\n{s}\n{timestamp}\n{nonce_str}\n{raw_body}\n");
            if verifying_key.verify(sign_str_5.as_bytes(), &sig).is_ok() {
                return Ok(true);
            }
        }

        // 3. 尝试 4 行拼串（无 appid，但有 serial_no：\nserial_no\ntimestamp\nnonce_str\nraw_body\n）
        if let Some(s) = serial_no {
            let sign_str_4 = format!("\n{s}\n{timestamp}\n{nonce_str}\n{raw_body}\n");
            if verifying_key.verify(sign_str_4.as_bytes(), &sig).is_ok() {
                return Ok(true);
            }
        }

        tracing::warn!("[拉卡拉验签] 签名校验失败，请检查平台公钥配置或验签待签串");
        Ok(false)
    }

    /// 自动从 HTTP Headers 探测并验签：优先独立 Header（Lklapi-*），后备 Authorization 复合头
    pub fn verify_headers(
        &self,
        headers: &axum::http::HeaderMap,
        raw_body: &str,
    ) -> Result<bool> {
        let sig_opt = headers
            .get("Lklapi-Signature")
            .or_else(|| headers.get("lklapi-signature"))
            .and_then(|v| v.to_str().ok());
        let ts_opt = headers
            .get("Lklapi-Timestamp")
            .or_else(|| headers.get("lklapi-timestamp"))
            .and_then(|v| v.to_str().ok());
        let nonce_opt = headers
            .get("Lklapi-Nonce")
            .or_else(|| headers.get("lklapi-nonce"))
            .and_then(|v| v.to_str().ok());
        let serial_opt = headers
            .get("Lklapi-Serial")
            .or_else(|| headers.get("lklapi-serial"))
            .and_then(|v| v.to_str().ok());

        if let (Some(sig), Some(ts), Some(nonce)) = (sig_opt, ts_opt, nonce_opt) {
            return self.verify_signature_from_parts(
                ts,
                nonce,
                sig,
                serial_opt,
                None,
                raw_body,
            );
        }

        let auth_header = headers
            .get("Authorization")
            .or_else(|| headers.get("authorization"))
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");

        if !auth_header.is_empty() {
            return self.verify_signature(auth_header, raw_body);
        }

        Err(anyhow!(
            "缺少拉卡拉签名请求头 (必须包含 Lklapi-Signature 独立头或 Authorization 复合头)"
        ))
    }

    /// 回调通知验签（从 Authorization 复合头中解析参数验签）
    pub fn verify_signature(
        &self,
        auth_header: &str,
        raw_body: &str,
    ) -> Result<bool> {
        let timestamp = Self::extract_header_attr(auth_header, "timestamp")
            .ok_or_else(|| anyhow!("回调头缺少 timestamp"))?;
        let nonce_str = Self::extract_header_attr(auth_header, "nonce_str")
            .ok_or_else(|| anyhow!("回调头缺少 nonce_str"))?;
        let signature_b64 = Self::extract_header_attr(auth_header, "signature")
            .ok_or_else(|| anyhow!("回调头缺少 signature"))?;
        let appid = Self::extract_header_attr(auth_header, "appid");
        let serial_no = Self::extract_header_attr(auth_header, "serial_no");

        self.verify_signature_from_parts(
            &timestamp,
            &nonce_str,
            &signature_b64,
            serial_no.as_deref(),
            appid.as_deref(),
            raw_body,
        )
    }

    fn extract_header_attr(header: &str, key: &str) -> Option<String> {
        let pattern = format!("{key}=\"");
        let start = header.find(&pattern)? + pattern.len();
        let end = header[start..].find('"')? + start;
        Some(header[start..end].to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lakala_url_whitelist() {
        let settings = PaymentLakalaSettings {
            enabled: true,
            merchant_no: "822000000000001".to_string(),
            term_no: "P0000000".to_string(),
            org_no: "999999".to_string(),
            appid: "OP10000000".to_string(),
            serial_no: "01A0000000AA".to_string(),
            merchant_private_key: "".to_string(),
            lakala_public_key: "".to_string(),
            api_url: "https://evil.com".to_string(),
        };
        let client = LakalaClient::new(settings);
        assert_eq!(client.api_base(), "https://s2.lakala.com");

        let mut valid_settings = client.settings.clone();
        valid_settings.api_url = "https://s2.lakala.com/".to_string();
        let client2 = LakalaClient::new(valid_settings);
        assert_eq!(client2.api_base(), "https://s2.lakala.com");

        for invalid in [
            "https://evil.com/.lakala.com",
            "http://s2.lakala.com",
            "https://s2.lakala.com@evil.com",
        ] {
            let mut bad = client.settings.clone();
            bad.api_url = invalid.to_string();
            assert_eq!(LakalaClient::new(bad).api_base(), "https://s2.lakala.com");
        }
    }

    #[test]
    fn test_lakala_amount_fen_conversion() {
        assert_eq!(LakalaClient::total_amount_fen(10.0), "1000");
        assert_eq!(LakalaClient::total_amount_fen(0.01), "1");
        assert_eq!(LakalaClient::total_amount_fen(99.99), "9999");
        assert_eq!(LakalaClient::total_amount_fen_i64(10.0), 1000);
        assert_eq!(LakalaClient::total_amount_fen_i64(0.01), 1);
        assert_eq!(LakalaClient::total_amount_fen_i64(99.99), 9999);
    }

    #[test]
    fn test_lakala_counter_query_state_normalization() {
        let json_paid = r#"{"code":"000000","msg":"成功","resp_data":{"pay_order_no":"P123","out_order_no":"O456","order_status":"2","total_amount":100}}"#;
        let mut resp: LakalaQueryResponse = serde_json::from_str(json_paid).unwrap();
        if let Some(ref mut data) = resp.resp_data {
            if data.trade_state.is_none() {
                if let Some(status) = data.normalized_order_status() {
                    match status.as_str() {
                        "2" => data.trade_state = Some("SUCCESS".to_string()),
                        "7" | "4" | "3" => data.trade_state = Some("CLOSED".to_string()),
                        _ => data.trade_state = Some("PENDING".to_string()),
                    }
                }
            }
            if data.trade_no.is_none() {
                data.trade_no = data.pay_order_no.clone();
            }
            if data.out_trade_no.is_none() {
                data.out_trade_no = data.out_order_no.clone();
            }
        }
        let data = resp.resp_data.unwrap();
        assert_eq!(data.trade_state.as_deref(), Some("SUCCESS"));
        assert_eq!(data.trade_no.as_deref(), Some("P123"));
        assert_eq!(data.out_trade_no.as_deref(), Some("O456"));
    }

    #[test]
    fn test_lakala_counter_query_state_normalization_with_numeric_status() {
        // 测试数字类型的 order_status (如 2)，必须被弹性反序列化且映射为 SUCCESS
        let json_paid_num = r#"{"code":"000000","msg":"成功","resp_data":{"pay_order_no":"P999","out_order_no":"O888","order_status":2,"total_amount":500}}"#;
        let mut resp: LakalaQueryResponse = serde_json::from_str(json_paid_num).unwrap();
        if let Some(ref mut data) = resp.resp_data {
            if data.trade_state.is_none() {
                if let Some(status) = data.normalized_order_status() {
                    match status.as_str() {
                        "2" => data.trade_state = Some("SUCCESS".to_string()),
                        "7" | "4" | "3" => data.trade_state = Some("CLOSED".to_string()),
                        _ => data.trade_state = Some("PENDING".to_string()),
                    }
                }
            }
            if data.trade_no.is_none() {
                data.trade_no = data.pay_order_no.clone();
            }
            if data.out_trade_no.is_none() {
                data.out_trade_no = data.out_order_no.clone();
            }
        }
        let data = resp.resp_data.unwrap();
        assert_eq!(data.trade_state.as_deref(), Some("SUCCESS"));
        assert_eq!(data.trade_no.as_deref(), Some("P999"));
        assert_eq!(data.out_trade_no.as_deref(), Some("O888"));
    }

    #[test]
    fn test_lakala_header_attr_extractor() {
        let header = r#"LKLAPI-SHA256withRSA appid="OP10000000",serial_no="0123456789AB",timestamp="1600000000",nonce_str="abcdef",signature="xyz123==""#;
        assert_eq!(LakalaClient::extract_header_attr(header, "appid").as_deref(), Some("OP10000000"));
        assert_eq!(LakalaClient::extract_header_attr(header, "serial_no").as_deref(), Some("0123456789AB"));
        assert_eq!(LakalaClient::extract_header_attr(header, "timestamp").as_deref(), Some("1600000000"));
        assert_eq!(LakalaClient::extract_header_attr(header, "nonce_str").as_deref(), Some("abcdef"));
        assert_eq!(LakalaClient::extract_header_attr(header, "signature").as_deref(), Some("xyz123=="));
    }

    #[test]
    fn test_lakala_extract_counter_token_and_permission_validation() {
        let counter_url = "https://pay.lakala.com/r/0000?pageStyle%3DV2%26token%3DTEST_COUNTER_TOKEN_PLACEHOLDER_0000000000000000000000000000000000000000000000000%3D%3D%26amount%3D5000%26payOrderNo%3D26010100000000000000000000001%26mndf%3D1";
        let token = LakalaClient::extract_counter_token(counter_url).expect("should extract token");
        assert_eq!(
            token,
            "TEST_COUNTER_TOKEN_PLACEHOLDER_0000000000000000000000000000000000000000000000000=="
        );

        // 1. 真实空 termInfos 响应：必须报错「当前商户未开通支付业务，请联系商户添加支付权限」
        let no_auth_json: serde_json::Value = serde_json::from_str(
            r#"{"success":true,"code":"000000","msg":"操作成功","respData":{"merchantNo":"822000000000001","termInfos":[],"counterParam":"{\"pay_mode\":\"WECHAT\"}"}}"#,
        )
        .unwrap();
        let err = LakalaClient::validate_permission_json(
            &no_auth_json,
            "822000000000001",
            Some("lakala_wechat"),
        )
        .unwrap_err();
        assert!(err
            .to_string()
            .contains("当前商户未开通支付业务，请联系商户添加支付权限"));

        // 2. 开通了支付宝但未开通微信时，选择 lakala_wechat 必须报错，选择 lakala_alipay 放行
        let alipay_only_json: serde_json::Value = serde_json::from_str(
            r#"{"success":true,"code":"000000","msg":"操作成功","respData":{"merchantNo":"822000000000001","termInfos":[{"bizType":"3","termNo":"A001","payModeInfos":{"alipay":"1"}}]}}"#,
        )
        .unwrap();
        assert!(LakalaClient::validate_permission_json(
            &alipay_only_json,
            "822000000000001",
            Some("lakala_wechat")
        )
        .is_err());
        assert!(LakalaClient::validate_permission_json(
            &alipay_only_json,
            "822000000000001",
            Some("lakala_alipay")
        )
        .is_ok());
    }
}
