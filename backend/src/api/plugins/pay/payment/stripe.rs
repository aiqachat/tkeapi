/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::models::PaymentStripeSettings;
use anyhow::{anyhow, Result};

#[derive(Debug, Clone, serde::Deserialize)]
pub struct StripeQueryResult {
    pub payment_status: String,
    #[allow(dead_code)]
    pub payment_intent: Option<String>,
    pub amount_total: Option<i64>,
    pub currency: Option<String>,
}

pub struct StripeClient {
    settings: PaymentStripeSettings,
    http: reqwest::Client,
}

impl StripeClient {
    pub fn new(settings: PaymentStripeSettings) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .connect_timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { settings, http }
    }

    /// 创建 Stripe Checkout Session（重定向模式）
    /// 返回 Checkout Session URL，前端直接跳转
    pub async fn create_checkout_session(
        &self,
        out_trade_no: &str,
        amount: f64,
        currency: &str,
        description: &str,
        success_url: &str,
        cancel_url: &str,
    ) -> Result<(String, String)> {
        // Stripe 金额以"最小单位"表示（如 USD 是 cents，JPY 是日元本身）
        let amount_minor = self.to_minor_units(amount, currency);
        self.checkout(out_trade_no, amount_minor, currency, description, (success_url, cancel_url), None).await
    }

    /// ArtsAPI card sessions use the original platform order as the idempotency key.
    /// The expiry must also be stable across retries with the same key.
    pub(crate) async fn checkout(
        &self, order: &str, amount_minor: i64, currency: &str, description: &str,
        urls: (&str, &str), merchant_expiry: Option<i64>,
    ) -> Result<(String, String)> {
        let currency_lower = currency.to_lowercase();

        let mut params = vec![
            ("mode", "payment".to_string()),
            ("payment_method_types[]", "card".to_string()),
            (
                "line_items[0][price_data][currency]",
                currency_lower.clone(),
            ),
            (
                "line_items[0][price_data][product_data][name]",
                description.to_string(),
            ),
            (
                "line_items[0][price_data][unit_amount]",
                amount_minor.to_string(),
            ),
            ("line_items[0][quantity]", "1".to_string()),
            ("client_reference_id", order.to_string()),
            ("success_url", urls.0.to_string()),
            ("cancel_url", urls.1.to_string()),
            ("locale", "auto".to_string()),
            (
                "expires_at",
                merchant_expiry.unwrap_or_else(|| chrono::Utc::now().timestamp() + 7200).to_string(),
            ),
        ];

        // 支付宝支付支持的币种列表
        let alipay_currencies = [
            "aud", "cad", "cny", "eur", "gbp", "hkd", "jpy", "myr", "nzd", "sgd", "usd",
        ];
        if merchant_expiry.is_none() && alipay_currencies.contains(&currency_lower.as_str()) {
            params.push(("payment_method_types[]", "alipay".to_string()));
        }

        let mut request = self.http.post("https://api.stripe.com/v1/checkout/sessions");
        if merchant_expiry.is_some() {
            request = request.header("Idempotency-Key", order);
        }
        let resp = request
            .basic_auth(&self.settings.secret_key, None::<&str>)
            .form(&params)
            .send()
            .await
            .map_err(|e| anyhow!("Stripe API 请求失败: {}", e))?;

        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();

        if !status.is_success() {
            let error_msg = if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                v["error"]["message"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            } else if body.trim_start().starts_with('<') {
                format!("Stripe 服务响应异常 (HTTP {})", status.as_u16())
            } else {
                body.chars().take(200).collect::<String>()
            };

            let clean_msg = if error_msg.is_empty() {
                format!("Stripe 接口请求失败 (HTTP {})", status.as_u16())
            } else {
                format!("Stripe: {}", error_msg)
            };

            tracing::warn!("[Stripe支付] Session 创建失败 (HTTP {}): {}", status, body);
            return Err(anyhow!(clean_msg));
        }

        let data: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| anyhow!("Stripe 响应解析失败: {} body={}", e, body))?;

        let session_url = data["url"]
            .as_str()
            .ok_or_else(|| anyhow!("Stripe 响应中缺少 url 字段"))?
            .to_string();

        let session_id = data["id"].as_str().unwrap_or("").to_string();

        Ok((session_url, session_id))
    }

    /// 查询 Stripe Checkout Session 详情（主动向官方 API 验单）
    pub async fn get_session(&self, session_id: &str) -> Result<serde_json::Value> {
        let resp = self
            .http
            .get(format!(
                "https://api.stripe.com/v1/checkout/sessions/{}",
                session_id
            ))
            .basic_auth(&self.settings.secret_key, None::<&str>)
            .send()
            .await?
            .error_for_status()?;
        Ok(resp.json().await?)
    }

    pub async fn query_checkout_session(&self, session_id: &str) -> Result<StripeQueryResult> {
        let val = self.get_session(session_id).await?;
        let payment_status = val["payment_status"].as_str().unwrap_or("unpaid").to_string();
        let payment_intent = val["payment_intent"].as_str().map(|s| s.to_string());
        let amount_total = val["amount_total"].as_i64();
        let currency = val["currency"].as_str().map(|s| s.to_string());
        Ok(StripeQueryResult {
            payment_status,
            payment_intent,
            amount_total,
            currency,
        })
    }

    /// 验证 Stripe Webhook 签名
    /// https://docs.stripe.com/webhooks#verify-official-libraries
    pub fn verify_webhook_signature(&self, payload: &str, sig_header: &str) -> Result<bool> {
        let now = chrono::Utc::now().timestamp();
        self.verify_webhook_signature_at(payload, sig_header, now)
    }

    pub fn verify_webhook_signature_at(
        &self,
        payload: &str,
        sig_header: &str,
        now_secs: i64,
    ) -> Result<bool> {
        const WEBHOOK_TOLERANCE_SECS: u64 = 300;
        let webhook_secret = &self.settings.webhook_secret;
        if webhook_secret.is_empty() {
            return Err(anyhow!("Stripe Webhook Secret 未配置"));
        }

        // 解析 Stripe-Signature header: t=xxx,v1=xxx (支持密钥轮换期多个 v1)
        let mut timestamp = "";
        let mut signatures: Vec<&str> = Vec::new();
        for part in sig_header.split(',') {
            let kv: Vec<&str> = part.splitn(2, '=').collect();
            if kv.len() == 2 {
                match kv[0].trim() {
                    "t" => timestamp = kv[1].trim(),
                    "v1" => {
                        let sig = kv[1].trim();
                        if !sig.is_empty() {
                            signatures.push(sig);
                        }
                    }
                    _ => {}
                }
            }
        }

        if timestamp.is_empty() || signatures.is_empty() {
            return Err(anyhow!("Stripe 签名头格式无效"));
        }

        let ts: i64 = timestamp
            .parse()
            .map_err(|_| anyhow!("Stripe 签名时间戳无效"))?;
        if now_secs.abs_diff(ts) > WEBHOOK_TOLERANCE_SECS {
            return Ok(false);
        }

        // 构造签名字符串: timestamp.payload
        let signed_payload = format!("{}.{}", timestamp, payload);

        // HMAC-SHA256
        use hmac::{Hmac, Mac};
        use sha2::Sha256;

        type HmacSha256 = Hmac<Sha256>;
        let mut mac = HmacSha256::new_from_slice(webhook_secret.as_bytes())
            .map_err(|e| anyhow!("HMAC 初始化失败: {}", e))?;
        mac.update(signed_payload.as_bytes());
        let expected = hex::encode(mac.finalize().into_bytes());

        Ok(signatures.iter().any(|sig| {
            expected.len() == sig.len()
                && expected
                    .bytes()
                    .zip(sig.bytes())
                    .fold(0u8, |acc, (a, b)| acc | (a.to_ascii_lowercase() ^ b.to_ascii_lowercase()))
                    == 0
        }))
    }

    /// 将金额转换为 Stripe 最小单位
    /// 零小数点货币（如 JPY, KRW）不需要乘以 100
    pub fn to_minor_units(&self, amount: f64, currency: &str) -> i64 {
        if currency_minor_decimals(currency) == 0 {
            amount.round() as i64
        } else {
            (amount * 100.0).round() as i64
        }
    }
}

/// Stripe 币种最小单位的小数位数：零小数货币为 0，其余为 2
pub fn currency_minor_decimals(currency: &str) -> u32 {
    let zero_decimal = [
        "bif", "clp", "djf", "gnf", "jpy", "kmf", "krw", "mga", "pyg", "rwf", "ugx", "vnd", "vuv",
        "xaf", "xof", "xpf",
    ];
    let cur = currency.to_lowercase();
    if zero_decimal.contains(&cur.as_str()) {
        0
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webhook_signature_verifies_tolerance_and_multiple_v1() {
        use hmac::{Hmac, Mac};
        use sha2::Sha256;

        let secret = "whsec_test_secret";
        let client = StripeClient::new(PaymentStripeSettings {
            enabled: true,
            secret_key: String::new(),
            publishable_key: String::new(),
            webhook_secret: secret.to_string(),
        });
        let payload = r#"{"id":"evt_1","type":"checkout.session.completed"}"#;
        let ts = 1_700_000_000i64;
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(format!("{ts}.{payload}").as_bytes());
        let valid_sig = hex::encode(mac.finalize().into_bytes());

        // 正常时间窗内 + 多 v1 签名（如密钥轮换期第一个为旧签名、第二个为新签名）
        let header = format!("t={ts},v1=0000deadbeef,v1={valid_sig}");
        assert!(client
            .verify_webhook_signature_at(payload, &header, ts + 120)
            .unwrap());

        // 超过 300s 防重放窗口拒绝
        assert!(!client
            .verify_webhook_signature_at(payload, &header, ts + 301)
            .unwrap());

        // 篡改报文拒绝
        assert!(!client
            .verify_webhook_signature_at(r#"{"id":"evt_2"}"#, &header, ts)
            .unwrap());
    }
}
