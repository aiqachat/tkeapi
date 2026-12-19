/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteDecision {
    Allow,
    Require { perm_key: String, super_only: bool },
}

fn is_read_post(path: &str) -> bool {
    matches!(
        path,
        "/users/consumption/stats_batch"
            | "/finance/recharges/stats_batch"
            | "/finance/orders/batch-details"
            | "/users/ipbot/batch"
            | "/settings/reveal-secret"
    ) || path.ends_with("/preview")
        || path.ends_with("/ping")
        || path.ends_with("/plain")
        || path.ends_with("/reveal")
}

fn starts_with_seg(path: &str, prefix: &str) -> bool {
    path == prefix || (path.starts_with(prefix) && path.as_bytes().get(prefix.len()) == Some(&b'/'))
}

const CORE_PREFIXES: &[(&str, &str, bool)] = &[
    ("/admin_groups", "", true),
    ("/logs", "logs.usage|logs.requests", false),
    ("/task_logs", "logs.tasks", false),
    ("/tokens", "users.list|tokens", false), // | = 任一即可进中间件，细粒度（本人仅限 tokens）在 handler
    ("/users", "users.list|users.admins", false), // | = 任一即可进中间件，细粒度在 handler
    ("/user_levels", "users.levels", false),
    ("/channel-configs", "channels.configs", false),
    ("/channel-categories", "channels.groups", false),
    ("/channels", "channels.groups", false),
    ("/model-api-providers", "models.list", false),
    ("/model-providers", "models.list", false),
    ("/model-types", "models.list", false),
    ("/models", "models.list", false),
    ("/forward-rules", "models.forward_rules", false),
    ("/billing-rules", "models.billing_rules", false),
    ("/settings/database/initialize", "", true),
    ("/settings/database", "settings.database", false),
    ("/settings/storage", "settings.database", false),
    ("/settings/email", "settings.message_notification", false),
    ("/settings/sms", "settings.message_notification", false),
    ("/settings/notification", "settings.message_notification", false),
    ("/settings/usage-stats", "settings.database", false),
    ("/settings/currency", "settings.payment", false),
    ("/settings/upload", "settings.basic", false),
    (
        "/settings",
        "settings.basic|settings.payment|settings.message_notification|settings.oauth|settings.database|marketing.redemptions|marketing.registration_gifts",
        false,
    ),
    ("/announcements", "marketing.announcements", false),
    ("/token-marketing", "marketing.token_marketing", false),
    ("/redemptions", "marketing.redemptions", false),
    ("/finance/invoices", "finance.invoices", false),
    ("/finance/orders", "finance.orders", false),
    ("/finance", "finance.recharges", false),
    ("/team-marketing/teams", "plugin:team_marketing", false),
    ("/team-marketing/theme-promos", "plugin:team_marketing", false),
    ("/assets", "plugin:asset_manager|plugin:asset_manager_intl", false),
    ("/playground-2026/admin", "plugin:playground_2026", false),
    (
        "/plugins/marketing_membership/admin",
        "plugin:marketing_membership|marketing.redemptions|users.list",
        false,
    ),
    #[cfg(feature = "commercial_plugins")]
    (
        "/plugins/pwa_app/site-icons",
        "plugin:pwa_app|settings.basic",
        false,
    ),
];

fn plugin_perm_key(path: &str) -> Option<String> {
    let rest = path.strip_prefix("/plugins/")?;
    let slug = rest.split('/').next().filter(|s| !s.is_empty())?;
    let name = match slug {
        "site-portal" => "site_portal",
        "site-portal-pro" => "site_portal_pro",
        "docs-api" => "docs_api",
        "site-icons" => "site_icons",
        "mcp" => "mcp_service",
        "site-advanced-api" => "site_advanced_api",
        _ => slug,
    };
    Some(format!("plugin:{name}"))
}

pub fn classify_admin_write(full_path: &str, admin_api_prefix: &str) -> WriteDecision {
    let path = full_path.strip_prefix(admin_api_prefix).unwrap_or(full_path);
    if starts_with_seg(path, "/merchant-center/admin") {
        return WriteDecision::Require { perm_key: "plugin:merchant_center".to_string(), super_only: false };
    }
    if is_read_post(path) {
        return WriteDecision::Allow;
    }
    for (prefix, key, super_only) in CORE_PREFIXES {
        if starts_with_seg(path, prefix) {
            return WriteDecision::Require {
                perm_key: (*key).to_string(),
                super_only: *super_only,
            };
        }
    }
    if let Some(key) = plugin_perm_key(path) {
        return WriteDecision::Require {
            perm_key: key,
            super_only: false,
        };
    }
    WriteDecision::Require {
        perm_key: String::new(),
        super_only: false,
    }
}

#[cfg(test)]
mod tests {
    use super::{classify_admin_write, WriteDecision};

    const TEST_ADMIN_PREFIX: &str = "/api/_a7c9e2m4/v1";

    fn admin_path(sub: &str) -> String {
        format!("{TEST_ADMIN_PREFIX}{sub}")
    }

    #[test]
    fn merchant_admin_paths_require_plugin_edit_before_generic_exemptions() {
        for path in ["/merchant-center/admin/withdrawals/1", "/merchant-center/admin/user/1", "/merchant-center/admin/preview"] {
            assert_eq!(classify_admin_write(&admin_path(path), TEST_ADMIN_PREFIX), WriteDecision::Require { perm_key: "plugin:merchant_center".into(), super_only: false });
        }
    }

    #[test]
    fn mcp_admin_routes_map_to_mcp_service_permission() {
        assert_eq!(
            classify_admin_write(&admin_path("/plugins/mcp/settings"), TEST_ADMIN_PREFIX),
            WriteDecision::Require {
                perm_key: "plugin:mcp_service".to_string(),
                super_only: false,
            }
        );
        assert_eq!(
            classify_admin_write(&admin_path("/plugins/mcp/oauth/cleanup"), TEST_ADMIN_PREFIX),
            WriteDecision::Require {
                perm_key: "plugin:mcp_service".to_string(),
                super_only: false,
            }
        );
        #[cfg(feature = "commercial_plugins")]
        assert_eq!(
            classify_admin_write(&admin_path("/plugins/pwa_app/site-icons"), TEST_ADMIN_PREFIX),
            WriteDecision::Require {
                perm_key: "plugin:pwa_app|settings.basic".to_string(),
                super_only: false,
            }
        );
    }

    #[test]
    fn admin_log_and_task_log_routes_map_to_log_permissions() {
        assert_eq!(
            classify_admin_write(
                &admin_path("/task_logs/log_123/terminate"),
                TEST_ADMIN_PREFIX
            ),
            WriteDecision::Require {
                perm_key: "logs.tasks".to_string(),
                super_only: false,
            }
        );
        // 动态路径参数取值为 "user" 时严禁豁免写权限校验
        assert_eq!(
            classify_admin_write(&admin_path("/task_logs/user/terminate"), TEST_ADMIN_PREFIX),
            WriteDecision::Require {
                perm_key: "logs.tasks".to_string(),
                super_only: false,
            }
        );
        assert_eq!(
            classify_admin_write(&admin_path("/task_logs/log_123/sync"), TEST_ADMIN_PREFIX),
            WriteDecision::Require {
                perm_key: "logs.tasks".to_string(),
                super_only: false,
            }
        );
        assert_eq!(
            classify_admin_write(&admin_path("/logs/export"), TEST_ADMIN_PREFIX),
            WriteDecision::Require {
                perm_key: "logs.usage|logs.requests".to_string(),
                super_only: false,
            }
        );
    }

    #[test]
    fn finance_order_routes_separate_read_batch_from_audit_writes() {
        assert_eq!(
            classify_admin_write(
                &admin_path("/finance/orders/batch-details"),
                TEST_ADMIN_PREFIX
            ),
            WriteDecision::Allow
        );
        assert_eq!(
            classify_admin_write(
                &admin_path("/finance/orders/ORD_123/confirm-credit"),
                TEST_ADMIN_PREFIX
            ),
            WriteDecision::Require {
                perm_key: "finance.orders".to_string(),
                super_only: false,
            }
        );
        assert_eq!(
            classify_admin_write(&admin_path("/finance/invoices/42"), TEST_ADMIN_PREFIX),
            WriteDecision::Require {
                perm_key: "finance.invoices".to_string(),
                super_only: false,
            }
        );
        assert_eq!(
            classify_admin_write(&admin_path("/assets/admin/audit/9"), TEST_ADMIN_PREFIX),
            WriteDecision::Require {
                perm_key: "plugin:asset_manager|plugin:asset_manager_intl".to_string(),
                super_only: false,
            }
        );
    }

    #[test]
    fn admin_tokens_and_playground_admin_routes_require_permissions() {
        assert_eq!(
            classify_admin_write(&admin_path("/tokens/10"), TEST_ADMIN_PREFIX),
            WriteDecision::Require {
                perm_key: "users.list|tokens".to_string(),
                super_only: false,
            }
        );
        assert_eq!(
            classify_admin_write(&admin_path("/tokens/10/reveal"), TEST_ADMIN_PREFIX),
            WriteDecision::Allow
        );
        assert_eq!(
            classify_admin_write(&admin_path("/settings/reveal-secret"), TEST_ADMIN_PREFIX),
            WriteDecision::Allow
        );
        assert_eq!(
            classify_admin_write(&admin_path("/playground-2026/admin/skills"), TEST_ADMIN_PREFIX),
            WriteDecision::Require {
                perm_key: "plugin:playground_2026".to_string(),
                super_only: false,
            }
        );
        assert_eq!(
            classify_admin_write("/api/_z3q8n5k1/v1/tokens/10", "/api/_z3q8n5k1/v1"),
            WriteDecision::Require {
                perm_key: "users.list|tokens".to_string(),
                super_only: false,
            }
        );
    }
}
