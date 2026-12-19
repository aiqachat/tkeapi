/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolcBalanceInfo {
    pub account_id: Option<i64>,
    pub available_balance: f64,
    pub cash_balance: f64,
    pub freeze_amount: f64,
    pub arrears_balance: f64,
    pub credit_limit: f64,
}

fn parse_f64_field(res: &serde_json::Value, key: &str) -> Option<f64> {
    res.get(key).and_then(|v| match v {
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok(),
        serde_json::Value::Number(n) => n.as_f64(),
        _ => None,
    })
}

pub async fn query_balance_detail(ak: &str, sk: &str) -> anyhow::Result<VolcBalanceInfo> {
    let ak = ak.trim();
    let sk = sk.trim();
    if ak.is_empty() || sk.is_empty() {
        anyhow::bail!("请先填写火山引擎 Access Key ID 与 Secret Access Key");
    }

    let host = "open.volcengineapi.com";
    let region = "cn-beijing";
    let service = "billing";
    let action = "QueryBalanceAcct";
    let version = "2022-01-01";

    // 调用公共签名函数
    let query_str = format!("Action={}&Version={}", action, version);
    let (auth_header, x_date, payload_hash) = crate::services::volcengine::volcengine_sign(
        ak, sk, "GET", host, "/", &query_str, service, region, b"",
    );

    // 发起请求
    let url = format!("https://{}/?{}", host, query_str);

    let client = Client::new();
    let req = client
        .get(&url)
        .header("Content-Type", "application/json")
        .header("Host", host)
        .header("X-Date", &x_date)
        .header("X-Content-Sha256", &payload_hash)
        .header("Authorization", &auth_header);
    let resp = crate::services::http_client::with_timeout(req, Duration::from_secs(15))
        .send()
        .await?;

    let resp_text = resp.text().await?;
    tracing::debug!("Volcengine QueryBalanceAcct response len={}", resp_text.len());

    let v: serde_json::Value = serde_json::from_str(&resp_text)?;

    // 检查 ResponseMetadata.Error
    if let Some(meta) = v.get("ResponseMetadata") {
        if let Some(err) = meta.get("Error") {
            anyhow::bail!(
                "火山引擎接口返回错误: Code={}, Message={}",
                err.get("Code")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown"),
                err.get("Message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
            );
        }
    }

    if let Some(res) = v.get("Result") {
        let cash_balance = parse_f64_field(res, "CashBalance").unwrap_or(0.0);
        let available_balance = parse_f64_field(res, "AvailableBalance").unwrap_or(cash_balance);
        let freeze_amount = parse_f64_field(res, "FreezeAmount").unwrap_or(0.0);
        let arrears_balance = parse_f64_field(res, "ArrearsBalance").unwrap_or(0.0);
        let credit_limit = parse_f64_field(res, "CreditLimit").unwrap_or(0.0);
        let account_id = res.get("AccountID").and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
        });
        return Ok(VolcBalanceInfo {
            account_id,
            available_balance,
            cash_balance,
            freeze_amount,
            arrears_balance,
            credit_limit,
        });
    }

    anyhow::bail!("解析火山引擎余额响应失败: {}", resp_text)
}
