/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::models::PaymentAnywaySettings;
use anyhow::{anyhow, Result};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const API_BASE: &str = "https://merchant-api-prod.anyway.sh";
const SIGNING_KEY_URL: &str = "https://api.anyway.sh/v1/webhooks/signing-key";
/// 卡支付 Session 有效期统一为 2 小时（7200 秒），关单后不会再有可付款的收银台
const CHECKOUT_EXPIRES_IN_SECS: i64 = 7200;
const WEBHOOK_TOLERANCE_SECS: u64 = 300;
const KEY_CACHE_TTL: Duration = Duration::from_secs(3600);
/// 未鉴权回调可触发刷新公钥，限频防止被放大成出站请求
const KEY_REFRESH_MIN_INTERVAL: Duration = Duration::from_secs(60);

struct SigningKeyCache {
    keys: Vec<[u8; 32]>,
    checked_at: Option<Instant>,
}

static SIGNING_KEYS: Mutex<SigningKeyCache> = Mutex::new(SigningKeyCache {
    keys: Vec::new(),
    checked_at: None,
});

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnywayCheckoutSession {
    pub id: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub order_id: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnywayOrder {
    #[serde(default)]
    pub status: String,
    /// 税前金额（最小单位）；税费由买家另付，不进余额
    #[serde(default)]
    pub amount_cents: Option<i64>,
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub checkout_session_id: Option<String>,
    #[serde(default)]
    pub merchant_reference: Option<String>,
    #[serde(default)]
    pub refunded: Option<bool>,
    #[serde(default)]
    pub disputed: Option<bool>,
}

impl AnywayOrder {
    pub fn is_paid(&self) -> bool {
        self.status.eq_ignore_ascii_case("PAID")
    }
}

#[derive(Deserialize)]
struct ApiEnvelope {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    data: Option<serde_json::Value>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    error: Option<ApiErrorDetail>,
}

#[derive(Deserialize)]
struct ApiErrorDetail {
    #[serde(default)]
    message: Option<String>,
}

pub struct AnywayClient {
    settings: PaymentAnywaySettings,
    http: reqwest::Client,
}

impl AnywayClient {
    pub fn new(settings: PaymentAnywaySettings) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(5))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { settings, http }
    }

    /// 创建 Checkout Session，返回的 `url` 原样给买家跳转
    pub async fn create_checkout_session(
        &self,
        out_trade_no: &str,
        amount_cents: i64,
        currency: &str,
        product_name: &str,
        success_url: Option<&str>,
        cancel_url: Option<&str>,
    ) -> Result<AnywayCheckoutSession> {
        let mut body = serde_json::json!({
            "pricingData": {
                "productData": { "name": product_name },
                "amount": amount_cents,
                "currency": currency,
                "pricingType": "ONE_TIME",
            },
            "quantity": 1,
            "merchantReference": out_trade_no,
            "expiresIn": CHECKOUT_EXPIRES_IN_SECS,
        });
        if let Some(url) = success_url {
            body["successUrl"] = url.into();
        }
        if let Some(url) = cancel_url {
            body["cancelUrl"] = url.into();
        }
        let resp = self
            .http
            .post(format!("{API_BASE}/v1/checkout-sessions"))
            .header("X-API-Key", self.settings.api_key.trim())
            .header("Idempotency-Key", out_trade_no)
            .json(&body)
            .send()
            .await
            .map_err(|e| anyhow!("Anyway API 请求失败: {}", e))?;
        let session: AnywayCheckoutSession = read_data(resp).await?;
        if session.url.as_deref().is_none_or(str::is_empty) {
            return Err(anyhow!("Anyway 响应中缺少 url 字段"));
        }
        Ok(session)
    }

    pub async fn get_checkout_session(&self, session_id: &str) -> Result<AnywayCheckoutSession> {
        self.get(&format!("/v1/checkout-sessions/{}", path_id(session_id)?))
            .await
    }

    /// API Key 按组织隔离：其它商户的订单在这里查不到
    pub async fn get_order(&self, order_id: &str) -> Result<AnywayOrder> {
        self.get(&format!("/v1/orders/{}", path_id(order_id)?))
            .await
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let resp = self
            .http
            .get(format!("{API_BASE}{path}"))
            .header("X-API-Key", self.settings.api_key.trim())
            .send()
            .await
            .map_err(|e| anyhow!("Anyway API 请求失败: {}", e))?;
        read_data(resp).await
    }

    /// 平台 Ed25519 公钥（进程内缓存）。拉取失败时返回旧缓存，可能为空。
    pub async fn signing_keys(&self, force_refresh: bool) -> Vec<[u8; 32]> {
        {
            let cache = SIGNING_KEYS.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(at) = cache.checked_at {
                let age = at.elapsed();
                let fresh = !cache.keys.is_empty() && age < KEY_CACHE_TTL;
                if age < KEY_REFRESH_MIN_INTERVAL || (fresh && !force_refresh) {
                    return cache.keys.clone();
                }
            }
        }
        let fetched = self.fetch_signing_keys().await;
        let mut cache = SIGNING_KEYS.lock().unwrap_or_else(|e| e.into_inner());
        cache.checked_at = Some(Instant::now());
        match fetched {
            Ok(keys) if !keys.is_empty() => cache.keys = keys,
            Ok(_) => tracing::warn!("[Anyway] 签名公钥接口未返回可用的 Ed25519 公钥"),
            Err(e) => tracing::warn!("[Anyway] 拉取签名公钥失败: {}", e),
        }
        cache.keys.clone()
    }

    async fn fetch_signing_keys(&self) -> Result<Vec<[u8; 32]>> {
        let value: serde_json::Value = self
            .http
            .get(SIGNING_KEY_URL)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(parse_signing_keys(&value))
    }
}

async fn read_data<T: DeserializeOwned>(resp: reqwest::Response) -> Result<T> {
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    let Ok(env) = serde_json::from_str::<ApiEnvelope>(&body) else {
        tracing::warn!(
            "[Anyway] 接口响应无法解析 (HTTP {}): {}",
            status,
            body.chars().take(200).collect::<String>()
        );
        return Err(anyhow!("Anyway 接口响应异常 (HTTP {})", status.as_u16()));
    };
    match env.data {
        Some(data) if status.is_success() && env.success => serde_json::from_value(data)
            .map_err(|e| anyhow!("Anyway 响应解析失败: {}", e)),
        _ => {
            let msg = env
                .error
                .and_then(|e| e.message)
                .or(env.message)
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| "接口请求失败".to_string());
            Err(anyhow!("Anyway: {} (HTTP {})", msg, status.as_u16()))
        }
    }
}

/// 回调里的 ID 会拼进请求路径，只放行官方 ID 的字符集
fn path_id(id: &str) -> Result<&str> {
    let ok = !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if ok {
        Ok(id)
    } else {
        Err(anyhow!("Anyway ID 格式无效"))
    }
}

/// 同时接受 JWKS `keys[].x`（base64url）与 `publicKey`（`whpk_` + base64），去重
fn parse_signing_keys(value: &serde_json::Value) -> Vec<[u8; 32]> {
    let jwks = value["keys"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|jwk| jwk["x"].as_str())
        .filter_map(|x| URL_SAFE_NO_PAD.decode(x.trim_end_matches('=')).ok());
    let raw = value["publicKey"]
        .as_str()
        .and_then(|p| p.strip_prefix("whpk_"))
        .and_then(|p| STANDARD.decode(p).ok());
    let mut keys: Vec<[u8; 32]> = Vec::new();
    for key in jwks.chain(raw).filter_map(|b| <[u8; 32]>::try_from(b).ok()) {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

/// Standard Webhooks `v1a`（Ed25519）验签：签名串为 `webhook-id.webhook-timestamp.raw-body`
pub fn verify_webhook_signature(
    keys: &[[u8; 32]],
    webhook_id: &str,
    timestamp: &str,
    signature_header: &str,
    body: &[u8],
    now: i64,
) -> bool {
    let Ok(ts) = timestamp.parse::<i64>() else {
        return false;
    };
    if webhook_id.is_empty() || now.abs_diff(ts) > WEBHOOK_TOLERANCE_SECS {
        return false;
    }
    let mut signed = Vec::with_capacity(webhook_id.len() + timestamp.len() + body.len() + 2);
    signed.extend_from_slice(webhook_id.as_bytes());
    signed.push(b'.');
    signed.extend_from_slice(timestamp.as_bytes());
    signed.push(b'.');
    signed.extend_from_slice(body);
    signature_header.split_whitespace().any(|versioned| {
        let Some(("v1a", encoded)) = versioned.split_once(',') else {
            return false;
        };
        let Ok(signature) = STANDARD.decode(encoded) else {
            return false;
        };
        keys.iter().any(|key| {
            ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
                .verify(&signed, &signature)
                .is_ok()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    const NOW: i64 = 1_790_000_000;

    fn key_pair() -> Ed25519KeyPair {
        Ed25519KeyPair::from_seed_unchecked(&[7u8; 32]).unwrap()
    }

    fn public_key(kp: &Ed25519KeyPair) -> [u8; 32] {
        <[u8; 32]>::try_from(kp.public_key().as_ref()).unwrap()
    }

    fn sign(kp: &Ed25519KeyPair, id: &str, ts: &str, body: &[u8]) -> String {
        let mut msg = format!("{id}.{ts}.").into_bytes();
        msg.extend_from_slice(body);
        format!("v1a,{}", STANDARD.encode(kp.sign(&msg).as_ref()))
    }

    #[test]
    fn webhook_signature_accepts_only_exact_signed_content() {
        let kp = key_pair();
        let keys = [public_key(&kp)];
        let body = br#"{"type":"order.paid"}"#;
        let ts = NOW.to_string();
        let sig = sign(&kp, "evt_1", &ts, body);
        assert!(verify_webhook_signature(&keys, "evt_1", &ts, &sig, body, NOW));
        // 多签名并存时任一有效即可
        let multi = format!("v1a,AAAA {sig}");
        assert!(verify_webhook_signature(&keys, "evt_1", &ts, &multi, body, NOW));
        // 篡改报文 / 事件 ID / 版本前缀
        assert!(!verify_webhook_signature(&keys, "evt_1", &ts, &sig, b"{}", NOW));
        assert!(!verify_webhook_signature(&keys, "evt_2", &ts, &sig, body, NOW));
        let v1 = sig.replacen("v1a,", "v1,", 1);
        assert!(!verify_webhook_signature(&keys, "evt_1", &ts, &v1, body, NOW));
        // 其它密钥签名
        let other = Ed25519KeyPair::from_seed_unchecked(&[9u8; 32]).unwrap();
        let forged = sign(&other, "evt_1", &ts, body);
        assert!(!verify_webhook_signature(&keys, "evt_1", &ts, &forged, body, NOW));
        assert!(!verify_webhook_signature(&[], "evt_1", &ts, &sig, body, NOW));
    }

    #[test]
    fn webhook_signature_rejects_stale_or_malformed_timestamp() {
        let kp = key_pair();
        let keys = [public_key(&kp)];
        let body = b"{}";
        let stale = (NOW - 301).to_string();
        let sig = sign(&kp, "evt_1", &stale, body);
        assert!(!verify_webhook_signature(&keys, "evt_1", &stale, &sig, body, NOW));
        let edge = (NOW + 300).to_string();
        let sig = sign(&kp, "evt_1", &edge, body);
        assert!(verify_webhook_signature(&keys, "evt_1", &edge, &sig, body, NOW));
        let min = i64::MIN.to_string();
        assert!(!verify_webhook_signature(&keys, "evt_1", &min, "v1a,AAAA", body, NOW));
        assert!(!verify_webhook_signature(&keys, "evt_1", "abc", "v1a,AAAA", body, NOW));
        assert!(!verify_webhook_signature(&keys, "evt_1", &edge, "v1a,%%%", body, NOW));
    }

    #[test]
    fn signing_keys_parse_jwks_and_prefixed_key_deduplicated() {
        let key = public_key(&key_pair());
        let value = serde_json::json!({
            "keyId": "default",
            "publicKey": format!("whpk_{}", STANDARD.encode(key)),
            "keys": [
                { "kty": "OKP", "crv": "Ed25519", "x": URL_SAFE_NO_PAD.encode(key) },
                { "kty": "OKP", "crv": "Ed25519", "x": "too-short" }
            ]
        });
        assert_eq!(parse_signing_keys(&value), vec![key]);
        assert!(parse_signing_keys(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn path_id_blocks_path_injection() {
        assert!(path_id("ORD_abc-123").is_ok());
        assert!(path_id("").is_err());
        assert!(path_id("../v1/me").is_err());
        assert!(path_id("ORD_1?x=1").is_err());
        assert!(path_id("ORD 1").is_err());
    }
}
