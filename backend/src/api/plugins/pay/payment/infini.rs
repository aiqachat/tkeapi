//! Infini hosted checkout. API requests use Ed25519 v2, while merchant
//! webhooks authenticate the original body with a separate HMAC secret.
use crate::models::{order::Order, PaymentInfiniSettings};
use anyhow::{anyhow, ensure, Context, Result};
use axum::http::HeaderMap;
use base64::{engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD}, Engine};
use hmac::{Hmac, Mac};
use reqwest::Method;
use ring::signature::Ed25519KeyPair;
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const ORDER_PATH: &str = "/v2/acquiring/order";

#[derive(Deserialize)]
pub struct Checkout {
    pub order_id: String,
    pub checkout_url: String,
    client_reference: String,
    request_id: Uuid,
}

#[derive(Deserialize)]
pub struct InfiniOrder {
    pub order_id: String,
    pub client_reference: String,
    pub status: String,
    // The query schema uses order_*; webhook and guide examples use amount/currency.
    #[serde(alias = "order_currency")]
    currency: String,
    #[serde(alias = "order_amount")]
    amount: String,
    amount_confirmed: String,
}

impl InfiniOrder {
    pub fn matches_order(&self, order: &Order) -> bool {
        order.payment_method == "infini"
            && !self.order_id.is_empty()
            && order.trade_no.as_deref() == Some(self.order_id.as_str())
            && order.out_trade_no == self.client_reference
            && order.pay_currency.as_deref().is_some_and(|currency|
                self.matches_amount(currency, super::super::amount_to_fen(order.expected_pay_amount())))
    }

    pub fn matches_amount(&self, currency: &str, cents: i64) -> bool {
        cents > 0 && self.currency == currency && micros(&self.amount) == Some(i128::from(cents) * 10_000)
    }

    // Infini allows overpayment. Only the original local principal is credited.
    pub fn fully_paid(&self) -> bool {
        self.status == "paid" && micros(&self.amount).zip(micros(&self.amount_confirmed))
            .is_some_and(|(due, confirmed)| due > 0 && confirmed >= due)
    }

    pub fn expired_unpaid(&self) -> bool {
        self.status == "expired" && micros(&self.amount_confirmed) == Some(0)
    }
}

// Infini represents money as decimal strings with up to six fractional digits.
// Rounding an underpayment to cents here would credit an unpaid fraction.
fn micros(raw: &str) -> Option<i128> {
    let (whole, fraction) = raw.split_once('.').unwrap_or((raw, ""));
    let fraction = fraction.trim_end_matches('0');
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) || fraction.len() > 6 {
        return None;
    }
    let mut units = whole.parse::<i128>().ok()?;
    for digit in fraction.bytes().chain(std::iter::repeat(b'0')).take(6) {
        if !digit.is_ascii_digit() {
            return None;
        }
        units = units.checked_mul(10)?.checked_add(i128::from(digit - b'0'))?;
    }
    Some(units)
}

#[derive(Deserialize)]
#[serde(tag = "event")]
pub enum Notification {
    #[serde(rename = "order.completed")]
    Completed(InfiniOrder),
    #[serde(other)]
    Other,
}

pub fn signed_webhook(headers: &HeaderMap, body: &[u8], secret: &str) -> bool {
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
    let (Some(timestamp), Some(id), Some(signature)) = (
        header("x-webhook-timestamp"), header("x-webhook-event-id"), header("x-webhook-signature"),
    ) else { return false };
    if secret.is_empty() || id.is_empty() || timestamp.parse::<i64>().is_err()
        || header("x-webhook-signature-version").is_some_and(|version| version != "v1")
    {
        return false;
    }
    let Ok(signature) = hex::decode(signature) else { return false };
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else { return false };
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(id.as_bytes());
    mac.update(b".");
    mac.update(body);
    mac.verify_slice(&signature).is_ok()
}

impl PaymentInfiniSettings {
    fn signed_request(&self, method: Method, path: &str, body: Vec<u8>) -> Result<reqwest::RequestBuilder> {
        let (label, der) = x509_cert::der::pem::decode_vec(self.merchant_private_key.trim().as_bytes())
            .map_err(|_| anyhow!("Infini 商户私钥须为 PKCS#8 PEM"))?;
        ensure!(label == "PRIVATE KEY", "Infini 商户私钥须为 PKCS#8 PEM");
        // OpenSSL emits PKCS#8 v1 without the optional embedded public key.
        let key = Ed25519KeyPair::from_pkcs8_maybe_unchecked(&der)
            .map_err(|_| anyhow!("Infini 商户私钥须为 Ed25519"))?;
        let timestamp = chrono::Utc::now().timestamp();
        let nonce = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 16]>());
        let digest = format!("SHA-256={}", STANDARD.encode(Sha256::digest(&body)));
        let key_id = self.key_id.trim();
        let canonical = format!("INFINI-OPENAPI-V2\n{key_id}\n{method}\n{path}\n{timestamp}\n{nonce}\n{digest}\n");
        let signature = STANDARD.encode(key.sign(canonical.as_bytes()).as_ref());
        Ok(reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(15))
            .build()?
            .request(method, format!("https://openapi.infini.money{path}"))
            .header("X-API-Key-ID", key_id)
            .header("X-API-Timestamp", timestamp.to_string())
            .header("X-API-Nonce", nonce)
            .header("Digest", digest)
            .header("Authorization", format!("Ed25519 signature=\"{signature}\""))
            .header("Content-Type", "application/json")
            .body(body))
    }

    async fn request<T: DeserializeOwned>(&self, method: Method, path: &str, body: Vec<u8>) -> Result<T> {
        let response = self.signed_request(method, path, body)?.send().await?;
        let status = response.status();
        let mut data: Value = response.json().await.with_context(|| format!("Infini HTTP {status} 响应解析失败"))?;
        // The OpenAPI schema describes the unwrapped data; the gateway can return a business envelope.
        if let Some(code) = data.get("code") {
            ensure!(code.as_i64() == Some(0), "Infini HTTP {status} 业务错误 {code}: {}", data["message"].as_str().unwrap_or(""));
            data = data["data"].take();
        }
        ensure!(status.is_success(), "Infini HTTP {status}");
        Ok(serde_json::from_value(data)?)
    }

    pub async fn create_checkout(
        &self,
        request_id: Uuid,
        reference: &str,
        amount: &str,
        currency: &str,
        description: &str,
        redirects: Option<(&str, &str)>,
    ) -> Result<Checkout> {
        let mut payload = json!({
            "request_id": request_id, "client_reference": reference, "amount": amount,
            "currency": currency, "order_desc": description, "expires_in": 7200,
        });
        if let Some((success, failure)) = redirects {
            payload["success_url"] = json!(success);
            payload["failure_url"] = json!(failure);
        }
        let checkout: Checkout = self.request(Method::POST, ORDER_PATH, serde_json::to_vec(&payload)?).await?;
        ensure!(checkout.request_id == request_id && checkout.client_reference == reference && !checkout.order_id.is_empty(),
            "Infini 下单响应与本次订单不符");
        let url = reqwest::Url::parse(&checkout.checkout_url)?;
        ensure!(url.scheme() == "https" && url.host_str().is_some(), "Infini 收银台地址无效");
        Ok(checkout)
    }

    pub async fn query_order(&self, id: &str) -> Result<InfiniOrder> {
        let path = format!("{ORDER_PATH}?order_id={}", urlencoding::encode(id));
        self.request(Method::GET, &path, Vec::new()).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infini_webhook_signature_binds_body_and_event_id() {
        let mut headers = HeaderMap::new();
        headers.insert("x-webhook-timestamp", "1730000000".parse().unwrap());
        headers.insert("x-webhook-event-id", "evt-1".parse().unwrap());
        headers.insert("x-webhook-signature", "e5726150af92a5c5a1f3963422519ba9bacbe01db4870534225218816349c3e6".parse().unwrap());
        let body = br#"{"event":"order.completed"}"#;
        assert!(signed_webhook(&headers, body, "fixture-secret"));
        assert!(!signed_webhook(&headers, body, "other-secret"));
        assert!(!signed_webhook(&headers, b"{}", "fixture-secret"));
        headers.insert("x-webhook-event-id", "evt-2".parse().unwrap());
        assert!(!signed_webhook(&headers, body, "fixture-secret"));
    }

    #[test]
    fn infini_ed25519_signs_exact_post_body_and_get_query() {
        use ring::signature::{KeyPair, UnparsedPublicKey, ED25519};
        // RFC 8410 PKCS#8 v1 (the format emitted by openssl genpkey).
        let seed = rand::random::<[u8; 32]>();
        let key = Ed25519KeyPair::from_seed_unchecked(&seed).unwrap();
        let mut der = hex::decode("302e020100300506032b657004220420").unwrap();
        der.extend_from_slice(&seed);
        let pem = x509_cert::der::pem::encode_string(
            "PRIVATE KEY", x509_cert::der::pem::LineEnding::LF, der.as_ref(),
        ).unwrap();
        let config = PaymentInfiniSettings {
            key_id: "123456789ABCDEFGHJKLMNPQRSTUVWXY".into(),
            merchant_private_key: pem,
            ..Default::default()
        };
        for (method, target, body) in [
            (Method::POST, ORDER_PATH, br#"{"amount":"10.01"}"#.as_slice()),
            (Method::GET, "/v2/acquiring/order?order_id=a%2Fb", b"".as_slice()),
        ] {
            let request = config.signed_request(method.clone(), target, body.to_vec()).unwrap().build().unwrap();
            let headers = request.headers();
            let digest = format!("SHA-256={}", STANDARD.encode(Sha256::digest(body)));
            assert_eq!(headers["Digest"], digest);
            assert_eq!(request.body().unwrap().as_bytes().unwrap(), body);
            assert_eq!(request.url().as_str(), format!("https://openapi.infini.money{target}"));
            let nonce = headers["X-API-Nonce"].to_str().unwrap();
            assert_eq!(URL_SAFE_NO_PAD.decode(nonce).unwrap().len(), 16);
            let timestamp = headers["X-API-Timestamp"].to_str().unwrap();
            let canonical = ["INFINI-OPENAPI-V2", &config.key_id, method.as_str(), target, timestamp, nonce, &digest, ""].join("\n");
            let encoded = headers["Authorization"].to_str().unwrap()
                .strip_prefix("Ed25519 signature=\"").unwrap().strip_suffix('"').unwrap();
            UnparsedPublicKey::new(&ED25519, key.public_key())
                .verify(canonical.as_bytes(), &STANDARD.decode(encoded).unwrap()).unwrap();
        }
    }
}
