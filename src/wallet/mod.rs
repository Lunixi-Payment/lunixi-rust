//! Wallet: the closed-loop wallet's merchant surface (`/api/v1/wallet`).
//!
//! [`Wallet`] (`client.wallet()`) with the sub-facades `programs()`,
//! `end_users()`, `wallets()`, `deposits()`, `corporate()`, `fees()`,
//! `transfers()`, `withdrawals()`, `operations()`, `topups()`,
//! `payments()`, `qr()`, `bulk_payouts()` and `customer_sessions()`. Every
//! call is checked against [`WALLET_ROUTES`] before sending.
//!
//! `portal(customer_key, &store)` ([`WalletPortal`]) calls the customer's own
//! routes ([`WALLET_PORTAL_ROUTES`]) with a merchant-vouched customer session.

mod client;
mod customer_tokens;
mod portal;
mod portal_values;
mod rules;
mod values;

pub use client::{
    Wallet, WalletAccounts, WalletBulkPayouts, WalletCampaigns, WalletCorporate, WalletCoupons,
    WalletCustomerSessions, WalletDeposits, WalletEndUsers, WalletFees, WalletLeaderboards,
    WalletLoyalty, WalletOperations, WalletPayments, WalletPrograms, WalletPromoCredits, WalletQr,
    WalletQrImage, WalletQuests, WalletReferrals, WalletRewards, WalletSegments, WalletTopups,
    WalletTransfers, WalletWithdrawals,
};
pub(crate) use customer_tokens::WalletRefreshFlights;
pub use customer_tokens::{
    InMemoryWalletCustomerTokenStore, WalletCustomerSessionInfo, WalletCustomerTokenRecord,
    WalletCustomerTokenStore,
};
pub use portal::{WALLET_PORTAL_DEFAULT_REFRESH_SKEW_SECONDS, WalletPortal};
pub use portal_values::{
    WALLET_PORTAL_ACTION_CODE_PATTERN, WALLET_PORTAL_ACTION_KEY_PATTERN,
    WALLET_PORTAL_AMOUNT_FIELDS, WALLET_PORTAL_CONTACT_CHANGE_KEY_PATTERN,
    WALLET_PORTAL_CONTACT_CODE_PATTERN, WALLET_PORTAL_PHONE_VERIFICATION_KEY_PATTERN,
    WALLET_PORTAL_ROUTES, wallet_portal_key_rule, wallet_portal_pass_through, wallet_portal_route,
    wallet_portal_rules,
};
pub use rules::{
    WALLET_CUSTOMER_SESSION_RULES, WalletCharClass, WalletFieldRule, wallet_route_rules,
};
pub use values::*;
