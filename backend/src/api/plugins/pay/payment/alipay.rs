/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::models::PaymentAlipaySettings;
use anyhow::{anyhow, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chrono::Local;
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs1v15::VerifyingKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::pkcs8::DecodePublicKey;
use rsa::sha2::Sha256;
use rsa::signature::{SignatureEncoding, Signer, Verifier};
use rsa::{PrivateKey, PublicKey};
use std::collections::BTreeMap;
use urlencoding::encode;

#[derive(Debug, Clone, serde::Deserialize)]
#[allow(dead_code)]
pub struct AlipayQueryResult {
    pub code: String,
    pub msg: Option<String>,
    pub sub_code: Option<String>,
    pub sub_msg: Option<String>,
    pub trade_status: Option<String>,
    pub trade_no: Option<String>,
    pub total_amount: Option<String>,
    pub send_pay_date: Option<String>,
    #[serde(skip)]
    pub raw_json: Option<serde_json::Value>,
}

pub struct AlipayClient {
    settings: PaymentAlipaySettings,
}

impl AlipayClient {
    pub fn new(settings: PaymentAlipaySettings) -> Self {
        Self { settings }
    }

    pub fn generate_page_pay_url(
        &self,
        out_trade_no: &str,
        amount: f64,
        subject: &str,
        notify_url: &str,
        return_url: &str,
    ) -> Result<String> {
        let mut params: BTreeMap<String, String> = BTreeMap::new();
        params.insert("app_id".to_string(), self.settings.app_id.clone());
        params.insert("method".to_string(), "alipay.trade.page.pay".to_string());
        params.insert("format".to_string(), "JSON".to_string());
        params.insert("return_url".to_string(), return_url.to_string());
        params.insert("charset".to_string(), "utf-8".to_string());
        params.insert("sign_type".to_string(), "RSA2".to_string());
        params.insert(
            "timestamp".to_string(),
            Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        );
        params.insert("version".to_string(), "1.0".to_string());
        params.insert("notify_url".to_string(), notify_url.to_string());

        // biz_content
        let biz_content = serde_json::json!({
            "out_trade_no": out_trade_no,
            "product_code": "FAST_INSTANT_TRADE_PAY",
            "total_amount": format!("{:.2}", amount),
            "subject": subject,
            "timeout_express": "2h"
        })
        .to_string();
        params.insert("biz_content".to_string(), biz_content);

        // Sign string
        let sign_str = params
            .iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<String>>()
            .join("&");

        let sign = self.sign_rsa2(&sign_str)?;
        params.insert("sign".to_string(), sign);

        // Build URL encoded query string
        let query_str = params
            .iter()
            .map(|(k, v)| format!("{}={}", k, encode(v)))
            .collect::<Vec<String>>()
            .join("&");

        Ok(format!(
            "https://openapi.alipay.com/gateway.do?{}",
            query_str
        ))
    }

    pub async fn query_order(&self, out_trade_no: &str) -> Result<AlipayQueryResult> {
        let mut params: BTreeMap<String, String> = BTreeMap::new();
        params.insert("app_id".to_string(), self.settings.app_id.clone());
        params.insert("method".to_string(), "alipay.trade.query".to_string());
        params.insert("format".to_string(), "JSON".to_string());
        params.insert("charset".to_string(), "utf-8".to_string());
        params.insert("sign_type".to_string(), "RSA2".to_string());
        params.insert(
            "timestamp".to_string(),
            Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        );
        params.insert("version".to_string(), "1.0".to_string());
        let biz_content = serde_json::json!({ "out_trade_no": out_trade_no }).to_string();
        params.insert("biz_content".to_string(), biz_content);

        let sign_str = params
            .iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<String>>()
            .join("&");
        let sign = self.sign_rsa2(&sign_str)?;
        params.insert("sign".to_string(), sign);

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        let resp = client
            .post("https://openapi.alipay.com/gateway.do?charset=utf-8")
            .form(&params)
            .send()
            .await?;

        let raw_bytes = resp.bytes().await?;
        let body_text = String::from_utf8_lossy(&raw_bytes);
        let body: serde_json::Value = serde_json::from_str(&body_text).map_err(|e| {
            anyhow!(
                "Alipay trade query JSON parse failed: {e}, raw: {}",
                body_text.chars().take(200).collect::<String>()
            )
        })?;
        if let Some(res_val) = body
            .get("alipay_trade_query_response")
            .or_else(|| body.get("error_response"))
        {
            let mut res: AlipayQueryResult = serde_json::from_value(res_val.clone())?;
            res.raw_json = Some(res_val.clone());
            Ok(res)
        } else {
            Err(anyhow!("Alipay trade query response missing: {:?}", body))
        }
    }

    fn sign_rsa2(&self, data: &str) -> Result<String> {
        // Parse private key
        let mut pk_str = self.settings.private_key.trim().to_string();
        if !pk_str.starts_with("-----BEGIN PRIVATE KEY-----")
            && !pk_str.starts_with("-----BEGIN RSA PRIVATE KEY-----")
        {
            pk_str = format!(
                "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----",
                pk_str
                    .chars()
                    .collect::<Vec<char>>()
                    .chunks(64)
                    .map(|c| c.iter().collect::<String>())
                    .collect::<Vec<String>>()
                    .join("\n")
            );
        }

        let priv_key = PrivateKey::from_pkcs8_pem(&pk_str)
            .map_err(|e| anyhow!("Failed to parse Alipay private key: {}", e))?;

        let signing_key = SigningKey::<Sha256>::new(priv_key);
        let signature = signing_key.sign(data.as_bytes());
        let sign_b64 = STANDARD.encode(signature.to_bytes());
        Ok(sign_b64)
    }

    pub fn verify_signature(
        &self,
        params: &BTreeMap<String, String>,
        signature: &str,
    ) -> Result<bool> {
        let sign_str = params
            .iter()
            .filter(|(k, v)| k.as_str() != "sign" && k.as_str() != "sign_type" && !v.is_empty())
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<String>>()
            .join("&");

        let mut pub_str = self.settings.alipay_public_key.trim().to_string();
        if !pub_str.starts_with("-----BEGIN PUBLIC KEY-----") {
            pub_str = format!(
                "-----BEGIN PUBLIC KEY-----\n{}\n-----END PUBLIC KEY-----",
                pub_str
                    .chars()
                    .collect::<Vec<char>>()
                    .chunks(64)
                    .map(|c| c.iter().collect::<String>())
                    .collect::<Vec<String>>()
                    .join("\n")
            );
        }

        let pub_key = PublicKey::from_public_key_pem(&pub_str)
            .map_err(|e| anyhow!("Failed to parse Alipay public key: {}", e))?;

        let verifying_key = VerifyingKey::<Sha256>::new(pub_key);

        let signature_bytes = STANDARD
            .decode(signature)
            .map_err(|e| anyhow!("Base64 decode signature failed: {}", e))?;

        match rsa::pkcs1v15::Signature::try_from(signature_bytes.as_slice()) {
            Ok(sig) => Ok(verifying_key.verify(sign_str.as_bytes(), &sig).is_ok()),
            Err(_) => Ok(false),
        }
    }
}
