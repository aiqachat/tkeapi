/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Shared proxy utilities — user context, billing, logging.
//! All relay handlers reuse these to avoid code duplication.

mod access;
mod billing;
#[cfg(feature = "commercial_plugins")]
mod billing_receipt;
mod channel;
mod context;
mod error_classify;
mod log;
mod media_probe;
mod model_rule;
mod prepay;
pub(crate) mod team_wallet;

pub use access::*;
pub use billing::*;
pub use channel::*;
pub use context::*;
pub use error_classify::*;
pub use log::*;
pub(crate) use log::close_pending_and_refund_inner;
pub(crate) use log::close_disconnected_protected;
#[cfg(feature = "plugin_comfyui")]
pub(crate) use log::{manual_recover_unaccepted_comfy, recover_unaccepted_comfy};
#[cfg(feature = "commercial_plugins")]
pub(crate) use log::refund_merchant_wallet;
#[cfg(feature = "commercial_plugins")]
pub(crate) use log::refund_settled_merchant_wallet;
#[cfg(feature = "commercial_plugins")]
pub(crate) use log::settle_merchant_wallet;
#[cfg(feature = "commercial_plugins")]
pub(crate) use log::verify_merchant_quota_timezones;
pub use media_probe::*;
pub use model_rule::*;
pub use prepay::*;
#[cfg(feature = "commercial_plugins")]
pub(crate) use prepay::frozen_merchant_snapshot;
#[cfg(feature = "commercial_plugins")]
pub(crate) use prepay::merchant_kling_series_output_count;
#[cfg(feature = "commercial_plugins")]
pub(crate) use prepay::AuthorizedTokenScope;
#[cfg(all(test, feature = "commercial_plugins"))]
pub(crate) use prepay::unrestricted_test_scope;
#[cfg(feature = "commercial_plugins")]
pub(crate) use prepay::frozen_merchant_rule;
#[cfg(feature = "commercial_plugins")]
pub(crate) use prepay::validate_merchant_prepayment;

#[cfg(test)]
pub(crate) mod tests;
