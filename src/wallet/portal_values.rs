//! The wallet portal route table (`/api/portal/v1/wallet/me/*` and
//! `/api/portal/v1/wallet/auth/email-change`).

use super::rules::{WalletCharClass, WalletFieldRule, wallet_route_rules};
use crate::route_table::Route;

/// The step-up start's request key: 8–100 of `[A-Za-z0-9_-]` (the pattern, as text).
pub const WALLET_PORTAL_ACTION_KEY_PATTERN: &str = r"^[A-Za-z0-9_-]{8,100}$";
/// The step-up verification code: 6–10 digits.
pub const WALLET_PORTAL_ACTION_CODE_PATTERN: &str = r"^\d{6,10}$";
/// The optional key of the phone verification start: 16–64 of `[A-Za-z0-9_-]`.
pub const WALLET_PORTAL_PHONE_VERIFICATION_KEY_PATTERN: &str = r"^[A-Za-z0-9_-]{16,64}$";
/// The required key of the e-mail change start: 16–64 of `[A-Za-z0-9_-]`.
pub const WALLET_PORTAL_CONTACT_CHANGE_KEY_PATTERN: &str = r"^[A-Za-z0-9_-]{16,64}$";
/// An e-mail change code: 6–10 digits.
pub const WALLET_PORTAL_CONTACT_CODE_PATTERN: &str = r"^\d{6,10}$";
/// Body fields that carry a minor-unit amount string.
pub const WALLET_PORTAL_AMOUNT_FIELDS: &[&str] = &["amount"];

const TRANSFER_OPTIONAL: &[&str] = &[
    "easyAddressResolutionId",
    "destinationWalletNo",
    "destinationPhone",
    "paymentPurpose",
];

/// The customer's own routes, called by your server with a merchant-vouched
/// customer session (`client.wallet().portal(…)`); the same table as the
/// Node SDK's `WALLET_PORTAL_ROUTES`. `idempotency_key` means the SDK
/// requires one (the gateway passes it through on these money routes and the
/// step-up start refuses to run without it). No route takes an end-user id
/// or an OTP channel.
pub const WALLET_PORTAL_ROUTES: &[Route] = &[
    Route::new("getMe", "GET", "/api/portal/v1/wallet/me"),
    Route::new("getBalances", "GET", "/api/portal/v1/wallet/me/balances"),
    Route::new("listWallets", "GET", "/api/portal/v1/wallet/me/wallets"),
    Route::new("getLimits", "GET", "/api/portal/v1/wallet/me/limits")
        .with_query(&["operationType", "currency"]),
    Route::new("getKycLevel", "GET", "/api/portal/v1/wallet/me/kyc-level"),
    // Operations and receipts
    Route::new(
        "listOperations",
        "GET",
        "/api/portal/v1/wallet/me/operations",
    )
    .with_query(&[
        "operationType",
        "createdFrom",
        "createdTo",
        "search",
        "statuses",
        "walletAccountId",
        "status",
        "limit",
        "cursor",
    ]),
    Route::new(
        "getOperation",
        "GET",
        "/api/portal/v1/wallet/me/operations/:operationId",
    ),
    Route::new(
        "getOperationReceipt",
        "GET",
        "/api/portal/v1/wallet/me/operations/:operationId/receipt",
    ),
    // Card top-up into my own wallet (3-D Secure)
    Route::new(
        "startCardTopup",
        "POST",
        "/api/portal/v1/wallet/me/topups/card",
    )
    .with_key()
    .with_body(
        &["creditWalletAccountId", "amount", "currency"],
        &[
            "fundingCardId",
            "returnUrl",
            "buyer",
            "billingAddress",
            "shippingAddress",
        ],
    ),
    Route::new(
        "getTopup",
        "GET",
        "/api/portal/v1/wallet/me/topups/:operationId",
    ),
    // Wallet-to-wallet transfer
    Route::new(
        "quoteW2W",
        "POST",
        "/api/portal/v1/wallet/me/transfers/w2w/quote",
    )
    .with_body(
        &["sourceWalletAccountId", "amount", "currency"],
        TRANSFER_OPTIONAL,
    ),
    Route::new(
        "initiateW2W",
        "POST",
        "/api/portal/v1/wallet/me/transfers/w2w",
    )
    .with_key()
    .with_body(
        &["sourceWalletAccountId", "amount", "currency"],
        &[
            "easyAddressResolutionId",
            "destinationWalletNo",
            "destinationPhone",
            "paymentPurpose",
            "scheduleVersionId",
            "feeQuoteToken",
            "locale",
        ],
    ),
    Route::new(
        "completeW2W",
        "POST",
        "/api/portal/v1/wallet/me/transfers/w2w/:operationId/complete",
    )
    .with_key()
    .with_body(
        &["integrityHash", "nonce"],
        &["otpCode", "trustedActionToken"],
    ),
    // Step-up of a money operation: wallet password + a code bound to the
    // operation → a single-use `trustedActionToken` for complete.
    Route::new(
        "startOperationStepUp",
        "POST",
        "/api/portal/v1/wallet/me/operations/:operationId/step-up",
    )
    .with_key()
    .with_body(&["password"], &["locale"]),
    Route::new(
        "verifyOperationStepUp",
        "POST",
        "/api/portal/v1/wallet/me/operations/:operationId/step-up/verify",
    )
    .with_body(&["challengeId", "code"], &[]),
    // Pay a scanned QR (`amount` only for a static QR)
    Route::new("payQr", "POST", "/api/portal/v1/wallet/me/qr/pay")
        .with_key()
        .with_body(&["payload", "sourceWalletAccountId"], &["amount", "locale"]),
    Route::new(
        "completeQrPay",
        "POST",
        "/api/portal/v1/wallet/me/qr/pay/:qrId/complete",
    )
    .with_key()
    .with_body(
        &["operationId", "integrityHash", "nonce"],
        &["otpCode", "trustedActionToken"],
    ),
    // Payment code shown at the till
    Route::new(
        "mintPaymentCode",
        "POST",
        "/api/portal/v1/wallet/me/payment-code",
    )
    .with_body(&["currency"], &[]),
    Route::new(
        "revokePaymentCode",
        "DELETE",
        "/api/portal/v1/wallet/me/payment-code",
    ),
    // Loyalty, cashback, tier
    Route::new(
        "listLoyaltyPrograms",
        "GET",
        "/api/portal/v1/wallet/me/loyalty/programs",
    ),
    Route::new(
        "getLoyaltyBalance",
        "GET",
        "/api/portal/v1/wallet/me/loyalty/balance",
    )
    .with_query(&["loyaltyProgramId", "lotLimit"])
    .with_required_query(&["loyaltyProgramId"]),
    Route::new(
        "getLoyaltyHistory",
        "GET",
        "/api/portal/v1/wallet/me/loyalty/history",
    )
    .with_query(&["loyaltyProgramId", "limit"])
    .with_required_query(&["loyaltyProgramId"]),
    // The idempotency key travels in the body (`idempotencyKey`), not as a header.
    Route::new(
        "redeemLoyaltyPoints",
        "POST",
        "/api/portal/v1/wallet/me/loyalty/redeem",
    )
    .with_body(
        &[
            "loyaltyProgramId",
            "walletAccountId",
            "points",
            "idempotencyKey",
        ],
        &[],
    ),
    Route::new("getCashback", "GET", "/api/portal/v1/wallet/me/cashback").with_query(&["limit"]),
    Route::new("getTier", "GET", "/api/portal/v1/wallet/me/tier"),
    // Phone verification of the session's identity (always by SMS)
    Route::new(
        "startPhoneVerification",
        "POST",
        "/api/portal/v1/wallet/me/phone-verification/start",
    )
    .with_optional_key()
    .with_body(&[], &["locale"]),
    Route::new(
        "completePhoneVerification",
        "POST",
        "/api/portal/v1/wallet/me/phone-verification/complete",
    )
    .with_body(&["challengeId", "code"], &[]),
    // Wallet e-mail change: wallet password + a code to the current address +
    // a code to the new address. Completion answers `reauthRequired: true`
    // (the platform ends the sessions; sign in again).
    Route::new(
        "startEmailChange",
        "POST",
        "/api/portal/v1/wallet/auth/email-change",
    )
    .with_key()
    .with_body(&["newEmail", "password"], &["locale"]),
    Route::new(
        "getEmailChange",
        "GET",
        "/api/portal/v1/wallet/auth/email-change/:changeId",
    ),
    Route::new(
        "resendEmailChange",
        "POST",
        "/api/portal/v1/wallet/auth/email-change/:changeId/resend",
    )
    .with_body(&[], &["locale"]),
    Route::new(
        "verifyCurrentEmailChange",
        "POST",
        "/api/portal/v1/wallet/auth/email-change/:changeId/current",
    )
    .with_body(&["code"], &["locale"]),
    Route::new(
        "completeEmailChange",
        "POST",
        "/api/portal/v1/wallet/auth/email-change/:changeId/complete",
    )
    .with_body(&["code"], &["locale"]),
];

/// One route of [`WALLET_PORTAL_ROUTES`] by name.
pub fn wallet_portal_route(name: &str) -> Option<&'static Route> {
    WALLET_PORTAL_ROUTES.iter().find(|route| route.name == name)
}

/// The field rules of one portal route.
pub fn wallet_portal_rules(name: &str) -> &'static [(&'static str, WalletFieldRule)] {
    wallet_route_rules(&format!("portal.{name}"))
}

/// The `Idempotency-Key` format of a portal route when the gateway checks it.
pub fn wallet_portal_key_rule(name: &str) -> Option<WalletFieldRule> {
    match name {
        "startOperationStepUp" => Some(WalletFieldRule::Chars {
            class: WalletCharClass::KeyChars,
            min: 8,
            max: 100,
        }),
        "startPhoneVerification" | "startEmailChange" => Some(WalletFieldRule::Chars {
            class: WalletCharClass::KeyChars,
            min: 16,
            max: 64,
        }),
        _ => None,
    }
}

/// Body objects of a portal route the gateway validates (sent as given).
pub fn wallet_portal_pass_through(name: &str) -> &'static [&'static str] {
    match name {
        "startCardTopup" => &["buyer", "billingAddress", "shippingAddress"],
        _ => &[],
    }
}
