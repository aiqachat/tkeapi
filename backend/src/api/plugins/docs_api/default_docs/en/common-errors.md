
### 5. Common Error Codes & Troubleshooting

For full HTTP codes, error body formats, and troubleshooting guides, see:

👉 **[Gateway Error Codes & Troubleshooting]({{error_codes_href}})**

**Quick reference**:

| Code | Meaning |
| :---: | :--- |
| **400** | Invalid parameters / content moderation or copyright block |
| **402** | Insufficient account balance (**not** 429) |
| **429** | RPS/RPM limits or in-flight task cap (low balance) |
| **403** | Token / IP / model permission (balance → 402; content filter → 400) |
| **200 + `status: failed`** | Async video/long-task business failure on poll |

HTTP status matches call log `status_code` for traceability by `log_id`.
