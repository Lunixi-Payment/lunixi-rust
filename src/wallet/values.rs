//! Wallet values and the route table (`/api/v1/wallet`).

use crate::{
    Error,
    route_table::{NestedFields, Route},
};

/// End-user account types (`accountType`).
pub mod wallet_account_type {
    /// A person.
    pub const PERSONAL: &str = "PERSONAL";
    /// A business.
    pub const BUSINESS: &str = "BUSINESS";
    /// Every type.
    pub const ALL: &[&str] = &[PERSONAL, BUSINESS];
}

/// End-user statuses (`status`).
pub mod wallet_end_user_status {
    /// Active.
    pub const ACTIVE: &str = "ACTIVE";
    /// Frozen: no money movement.
    pub const FROZEN: &str = "FROZEN";
    /// Closed.
    pub const CLOSED: &str = "CLOSED";
    /// Every status.
    pub const ALL: &[&str] = &[ACTIVE, FROZEN, CLOSED];
}

/// KYC levels (`kycLevel`).
pub mod wallet_kyc_level {
    /// No verification.
    pub const NONE: &str = "NONE";
    /// Low.
    pub const LOW: &str = "LOW";
    /// Substantial.
    pub const SUBSTANTIAL: &str = "SUBSTANTIAL";
    /// High.
    pub const HIGH: &str = "HIGH";
    /// Every level.
    pub const ALL: &[&str] = &[NONE, LOW, SUBSTANTIAL, HIGH];
}

/// OTP channels (`otpChannel`).
pub mod wallet_otp_channel {
    /// E-mail.
    pub const EMAIL: &str = "EMAIL";
    /// SMS.
    pub const SMS: &str = "SMS";
    /// Push notification.
    pub const PUSH: &str = "PUSH";
    /// Every channel.
    pub const ALL: &[&str] = &[EMAIL, SMS, PUSH];
}

/// QR code types (`qrType`). Static codes carry no amount; dynamic ones require it.
pub mod wallet_qr_type {
    /// Person-to-person, no amount.
    pub const P2P_STATIC: &str = "P2P_STATIC";
    /// Person-to-person with an amount.
    pub const P2P_DYNAMIC: &str = "P2P_DYNAMIC";
    /// Merchant, no amount.
    pub const MERCHANT_STATIC: &str = "MERCHANT_STATIC";
    /// Merchant with an amount.
    pub const MERCHANT_DYNAMIC: &str = "MERCHANT_DYNAMIC";
    /// Every type.
    pub const ALL: &[&str] = &[P2P_STATIC, P2P_DYNAMIC, MERCHANT_STATIC, MERCHANT_DYNAMIC];
}

/// QR image formats (`format` of `qr().image`).
pub mod wallet_qr_image_format {
    /// SVG (the default).
    pub const SVG: &str = "svg";
    /// PNG.
    pub const PNG: &str = "png";
    /// Every format.
    pub const ALL: &[&str] = &[SVG, PNG];
}

/// Bulk payout target types (`items[].targetType`).
pub mod wallet_bulk_target_type {
    /// Another wallet.
    pub const WALLET: &str = "WALLET";
    /// A bank account.
    pub const IBAN: &str = "IBAN";
    /// Every type.
    pub const ALL: &[&str] = &[WALLET, IBAN];
}

/// Corporate account statuses (`status`).
pub mod wallet_corporate_account_status {
    /// Active.
    pub const ACTIVE: &str = "ACTIVE";
    /// Archived.
    pub const ARCHIVED: &str = "ARCHIVED";
    /// Every status.
    pub const ALL: &[&str] = &[ACTIVE, ARCHIVED];
}

/// Movements a fee can be defined for (`operationType` of `fees().quote`, 15).
/// Card spending (`CARD_AUTH`) is charged on the authorisation.
pub mod wallet_fee_operation_type {
    /// `W2W_TRANSFER`.
    pub const W2W_TRANSFER: &str = "W2W_TRANSFER";
    /// `W2IBAN_WITHDRAW`.
    pub const W2IBAN_WITHDRAW: &str = "W2IBAN_WITHDRAW";
    /// `WITHDRAW_BANK`.
    pub const WITHDRAW_BANK: &str = "WITHDRAW_BANK";
    /// `TOPUP_CARD`.
    pub const TOPUP_CARD: &str = "TOPUP_CARD";
    /// `TOPUP_AGENT`.
    pub const TOPUP_AGENT: &str = "TOPUP_AGENT";
    /// `PAYMENT_BUY`.
    pub const PAYMENT_BUY: &str = "PAYMENT_BUY";
    /// `BILL_PAY`.
    pub const BILL_PAY: &str = "BILL_PAY";
    /// `CASHOUT_ATM`.
    pub const CASHOUT_ATM: &str = "CASHOUT_ATM";
    /// `CASHOUT_QR`.
    pub const CASHOUT_QR: &str = "CASHOUT_QR";
    /// `TOPUP_TRANSFER`.
    pub const TOPUP_TRANSFER: &str = "TOPUP_TRANSFER";
    /// `BULK_PAYOUT_WALLET`.
    pub const BULK_PAYOUT_WALLET: &str = "BULK_PAYOUT_WALLET";
    /// `BULK_PAYOUT_IBAN`.
    pub const BULK_PAYOUT_IBAN: &str = "BULK_PAYOUT_IBAN";
    /// `CRYPTO_SWAP`.
    pub const CRYPTO_SWAP: &str = "CRYPTO_SWAP";
    /// `CRYPTO_TRANSFER`.
    pub const CRYPTO_TRANSFER: &str = "CRYPTO_TRANSFER";
    /// `CARD_AUTH`.
    pub const CARD_AUTH: &str = "CARD_AUTH";
    /// Every value.
    pub const ALL: &[&str] = &[
        W2W_TRANSFER,
        W2IBAN_WITHDRAW,
        WITHDRAW_BANK,
        TOPUP_CARD,
        TOPUP_AGENT,
        PAYMENT_BUY,
        BILL_PAY,
        CASHOUT_ATM,
        CASHOUT_QR,
        TOPUP_TRANSFER,
        BULK_PAYOUT_WALLET,
        BULK_PAYOUT_IBAN,
        CRYPTO_SWAP,
        CRYPTO_TRANSFER,
        CARD_AUTH,
    ];
}

/// `operationType` of an operation.
pub mod wallet_operation_type {
    /// `W2W_TRANSFER`.
    pub const W2W_TRANSFER: &str = "W2W_TRANSFER";
    /// `W2IBAN_WITHDRAW`.
    pub const W2IBAN_WITHDRAW: &str = "W2IBAN_WITHDRAW";
    /// `WITHDRAW_BANK`.
    pub const WITHDRAW_BANK: &str = "WITHDRAW_BANK";
    /// `TOPUP_CARD`.
    pub const TOPUP_CARD: &str = "TOPUP_CARD";
    /// `TOPUP_TRANSFER`.
    pub const TOPUP_TRANSFER: &str = "TOPUP_TRANSFER";
    /// `TOPUP_AGENT`.
    pub const TOPUP_AGENT: &str = "TOPUP_AGENT";
    /// `TOPUP_REFUND`.
    pub const TOPUP_REFUND: &str = "TOPUP_REFUND";
    /// `PAYMENT_BUY`.
    pub const PAYMENT_BUY: &str = "PAYMENT_BUY";
    /// `REFUND_CREDIT`.
    pub const REFUND_CREDIT: &str = "REFUND_CREDIT";
    /// `CASHOUT_ATM`.
    pub const CASHOUT_ATM: &str = "CASHOUT_ATM";
    /// `CASHOUT_QR`.
    pub const CASHOUT_QR: &str = "CASHOUT_QR";
    /// `BILL_PAY`.
    pub const BILL_PAY: &str = "BILL_PAY";
    /// `CRYPTO_SWAP`.
    pub const CRYPTO_SWAP: &str = "CRYPTO_SWAP";
    /// `CARD_AUTH`.
    pub const CARD_AUTH: &str = "CARD_AUTH";
    /// `FEE_GOODWILL_CREDIT`.
    pub const FEE_GOODWILL_CREDIT: &str = "FEE_GOODWILL_CREDIT";
    /// Every value.
    pub const ALL: &[&str] = &[
        W2W_TRANSFER,
        W2IBAN_WITHDRAW,
        WITHDRAW_BANK,
        TOPUP_CARD,
        TOPUP_TRANSFER,
        TOPUP_AGENT,
        TOPUP_REFUND,
        PAYMENT_BUY,
        REFUND_CREDIT,
        CASHOUT_ATM,
        CASHOUT_QR,
        BILL_PAY,
        CRYPTO_SWAP,
        CARD_AUTH,
        FEE_GOODWILL_CREDIT,
    ];
}

/// `resultKind` of a fee quote and `feeResultKind` of an operation.
pub mod wallet_fee_result_kind {
    /// `NO_TARIFF`.
    pub const NO_TARIFF: &str = "NO_TARIFF";
    /// `TARIFF`.
    pub const TARIFF: &str = "TARIFF";
    /// `OWN_FEE`.
    pub const OWN_FEE: &str = "OWN_FEE";
    /// `DISCOUNT`.
    pub const DISCOUNT: &str = "DISCOUNT";
    /// `FREE`.
    pub const FREE: &str = "FREE";
    /// `ALLOWANCE`.
    pub const ALLOWANCE: &str = "ALLOWANCE";
    /// Every value.
    pub const ALL: &[&str] = &[NO_TARIFF, TARIFF, OWN_FEE, DISCOUNT, FREE, ALLOWANCE];
}

/// `feeReason` the customer portal returns (no internal rule key).
pub mod wallet_fee_reason {
    /// `NO_FEE`.
    pub const NO_FEE: &str = "NO_FEE";
    /// `TARIFF`.
    pub const TARIFF: &str = "TARIFF";
    /// `OWN_FEE`.
    pub const OWN_FEE: &str = "OWN_FEE";
    /// `DISCOUNT`.
    pub const DISCOUNT: &str = "DISCOUNT";
    /// `FREE`.
    pub const FREE: &str = "FREE";
    /// `ALLOWANCE`.
    pub const ALLOWANCE: &str = "ALLOWANCE";
    /// Every value.
    pub const ALL: &[&str] = &[NO_FEE, TARIFF, OWN_FEE, DISCOUNT, FREE, ALLOWANCE];
}

/// `rail` of a fee quote (IBAN transfer / bank withdrawal).
pub mod wallet_fee_rail {
    /// `FAST`.
    pub const FAST: &str = "FAST";
    /// `EFT`.
    pub const EFT: &str = "EFT";
    /// `HAVALE`.
    pub const HAVALE: &str = "HAVALE";
    /// Every value.
    pub const ALL: &[&str] = &[FAST, EFT, HAVALE];
}

/// `recipientType` of a fee quote (wallet-to-wallet transfer).
pub mod wallet_fee_recipient_type {
    /// `PERSONAL`.
    pub const PERSONAL: &str = "PERSONAL";
    /// `BUSINESS`.
    pub const BUSINESS: &str = "BUSINESS";
    /// Every value.
    pub const ALL: &[&str] = &[PERSONAL, BUSINESS];
}

/// `spendRegion` of a card spending (`CARD_AUTH`) fee quote.
pub mod wallet_fee_spend_region {
    /// `DOMESTIC`.
    pub const DOMESTIC: &str = "DOMESTIC";
    /// `INTERNATIONAL`.
    pub const INTERNATIONAL: &str = "INTERNATIONAL";
    /// Every value.
    pub const ALL: &[&str] = &[DOMESTIC, INTERNATIONAL];
}

/// `cardEntryMode` of a card spending (`CARD_AUTH`) fee quote: how the card
/// was used.
pub mod wallet_fee_card_entry_mode {
    /// `CONTACTLESS`.
    pub const CONTACTLESS: &str = "CONTACTLESS";
    /// `CHIP`.
    pub const CHIP: &str = "CHIP";
    /// `ECOMMERCE`.
    pub const ECOMMERCE: &str = "ECOMMERCE";
    /// `OTHER`.
    pub const OTHER: &str = "OTHER";
    /// Every value.
    pub const ALL: &[&str] = &[CONTACTLESS, CHIP, ECOMMERCE, OTHER];
}

/// `clamp` of a fee quote: raised to the minimum or cut to the maximum.
pub mod wallet_fee_clamp {
    /// `MIN`.
    pub const MIN: &str = "MIN";
    /// `MAX`.
    pub const MAX: &str = "MAX";
    /// Every value.
    pub const ALL: &[&str] = &[MIN, MAX];
}

/// Unit of a free allowance: movements or a minor-unit amount.
pub mod wallet_fee_allowance_unit {
    /// `COUNT`.
    pub const COUNT: &str = "COUNT";
    /// `AMOUNT`.
    pub const AMOUNT: &str = "AMOUNT";
    /// Every value.
    pub const ALL: &[&str] = &[COUNT, AMOUNT];
}

/// Period of a free allowance.
pub mod wallet_fee_allowance_period {
    /// `DAY`.
    pub const DAY: &str = "DAY";
    /// `WEEK`.
    pub const WEEK: &str = "WEEK";
    /// `MONTH`.
    pub const MONTH: &str = "MONTH";
    /// `YEAR`.
    pub const YEAR: &str = "YEAR";
    /// `LIFETIME`.
    pub const LIFETIME: &str = "LIFETIME";
    /// Every value.
    pub const ALL: &[&str] = &[DAY, WEEK, MONTH, YEAR, LIFETIME];
}

/// `initiationChannel` of an operation: where it was started (set by the gateway).
pub mod wallet_initiation_channel {
    /// `APP`.
    pub const APP: &str = "APP";
    /// `API`.
    pub const API: &str = "API";
    /// `PANEL`.
    pub const PANEL: &str = "PANEL";
    /// `QR_MERCHANT`.
    pub const QR_MERCHANT: &str = "QR_MERCHANT";
    /// `QR_P2P`.
    pub const QR_P2P: &str = "QR_P2P";
    /// `TERMINAL`.
    pub const TERMINAL: &str = "TERMINAL";
    /// `CPM`.
    pub const CPM: &str = "CPM";
    /// `INVOICE`.
    pub const INVOICE: &str = "INVOICE";
    /// `AGENT`.
    pub const AGENT: &str = "AGENT";
    /// `ATM`.
    pub const ATM: &str = "ATM";
    /// `CARD_NETWORK`.
    pub const CARD_NETWORK: &str = "CARD_NETWORK";
    /// `BANK_INBOUND`.
    pub const BANK_INBOUND: &str = "BANK_INBOUND";
    /// `BULK`.
    pub const BULK: &str = "BULK";
    /// `SYSTEM`.
    pub const SYSTEM: &str = "SYSTEM";
    /// Every value.
    pub const ALL: &[&str] = &[
        APP,
        API,
        PANEL,
        QR_MERCHANT,
        QR_P2P,
        TERMINAL,
        CPM,
        INVOICE,
        AGENT,
        ATM,
        CARD_NETWORK,
        BANK_INBOUND,
        BULK,
        SYSTEM,
    ];
}

/// `feeStatus` of a card spend (portal card movements): `NONE` no fee;
/// `RESERVED` the authorisation is open, the reserved fee is shown; `CHARGED`
/// the spend cleared, the fee taken is shown; `RETURNED` declined, reversed or
/// expired — the reserved fee is shown and `totalCharge` is `"0"`.
pub mod wallet_card_fee_status {
    /// `NONE`.
    pub const NONE: &str = "NONE";
    /// `RESERVED`.
    pub const RESERVED: &str = "RESERVED";
    /// `CHARGED`.
    pub const CHARGED: &str = "CHARGED";
    /// `RETURNED`.
    pub const RETURNED: &str = "RETURNED";
    /// Every value.
    pub const ALL: &[&str] = &[NONE, RESERVED, CHARGED, RETURNED];
}

/// `unit` of a wallet basket item (how `quantity` is counted); the gateway
/// default is `PIECE`.
pub mod wallet_basket_unit {
    /// `PIECE`.
    pub const PIECE: &str = "PIECE";
    /// `KG`.
    pub const KG: &str = "KG";
    /// `G`.
    pub const G: &str = "G";
    /// `L`.
    pub const L: &str = "L";
    /// `ML`.
    pub const ML: &str = "ML";
    /// `M`.
    pub const M: &str = "M";
    /// `HOUR`.
    pub const HOUR: &str = "HOUR";
    /// `DAY`.
    pub const DAY: &str = "DAY";
    /// `MONTH`.
    pub const MONTH: &str = "MONTH";
    /// `SERVICE`.
    pub const SERVICE: &str = "SERVICE";
    /// Every value.
    pub const ALL: &[&str] = &[PIECE, KG, G, L, ML, M, HOUR, DAY, MONTH, SERVICE];
}

/// 400 basket errors of the wallet payment, collect and QR routes; nothing is
/// booked.
pub mod wallet_basket_error_code {
    /// `basketItems` is missing (payment request, collect, merchant dynamic QR).
    pub const REQUIRED: &str = "WALLET_BASKET_REQUIRED";
    /// An item or `orderDescription` is not valid, or a basket was sent where
    /// none is taken.
    pub const INVALID: &str = "WALLET_BASKET_INVALID";
    /// The item prices do not add up to `amount`.
    pub const TOTAL_MISMATCH: &str = "WALLET_BASKET_TOTAL_MISMATCH";
    /// More than 200 items, or a basket larger than 128 KB.
    pub const TOO_LARGE: &str = "WALLET_BASKET_TOO_LARGE";
}

/// Required fields of a wallet basket item (the card basket item); `price` is
/// the line total in minor units and the prices add up to `amount`.
pub const WALLET_BASKET_ITEM_REQUIRED: &[&str] = &["id", "name", "price", "category1", "itemType"];
/// Optional fields of a wallet basket item. With `unitPrice`, `price` =
/// `unitPrice` × `quantity` − `discountAmount`.
pub const WALLET_BASKET_ITEM_OPTIONAL: &[&str] = &[
    "category2",
    "productCategory",
    "quantity",
    "unit",
    "unitPrice",
    "discountAmount",
    "vatRate",
    "vatAmount",
    "sku",
    "barcode",
    "description",
    "imageUrl",
    "productUrl",
];
/// Basket item fields that carry a minor-unit amount string (`"0"` allowed).
pub const WALLET_BASKET_AMOUNT_FIELDS: &[&str] =
    &["price", "unitPrice", "discountAmount", "vatAmount"];
/// Basket fields of a payment / operation detail (`operation`); all `null`
/// without a basket.
pub const WALLET_BASKET_DETAIL_FIELDS: &[&str] = &[
    "basketItems",
    "orderDescription",
    "basketItemCount",
    "basketDigest",
];
/// The most items a wallet basket takes.
pub const WALLET_BASKET_MAX_ITEMS: usize = 200;
/// The longest `orderDescription`, in characters.
pub const WALLET_ORDER_DESCRIPTION_MAX: usize = 140;
/// `quantity`: a decimal string with at most 3 fraction digits, greater than 0.
pub const WALLET_BASKET_QUANTITY_PATTERN: &str = r"^(0|[1-9][0-9]{0,6})(\.[0-9]{1,3})?$";
/// `vatRate`: a percentage string between 0 and 100, at most 2 fraction digits.
pub const WALLET_BASKET_VAT_RATE_PATTERN: &str = r"^(0|[1-9][0-9]?|100)(\.[0-9]{1,2})?$";

/// `details` of 422 `WALLET_BULK_INSUFFICIENT_FUNDS`: minor-unit amounts in the
/// batch currency (`requiredMinor` = amounts + fees + taxes, `shortfallMinor` =
/// what is missing). They are the keys of
/// [`Error::WalletBulkInsufficientFunds`](crate::Error::WalletBulkInsufficientFunds)
/// `details`; nothing else of the answer is kept.
pub const WALLET_BULK_INSUFFICIENT_FUNDS_DETAIL_FIELDS: &[&str] = &[
    "requiredMinor",
    "availableMinor",
    "shortfallMinor",
    "amountMinor",
    "feeTotalMinor",
    "taxTotalMinor",
    "currency",
];

/// `paymentPurpose` prefix of a fee refund credit (`FEE_GOODWILL_CREDIT`).
pub const WALLET_FEE_REFUND_PURPOSE_PREFIX: &str = "FEE_REFUND:";

/// The movement whose fee a fee refund credit returned (`FEE_REFUND:CASHOUT_ATM`
/// → `CASHOUT_ATM`); `None` for any other purpose. The credit's
/// `destinationRef` is the record the fee was taken on.
pub fn wallet_fee_refund_movement(payment_purpose: &str) -> Option<&str> {
    let movement = payment_purpose
        .trim()
        .strip_prefix(WALLET_FEE_REFUND_PURPOSE_PREFIX)?;
    let valid = (1..=48).contains(&movement.len())
        && movement
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
    valid.then_some(movement)
}

/// Fee related error codes of the wallet routes.
pub mod wallet_fee_error_code {
    /// 400; with a `quote expired: … re-quote required` message the fee changed
    /// since the quote.
    pub const VALIDATION: &str = "WALLET_VALIDATION";
    /// 400: the `feeQuoteToken` sent back was altered or is not readable.
    pub const QUOTE_INVALID: &str = "WALLET_INTEGRITY_INVALID";
    /// 422: a bulk payout with fees whose balance does not cover amounts + fees
    /// + taxes.
    pub const BULK_INSUFFICIENT_FUNDS: &str = "WALLET_BULK_INSUFFICIENT_FUNDS";
    /// 422: a card top-up whose fee + tax is not less than the amount, so
    /// nothing would reach the wallet. The card is not charged; ask for a
    /// higher amount (the fee quote flags it with `amountTooLow`).
    pub const TOPUP_AMOUNT_TOO_LOW: &str = "WALLET_TOPUP_AMOUNT_TOO_LOW";
    /// The customer's free allowance was used up by another operation.
    pub const ALLOWANCE_EXHAUSTED: &str = "WALLET_FEE_ALLOWANCE_EXHAUSTED";
}

/// True when an `initiate_*` call was refused because the fee shown to the
/// customer is no longer the fee that would be charged (the fee changed, the
/// `feeQuoteToken` expired after 10 minutes, or it belongs to another request).
/// Quote again, show the new fee and ask the customer to confirm again; do not
/// retry silently.
///
/// This is the check on a `code` and a gateway `message` you read yourself.
/// The SDK's errors carry no gateway message (by design): on an error returned
/// by the SDK use [`is_wallet_fee_requote_error`].
pub fn is_wallet_fee_requote_required(code: &str, message: Option<&str>) -> bool {
    if code == wallet_fee_error_code::QUOTE_INVALID {
        return true;
    }
    if code != wallet_fee_error_code::VALIDATION {
        return false;
    }
    let text = message.unwrap_or_default().to_ascii_lowercase();
    text.find("quote expired:")
        .is_some_and(|start| text[start..].contains("re-quote required"))
}

/// True when `error` is an `initiate_*` refusal because the fee shown to the
/// customer is no longer the fee that would be charged:
/// [`Error::WalletFeeRequoteRequired`] (the fee changed, the `feeQuoteToken`
/// expired or it belongs to another request) or `Error::Api` with
/// [`wallet_fee_error_code::QUOTE_INVALID`] (an altered or unreadable token).
/// Quote again, show the new fee and ask the customer to confirm again; do not
/// retry silently.
pub fn is_wallet_fee_requote_error(error: &Error) -> bool {
    match error {
        Error::WalletFeeRequoteRequired { .. } => true,
        Error::Api { code, .. } => code == wallet_fee_error_code::QUOTE_INVALID,
        _ => false,
    }
}

/// Customer session revoke reasons (`reason` of `customer_sessions().revoke`).
pub mod wallet_customer_session_revoke_reason {
    /// The customer's account was deleted on your side.
    pub const USER_DELETED: &str = "USER_DELETED";
    /// The wallet was detached from your store (the gateway's default).
    pub const WALLET_DETACHED: &str = "WALLET_DETACHED";
    /// The customer's credentials changed.
    pub const CREDENTIALS_CHANGED: &str = "CREDENTIALS_CHANGED";
    /// Every reason.
    pub const ALL: &[&str] = &[USER_DELETED, WALLET_DETACHED, CREDENTIALS_CHANGED];
}

/// Where the customer session code was sent (information only).
pub mod wallet_customer_session_delivery_channel {
    /// E-mail.
    pub const EMAIL: &str = "EMAIL";
    /// SMS.
    pub const SMS: &str = "SMS";
    /// Every channel.
    pub const ALL: &[&str] = &[EMAIL, SMS];
}

/// `otpPurpose` of a customer session start.
pub mod wallet_customer_session_otp_purpose {
    /// First activation.
    pub const MERCHANT_LOGIN: &str = "MERCHANT_LOGIN";
    /// An active customer signing in again.
    pub const LOGIN: &str = "LOGIN";
    /// An active customer verifying the device.
    pub const DEVICE_VERIFY: &str = "DEVICE_VERIFY";
    /// Every purpose.
    pub const ALL: &[&str] = &[MERCHANT_LOGIN, LOGIN, DEVICE_VERIFY];
}

/// `enrollment` of a create-end-user answer that carried `customerContact`.
pub mod wallet_customer_enrollment_status {
    /// A new customer identity was created.
    pub const CREATED: &str = "CREATED";
    /// The end user was already enrolled.
    pub const ALREADY_ENROLLED: &str = "ALREADY_ENROLLED";
    /// Linked to an existing, verified wallet identity (codes go to its own
    /// address; starting a session needs the wallet password).
    pub const LINKED_EXISTING: &str = "LINKED_EXISTING";
    /// Every status.
    pub const ALL: &[&str] = &[CREATED, ALREADY_ENROLLED, LINKED_EXISTING];
}

/// Customer identity statuses.
pub mod wallet_customer_identity_status {
    /// Not activated yet.
    pub const PENDING_ACTIVATION: &str = "PENDING_ACTIVATION";
    /// Active.
    pub const ACTIVE: &str = "ACTIVE";
    /// Every status.
    pub const ALL: &[&str] = &[PENDING_ACTIVATION, ACTIVE];
}

/// Wallet attach statuses.
pub mod wallet_customer_attach_status {
    /// Attached now.
    pub const ATTACHED: &str = "ATTACHED";
    /// Already attached.
    pub const ALREADY_ATTACHED: &str = "ALREADY_ATTACHED";
    /// Every status.
    pub const ALL: &[&str] = &[ATTACHED, ALREADY_ATTACHED];
}

/// Error codes of the customer session routes and of the portal calls made
/// with its tokens: only the codes the gateway returns. A missing key
/// permission is always 403 `auth.permission.forbidden` on these routes.
pub mod wallet_customer_session_error_code {
    pub const PERMISSION_FORBIDDEN: &str = "auth.permission.forbidden";
    pub const RATE_LIMIT_EXCEEDED: &str = "RATE_LIMIT_EXCEEDED";
    // Wallet side
    pub const NOT_FOUND: &str = "WALLET_NOT_FOUND";
    pub const CONTACT_PINNED: &str = "WALLET_CUSTOMER_CONTACT_PINNED";
    pub const CONTACT_CONFLICT: &str = "WALLET_CUSTOMER_CONTACT_CONFLICT";
    pub const ENDUSER_ATTACH_MISMATCH: &str = "WALLET_ENDUSER_ATTACH_MISMATCH";
    pub const ATTACH_UNCONFIRMED: &str = "WALLET_CUSTOMER_ATTACH_UNCONFIRMED";
    pub const NOT_ENROLLED: &str = "WALLET_CUSTOMER_NOT_ENROLLED";
    pub const STATE_INVALID: &str = "WALLET_STATE_INVALID";
    pub const STORE_NAME_UNAVAILABLE: &str = "WALLET_STORE_NAME_UNAVAILABLE";
    pub const SESSION_NOT_ISSUED: &str = "WALLET_CUSTOMER_SESSION_NOT_ISSUED";
    pub const REVOKE_INCOMPLETE: &str = "WALLET_CUSTOMER_REVOKE_INCOMPLETE";
    // Session tokens (refresh and portal)
    pub const SESSION_BINDING_MISMATCH: &str = "AUTH_SESSION_BINDING_MISMATCH";
    pub const SESSION_BINDING_REQUIRED: &str = "AUTH_SESSION_BINDING_REQUIRED";
    pub const REFRESH_REUSED: &str = "AUTH_REFRESH_REUSED";
    pub const REFRESH_INVALID: &str = "AUTH_REFRESH_INVALID";
    pub const REFRESH_IN_PROGRESS: &str = "AUTH_REFRESH_IN_PROGRESS";
    pub const SESSION_EXPIRED: &str = "AUTH_SESSION_EXPIRED";
    pub const CUSTOMER_SESSION_INVALID: &str = "AUTH_CUSTOMER_SESSION_INVALID";
    pub const CUSTOMER_REAUTH_REQUIRED: &str = "AUTH_CUSTOMER_REAUTH_REQUIRED";
    pub const DEVICE_REVERIFY_REQUIRED: &str = "AUTH_DEVICE_REVERIFY_REQUIRED";
    // Customer authentication
    pub const MERCHANT_SESSION_INPUT_INVALID: &str = "AUTH_MERCHANT_SESSION_INPUT_INVALID";
    pub const MERCHANT_SESSION_UNAVAILABLE: &str = "AUTH_MERCHANT_SESSION_UNAVAILABLE";
    pub const MERCHANT_SESSION_RATE_LIMITED: &str = "AUTH_MERCHANT_SESSION_RATE_LIMITED";
    pub const MERCHANT_SESSION_PASSWORD_NOT_EXPECTED: &str =
        "AUTH_MERCHANT_SESSION_PASSWORD_NOT_EXPECTED";
    pub const MERCHANT_REVOKE_REASON_INVALID: &str = "AUTH_MERCHANT_REVOKE_REASON_INVALID";
    pub const CUSTOMER_PHONE_INVALID: &str = "AUTH_CUSTOMER_PHONE_INVALID";
    pub const CUSTOMER_EMAIL_REQUIRED: &str = "AUTH_CUSTOMER_EMAIL_REQUIRED";
    pub const CUSTOMER_PASSWORD_REQUIRED: &str = "AUTH_CUSTOMER_PASSWORD_REQUIRED";
    pub const CUSTOMER_PASSWORD_EXPIRED: &str = "AUTH_CUSTOMER_PASSWORD_EXPIRED";
    pub const CUSTOMER_OTP_DESTINATION_NOT_VERIFIED: &str =
        "AUTH_CUSTOMER_OTP_DESTINATION_NOT_VERIFIED";
    pub const INVALID_CREDENTIALS: &str = "AUTH_INVALID_CREDENTIALS";
    pub const CREDENTIAL_BINDING_MISMATCH: &str = "AUTH_CREDENTIAL_BINDING_MISMATCH";
    pub const ACCOUNT_NOT_ACTIVE: &str = "AUTH_ACCOUNT_NOT_ACTIVE";
    pub const ACCOUNT_LOCKED: &str = "AUTH_ACCOUNT_LOCKED";
    pub const CONTACT_SYNC_PENDING: &str = "AUTH_CONTACT_SYNC_PENDING";
    pub const OTP_INVALID: &str = "AUTH_OTP_INVALID";
    pub const OTP_INVALID_INPUT: &str = "AUTH_OTP_INVALID_INPUT";
    pub const OTP_VERIFY_FAILED: &str = "AUTH_OTP_VERIFY_FAILED";
    pub const OTP_EXPIRED: &str = "AUTH_OTP_EXPIRED";
    pub const OTP_NOT_PENDING: &str = "AUTH_OTP_NOT_PENDING";
    pub const OTP_FRESH_START_REQUIRED: &str = "AUTH_OTP_FRESH_START_REQUIRED";
    pub const OTP_RESEND_THROTTLED: &str = "AUTH_OTP_RESEND_THROTTLED";
    pub const OTP_ACCOUNT_LOCKED: &str = "AUTH_OTP_ACCOUNT_LOCKED";
    pub const OTP_ACCOUNT_UNAVAILABLE: &str = "AUTH_OTP_ACCOUNT_UNAVAILABLE";
    pub const OTP_DEVICE_UNAVAILABLE: &str = "AUTH_OTP_DEVICE_UNAVAILABLE";
    pub const OTP_CHANNEL_UNAVAILABLE: &str = "AUTH_OTP_CHANNEL_UNAVAILABLE";
    pub const SERVICE_UNAVAILABLE: &str = "AUTH_SERVICE_UNAVAILABLE";
    pub const INTERNAL_ERROR: &str = "AUTH_INTERNAL_ERROR";
    /// 502, customer-session endpoints only: auth answered with a code the
    /// gateway does not map.
    pub const UPSTREAM_ERROR: &str = "AUTH_UPSTREAM_ERROR";
    // Phone verification (portal `me/phone-verification/*`)
    pub const CONTACT_CHANGE_IN_PROGRESS: &str = "AUTH_CONTACT_CHANGE_IN_PROGRESS";
    pub const CUSTOMER_IDENTITY_NOT_FOUND: &str = "AUTH_CUSTOMER_IDENTITY_NOT_FOUND";
    pub const PHONE_VERIFICATION_BINDING_INVALID: &str =
        "AUTH_CUSTOMER_PHONE_VERIFICATION_BINDING_INVALID";
    pub const PHONE_VERIFICATION_REJECTED: &str = "AUTH_CUSTOMER_PHONE_VERIFICATION_REJECTED";
    pub const PHONE_VERIFICATION_UNAVAILABLE: &str = "AUTH_CUSTOMER_PHONE_VERIFICATION_UNAVAILABLE";
    /// Every code above.
    pub const ALL: &[&str] = &[
        PERMISSION_FORBIDDEN,
        RATE_LIMIT_EXCEEDED,
        NOT_FOUND,
        CONTACT_PINNED,
        CONTACT_CONFLICT,
        ENDUSER_ATTACH_MISMATCH,
        ATTACH_UNCONFIRMED,
        NOT_ENROLLED,
        STATE_INVALID,
        STORE_NAME_UNAVAILABLE,
        SESSION_NOT_ISSUED,
        REVOKE_INCOMPLETE,
        SESSION_BINDING_MISMATCH,
        SESSION_BINDING_REQUIRED,
        REFRESH_REUSED,
        REFRESH_INVALID,
        REFRESH_IN_PROGRESS,
        SESSION_EXPIRED,
        CUSTOMER_SESSION_INVALID,
        CUSTOMER_REAUTH_REQUIRED,
        DEVICE_REVERIFY_REQUIRED,
        MERCHANT_SESSION_INPUT_INVALID,
        MERCHANT_SESSION_UNAVAILABLE,
        MERCHANT_SESSION_RATE_LIMITED,
        MERCHANT_SESSION_PASSWORD_NOT_EXPECTED,
        MERCHANT_REVOKE_REASON_INVALID,
        CUSTOMER_PHONE_INVALID,
        CUSTOMER_EMAIL_REQUIRED,
        CUSTOMER_PASSWORD_REQUIRED,
        CUSTOMER_PASSWORD_EXPIRED,
        CUSTOMER_OTP_DESTINATION_NOT_VERIFIED,
        INVALID_CREDENTIALS,
        CREDENTIAL_BINDING_MISMATCH,
        ACCOUNT_NOT_ACTIVE,
        ACCOUNT_LOCKED,
        CONTACT_SYNC_PENDING,
        OTP_INVALID,
        OTP_INVALID_INPUT,
        OTP_VERIFY_FAILED,
        OTP_EXPIRED,
        OTP_NOT_PENDING,
        OTP_FRESH_START_REQUIRED,
        OTP_RESEND_THROTTLED,
        OTP_ACCOUNT_LOCKED,
        OTP_ACCOUNT_UNAVAILABLE,
        OTP_DEVICE_UNAVAILABLE,
        OTP_CHANNEL_UNAVAILABLE,
        SERVICE_UNAVAILABLE,
        INTERNAL_ERROR,
        UPSTREAM_ERROR,
        CONTACT_CHANGE_IN_PROGRESS,
        CUSTOMER_IDENTITY_NOT_FOUND,
        PHONE_VERIFICATION_BINDING_INVALID,
        PHONE_VERIFICATION_REJECTED,
        PHONE_VERIFICATION_UNAVAILABLE,
    ];
}

/// 422 password policy refusals of `complete` (`newPassword`). The code is not
/// consumed: ask for another password and complete again with the same code.
pub const WALLET_CUSTOMER_PASSWORD_POLICY_CODES: &[&str] = &[
    "AUTH_CUSTOMER_PASSWORD_TOO_SHORT",
    "AUTH_CUSTOMER_PASSWORD_TOO_LONG",
    "AUTH_CUSTOMER_PASSWORD_SEQUENTIAL",
    "AUTH_CUSTOMER_PASSWORD_REPEATED",
    "AUTH_CUSTOMER_PASSWORD_DATE_PATTERN",
    "AUTH_CUSTOMER_PASSWORD_CONTAINS_PHONE",
    "AUTH_CUSTOMER_PASSWORD_TOO_COMMON",
    "AUTH_CUSTOMER_PASSWORD_INVALID",
    "AUTH_CUSTOMER_PASSWORD_REUSED",
];

/// The plugin installation id: one per installation, stable (the pattern the
/// SDK checks, as text).
pub const WALLET_CLIENT_INSTANCE_ID_PATTERN: &str = r"^[A-Za-z0-9][A-Za-z0-9._:-]{7,127}$";
/// The device name the customer sees (`Mağaza: example.com`), trimmed.
pub const WALLET_CLIENT_LABEL_PATTERN: &str =
    r#"^[\p{L}\p{N}][^<>{}"\r\n\u0000-\u001f\u007f]{1,63}$"#;
/// `locale` of the customer session and phone verification routes.
pub const WALLET_LOCALE_PATTERN: &str = r"^[a-z]{2,3}(-[A-Za-z]{2,4})?$";
/// The customer session code: 4–10 digits, as text.
pub const WALLET_SESSION_CODE_PATTERN: &str = r"^\d{4,10}$";
/// `customerContact` of create end user: the code address, pinned for good.
pub const WALLET_CUSTOMER_CONTACT_FIELDS: &[&str] = &["email"];
/// Longest `customerContact.email` (UTF-16 code units).
pub const WALLET_CUSTOMER_CONTACT_EMAIL_MAX: usize = 160;

/// Minor units as a decimal string: `"12550"` is 125.50 TRY. Never a number.
pub const WALLET_AMOUNT_PATTERN: &str = r"^\d{1,18}$";
/// Most digits of a wallet amount.
pub const WALLET_AMOUNT_MAX_DIGITS: usize = 18;
/// Longest wallet `Idempotency-Key` (the gateway trims it and accepts 1–128 characters).
pub const WALLET_IDEMPOTENCY_KEY_MAX: usize = 128;
/// Body fields that carry a minor-unit amount string.
pub const WALLET_AMOUNT_FIELDS: &[&str] = &["amount"];

const COMPLETE: &[&str] = &["endUserId", "operationId", "integrityHash", "nonce"];
const COMPLETE_OPTIONAL: &[&str] = &["otpCode", "trustedActionToken"];
const IBAN_REQUIRED: &[&str] = &[
    "endUserId",
    "sourceWalletAccountId",
    "beneficiaryName",
    "iban",
    "amount",
    "currency",
];
const IBAN_INITIATE_OPTIONAL: &[&str] = &[
    "bankCode",
    "paymentPurpose",
    "scheduleVersionId",
    "feeQuoteToken",
    "otpDestination",
    "otpChannel",
    "locale",
];

/// Every wallet route the SDK calls: method, path, `Idempotency-Key` rule and
/// the body / query fields the gateway accepts (an unknown body field is a
/// 400). Every route is signed, reads included.
pub const WALLET_ROUTES: &[Route] = &[
    Route::new("ping", "GET", "/api/v1/wallet/ping"),
    // Programs
    Route::new("listMyPrograms", "GET", "/api/v1/wallet/programs/me"),
    Route::new(
        "setCollectionAnchor",
        "PUT",
        "/api/v1/wallet/programs/:programId/collection-anchor",
    )
    .with_body(&[], &["collectionEndUserId", "reason", "expectedVersion"]),
    // End users
    // phone: required for PERSONAL; a BUSINESS end user without it needs
    // externalCustomerId.
    Route::new("createEndUser", "POST", "/api/v1/wallet/end-users")
        .with_key()
        .with_body(
            &["programId", "accountType"],
            &[
                "phone",
                "externalCustomerId",
                "kycRef",
                "kycLevelCache",
                "displayName",
                "corporateAccountId",
                "defaultCurrency",
                // `{email}`: pins the code address of the customer session
                // (requires `externalCustomerId` and `accountType: PERSONAL`).
                "customerContact",
                // The code the customer signed up with; your device reference
                // for referral abuse checks.
                "referralCode",
                "deviceRef",
            ],
        ),
    Route::new("listEndUsers", "GET", "/api/v1/wallet/end-users").with_query(&[
        "programId",
        "accountType",
        "status",
        "corporateAccountId",
        "merchantCategoryState",
        "limit",
        "cursor",
    ]),
    Route::new(
        "getEndUserByExternalId",
        "GET",
        "/api/v1/wallet/end-users/by-external/:externalCustomerId",
    )
    .with_query(&["programId"]),
    Route::new("getEndUser", "GET", "/api/v1/wallet/end-users/:endUserId"),
    Route::new(
        "freezeEndUser",
        "POST",
        "/api/v1/wallet/end-users/:endUserId/freeze",
    )
    .with_key()
    .with_body(&[], &["reason"]),
    Route::new(
        "closeEndUser",
        "POST",
        "/api/v1/wallet/end-users/:endUserId/close",
    )
    .with_key()
    .with_body(&[], &["reason"]),
    Route::new(
        "reopenEndUser",
        "POST",
        "/api/v1/wallet/end-users/:endUserId/reopen",
    )
    .with_key()
    .with_body(&[], &["reason", "externalCustomerId"]),
    Route::new(
        "getBalances",
        "GET",
        "/api/v1/wallet/end-users/:endUserId/balances",
    ),
    Route::new(
        "getKycLevel",
        "GET",
        "/api/v1/wallet/end-users/:endUserId/kyc-level",
    ),
    Route::new(
        "updateKycLevel",
        "PUT",
        "/api/v1/wallet/end-users/:endUserId/kyc-level",
    )
    .with_key()
    .with_body(
        &["kycLevel", "sourceRef"],
        &[
            "externalCustomerId",
            "programId",
            "reason",
            "effectiveAt",
            "expectedCurrentLevel",
        ],
    ),
    Route::new(
        "getLimits",
        "GET",
        "/api/v1/wallet/end-users/:endUserId/limits",
    )
    .with_query(&["operationType", "currency"]),
    Route::new(
        "createWallet",
        "POST",
        "/api/v1/wallet/end-users/:endUserId/wallets",
    )
    .with_key()
    .with_body(&[], &["name", "currencies"]),
    // Wallets and accounts
    Route::new(
        "createWalletAccount",
        "POST",
        "/api/v1/wallet/wallets/:walletId/accounts",
    )
    .with_key()
    .with_body(&["currency"], &[]),
    Route::new("lookupWallet", "POST", "/api/v1/wallet/wallets/lookup")
        .with_body(&[], &["programId", "phone", "walletNo"]),
    // Deposits (bank transfer in)
    Route::new(
        "listDepositInstructions",
        "GET",
        "/api/v1/wallet/end-users/:endUserId/deposit-instructions",
    ),
    Route::new(
        "createDepositInstruction",
        "POST",
        "/api/v1/wallet/end-users/:endUserId/deposit-instructions",
    )
    .with_body(&["walletAccountId"], &["currency"]),
    Route::new(
        "simulateInboundCredit",
        "POST",
        "/api/v1/wallet/bank-integrations/inbound-credits",
    )
    .with_body(
        &["programId", "railId", "amount", "currency", "rawReference"],
        &["senderName", "senderIban", "creditedIban", "receiptNumber"],
    ),
    // Corporate accounts
    Route::new(
        "createCorporateAccount",
        "POST",
        "/api/v1/wallet/corporate-accounts",
    )
    .with_key()
    .with_body(
        &["programId", "code", "name", "ownerEndUserId"],
        &["fundingCurrency"],
    ),
    Route::new(
        "listCorporateAccounts",
        "GET",
        "/api/v1/wallet/corporate-accounts",
    )
    .with_query(&["programId", "status", "limit", "cursor"]),
    Route::new(
        "importCorporateEmployees",
        "POST",
        "/api/v1/wallet/corporate-accounts/:corporateAccountId/employees/import",
    )
    .with_key()
    .with_body(&["rows"], &[]),
    Route::new(
        "offboardCorporateEmployees",
        "POST",
        "/api/v1/wallet/corporate-accounts/:corporateAccountId/employees/offboard",
    )
    .with_key()
    .with_body(&["rows"], &["reason"]),
    // Fees
    // endUserId: fee rules for this customer + a signed feeQuoteToken in the
    // answer. rail, recipientType, merchantEndUserId: context of the fee rules.
    // merchantCode (4 digits), spendRegion, cardEntryMode: card spending
    // (operationType CARD_AUTH) only; the gateway refuses them otherwise.
    Route::new("quoteFees", "POST", "/api/v1/wallet/fees/quote").with_body(
        &["programId", "operationType", "currency", "amount"],
        &[
            "at",
            "endUserId",
            "rail",
            "recipientType",
            "merchantEndUserId",
            "merchantCode",
            "spendRegion",
            "cardEntryMode",
        ],
    ),
    // Wallet-to-wallet transfers
    Route::new("quoteW2W", "POST", "/api/v1/wallet/transfers/w2w/quote").with_body(
        &["endUserId", "sourceWalletAccountId", "amount", "currency"],
        &["destinationWalletNo", "destinationPhone", "paymentPurpose"],
    ),
    Route::new("initiateW2W", "POST", "/api/v1/wallet/transfers/w2w")
        .with_key()
        .with_body(
            &["endUserId", "sourceWalletAccountId", "amount", "currency"],
            &[
                "destinationWalletNo",
                "destinationPhone",
                "paymentPurpose",
                "scheduleVersionId",
                "feeQuoteToken",
                "otpDestination",
                "otpChannel",
                "locale",
            ],
        ),
    Route::new(
        "completeW2W",
        "POST",
        "/api/v1/wallet/transfers/w2w/:operationId/complete",
    )
    .with_key()
    .with_body(COMPLETE, COMPLETE_OPTIONAL),
    // Sends the code again: merchant-API transfers waiting for the code only;
    // no key.
    Route::new(
        "resendW2WOtp",
        "POST",
        "/api/v1/wallet/transfers/w2w/:operationId/otp/resend",
    )
    .with_body(&["endUserId"], &["otpDestination", "locale"]),
    // Cancels a merchant-API transfer that is not completed (FAILED,
    // WALLET_TRANSFER_CANCELLED); no key.
    Route::new(
        "cancelW2W",
        "POST",
        "/api/v1/wallet/transfers/w2w/:operationId/cancel",
    )
    .with_body(&["endUserId"], &[]),
    // Transfers to an IBAN
    Route::new(
        "quoteW2Iban",
        "POST",
        "/api/v1/wallet/transfers/w2iban/quote",
    )
    .with_body(IBAN_REQUIRED, &["bankCode", "paymentPurpose"]),
    Route::new("initiateW2Iban", "POST", "/api/v1/wallet/transfers/w2iban")
        .with_key()
        .with_body(IBAN_REQUIRED, IBAN_INITIATE_OPTIONAL),
    Route::new(
        "completeW2Iban",
        "POST",
        "/api/v1/wallet/transfers/w2iban/:operationId/complete",
    )
    .with_key()
    .with_body(COMPLETE, COMPLETE_OPTIONAL),
    // Withdrawals to the end user's own bank account
    Route::new(
        "quoteBankWithdrawal",
        "POST",
        "/api/v1/wallet/withdrawals/bank/quote",
    )
    .with_body(IBAN_REQUIRED, &["bankCode", "paymentPurpose"]),
    Route::new(
        "initiateBankWithdrawal",
        "POST",
        "/api/v1/wallet/withdrawals/bank",
    )
    .with_key()
    .with_body(IBAN_REQUIRED, IBAN_INITIATE_OPTIONAL),
    Route::new(
        "completeBankWithdrawal",
        "POST",
        "/api/v1/wallet/withdrawals/bank/:operationId/complete",
    )
    .with_key()
    .with_body(COMPLETE, COMPLETE_OPTIONAL),
    Route::new(
        "getWithdrawal",
        "GET",
        "/api/v1/wallet/withdrawals/:operationId",
    ),
    // Operations
    Route::new("listOperations", "GET", "/api/v1/wallet/operations").with_query(&[
        "endUserId",
        "walletAccountId",
        "status",
        "operationType",
        "destinationWalletAccountId",
        "participantWalletAccountId",
        "createdFrom",
        "createdTo",
        "orderRefPrefix",
        "idempotencyKey",
        "limit",
        "cursor",
    ]),
    Route::new(
        "getOperation",
        "GET",
        "/api/v1/wallet/operations/:operationId",
    ),
    Route::new(
        "getOperationReceipt",
        "GET",
        "/api/v1/wallet/operations/:operationId/receipt",
    ),
    // Top-ups. The payment provider requires the buyer and the billing
    // address (`buyer.ip`: the user's browser IP); a missing field is 400
    // `payment.order.field_required` with the paths in `details.fields`.
    Route::new("startCardTopup", "POST", "/api/v1/wallet/topups/card")
        .with_key()
        .with_body(
            &[
                "creditWalletAccountId",
                "amount",
                "currency",
                "buyer",
                "billingAddress",
            ],
            &[
                "fundingMerchantId",
                "savedCardUserKey",
                "savedCardToken",
                "savedConsumerToken",
                "savedPublicCardStorageToken",
                "returnUrl",
                "shippingAddress",
            ],
        ),
    Route::new("getTopup", "GET", "/api/v1/wallet/topups/:operationId"),
    // The gateway DTO marks approverPrincipal optional, but the wallet service
    // refuses the refund without it: it is required in practice.
    Route::new(
        "refundTopup",
        "POST",
        "/api/v1/wallet/topups/:operationId/refund",
    )
    .with_body(&["reason", "requesterPrincipal", "approverPrincipal"], &[]),
    Route::new("agentTopup", "POST", "/api/v1/wallet/agent-topups")
        .with_key()
        .with_body(
            &["agentId", "creditWalletAccountId", "amount", "currency"],
            &[],
        ),
    // Payments to the merchant
    Route::new("requestPayment", "POST", "/api/v1/wallet/payments/buy")
        .with_key()
        .with_body(
            &["amount", "currency", "paymentPurpose", "basketItems"],
            &[
                "buyerWalletNo",
                "buyerPhone",
                "orderRef",
                "cashierRef",
                "otpDestination",
                "otpChannel",
                "locale",
                "orderDescription",
                "couponCode",
                "pointsToUse",
            ],
        ),
    // Platform payment (wallet:payment:platform): no cashierRef, no
    // businessAccountId.
    Route::new(
        "requestPlatformPayment",
        "POST",
        "/api/v1/wallet/payments/platform/buy",
    )
    .with_key()
    .with_body(
        &[
            "amount",
            "currency",
            "paymentPurpose",
            "basketItems",
            "businessExternalCustomerId",
        ],
        &[
            "buyerWalletNo",
            "buyerPhone",
            "buyerExternalCustomerId",
            "orderRef",
            "otpDestination",
            "otpChannel",
            "locale",
            "orderDescription",
            "couponCode",
            "pointsToUse",
        ],
    ),
    // Coupon / points preview at payment: reserves nothing; fees and tax are
    // not part of it.
    Route::new(
        "quotePaymentDiscount",
        "POST",
        "/api/v1/wallet/payments/quote",
    )
    .with_body(
        &["amount", "currency"],
        &["buyerWalletNo", "buyerPhone", "couponCode", "pointsToUse"],
    ),
    Route::new(
        "approvePayment",
        "POST",
        "/api/v1/wallet/payments/:operationId/approve",
    )
    .with_key()
    .with_body(
        &["buyerEndUserId", "integrityHash", "nonce"],
        COMPLETE_OPTIONAL,
    ),
    Route::new("collectByCode", "POST", "/api/v1/wallet/collect")
        .with_key()
        .with_body(
            &["code", "amount", "currency", "basketItems"],
            // No pointsToUse: the customer attaches points to the payment code
            // in the app (400 WALLET_POINTS_NOT_ACCEPTED).
            &[
                "orderRef",
                "paymentPurpose",
                "locale",
                "orderDescription",
                "couponCode",
            ],
        ),
    Route::new("getPayment", "GET", "/api/v1/wallet/payments/:operationId"),
    Route::new(
        "refundPayment",
        "POST",
        "/api/v1/wallet/payments/:operationId/refund",
    )
    .with_key()
    .with_body(&[], &["amount", "currency", "orderRef", "reason", "items"]),
    Route::new(
        "getBusinessCommission",
        "GET",
        "/api/v1/wallet/business-accounts/:businessAccountId/commission",
    ),
    // QR codes
    Route::new("createQr", "POST", "/api/v1/wallet/qr")
        .with_key()
        .with_body(
            &["qrType", "currency"],
            &[
                "targetEndUserId",
                "targetExternalCustomerId",
                "programId",
                "amount",
                "expiresInSeconds",
                "metadata",
                // MERCHANT_DYNAMIC only, where basketItems is required.
                "basketItems",
                "orderDescription",
            ],
        ),
    Route::new("listQr", "GET", "/api/v1/wallet/qr").with_query(&[
        "programId",
        "qrType",
        "status",
        "targetEndUserId",
        "limit",
        "cursor",
    ]),
    Route::new("getQr", "GET", "/api/v1/wallet/qr/:qrId"),
    Route::new("getQrImage", "GET", "/api/v1/wallet/qr/:qrId/image")
        .with_binary()
        .with_query(&["format", "scale"]),
    Route::new("revokeQr", "POST", "/api/v1/wallet/qr/:qrId/revoke"),
    Route::new("parseQr", "POST", "/api/v1/wallet/qr/parse").with_body(&["payload"], &[]),
    // Bulk payouts
    Route::new("createBulkPayout", "POST", "/api/v1/wallet/bulk-payouts")
        .with_key()
        .with_body(
            &["programId", "sourceWalletAccountId", "currency", "items"],
            &["reason"],
        ),
    Route::new("listBulkPayouts", "GET", "/api/v1/wallet/bulk-payouts").with_query(&[
        "programId",
        "status",
        "limit",
    ]),
    Route::new(
        "getBulkPayout",
        "GET",
        "/api/v1/wallet/bulk-payouts/:batchId",
    ),
    Route::new(
        "listBulkPayoutItems",
        "GET",
        "/api/v1/wallet/bulk-payouts/:batchId/items",
    )
    .with_query(&["status", "limit"]),
    Route::new(
        "submitBulkPayout",
        "POST",
        "/api/v1/wallet/bulk-payouts/:batchId/submit",
    ),
    Route::new(
        "approveBulkPayout",
        "POST",
        "/api/v1/wallet/bulk-payouts/:batchId/approve",
    )
    .with_body(&["approve"], &["reason"]),
    Route::new(
        "rejectBulkPayout",
        "POST",
        "/api/v1/wallet/bulk-payouts/:batchId/reject",
    )
    .with_body(&[], &["reason"]),
    Route::new(
        "processBulkPayout",
        "POST",
        "/api/v1/wallet/bulk-payouts/:batchId/process",
    ),
    Route::new(
        "retryFailedBulkPayout",
        "POST",
        "/api/v1/wallet/bulk-payouts/:batchId/retry-failed",
    ),
    // Event rewards (reads and event reports).
    Route::new(
        "listRewardEventTypes",
        "GET",
        "/api/v1/wallet/reward-event-types",
    )
    .with_query(&["programId", "status"]),
    Route::new("submitRewardEvent", "POST", "/api/v1/wallet/reward-events").with_body(
        &[
            "programId",
            "eventTypeCode",
            "eventId",
            "endUserId",
            "occurredAt",
        ],
        &[
            "attributes",
            "triggeringOperationId",
            "deviceRef",
            "attestation",
        ],
    ),
    Route::new(
        "dryRunRewardEvent",
        "POST",
        "/api/v1/wallet/reward-events/dry-run",
    )
    .with_body(
        &[
            "programId",
            "eventTypeCode",
            "eventId",
            "endUserId",
            "occurredAt",
        ],
        &[
            "attributes",
            "triggeringOperationId",
            "deviceRef",
            "attestation",
        ],
    ),
    Route::new(
        "attestRewardEvent",
        "POST",
        "/api/v1/wallet/reward-events/:rewardEventId/attestation",
    )
    .with_body(&["attestation"], &[]),
    Route::new("listRewardEvents", "GET", "/api/v1/wallet/reward-events").with_query(&[
        "programId",
        "endUserId",
        "status",
        "eventTypeCode",
        "limit",
    ]),
    Route::new(
        "getRewardEvent",
        "GET",
        "/api/v1/wallet/reward-events/:rewardEventId",
    ),
    Route::new(
        "cancelRewardEvent",
        "POST",
        "/api/v1/wallet/reward-events/:rewardEventId/cancel",
    )
    .with_body(&[], &["reason"]),
    Route::new("listRewardAwards", "GET", "/api/v1/wallet/reward-awards").with_query(&[
        "campaignId",
        "status",
        "endUserId",
        "beneficiaryRole",
        "limit",
    ]),
    Route::new("listRewardGrants", "GET", "/api/v1/wallet/reward-grants").with_query(&[
        "campaignId",
        "endUserId",
        "status",
        "sourceKind",
        "limit",
    ]),
    Route::new(
        "exportRewardGrants",
        "GET",
        "/api/v1/wallet/reward-grants/export",
    )
    .with_query(&["from", "to", "campaignId", "limit", "cursor"]),
    Route::new(
        "getEarnOpportunities",
        "GET",
        "/api/v1/wallet/end-users/:endUserId/earn-opportunities",
    )
    .with_query(&["programId", "language", "merchantId"])
    .with_required_query(&["programId"]),
    Route::new(
        "listEndUserRewardHistory",
        "GET",
        "/api/v1/wallet/end-users/:endUserId/reward-history",
    )
    .with_query(&["language", "limit", "cursor", "kinds"]),
    // Promo credit, granted from a campaign budget.
    Route::new("grantPromoCredit", "POST", "/api/v1/wallet/promo-credits")
        .with_key()
        .with_body(
            &[
                "programId",
                "campaignId",
                "endUserId",
                "amountMinor",
                "reasonCode",
                "externalRef",
            ],
            &["reasonText"],
        ),
    Route::new("listPromoCredits", "GET", "/api/v1/wallet/promo-credits").with_query(&[
        "campaignId",
        "endUserId",
        "status",
        "limit",
    ]),
    Route::new(
        "reversePromoCredit",
        "POST",
        "/api/v1/wallet/promo-credits/:promoCreditId/reverse",
    )
    .with_body(&[], &["reason"]),
    // Unified reward ledger: every reward type in one stream; types comma-separated.
    Route::new(
        "exportRewardLedger",
        "GET",
        "/api/v1/wallet/reward-ledger/export",
    )
    .with_query(&[
        "from",
        "to",
        "campaignId",
        "endUserId",
        "types",
        "limit",
        "cursor",
    ]),
    // Customer groups (segments): lists, members, bulk add / remove on a manual group.
    Route::new("listSegments", "GET", "/api/v1/wallet/segments").with_query(&["programId"]),
    Route::new(
        "listSegmentMembers",
        "GET",
        "/api/v1/wallet/segments/:segmentId/members",
    )
    .with_query(&["limit", "cursor"]),
    Route::new(
        "addSegmentMembers",
        "POST",
        "/api/v1/wallet/segments/:segmentId/members",
    )
    .with_key()
    .with_body(&["endUserIds", "reason"], &[]),
    Route::new(
        "removeSegmentMembers",
        "POST",
        "/api/v1/wallet/segments/:segmentId/members/remove",
    )
    .with_key()
    .with_body(&["endUserIds", "reason"], &[]),
    // Loyalty: summary (points, expiring points, tier, badges), points ledger, redeem.
    Route::new(
        "getLoyaltySummary",
        "GET",
        "/api/v1/wallet/end-users/:endUserId/loyalty",
    )
    .with_query(&["loyaltyProgramId", "expiringWithinDays"]),
    Route::new(
        "listLoyaltyLedger",
        "GET",
        "/api/v1/wallet/end-users/:endUserId/loyalty/ledger",
    )
    .with_query(&["loyaltyProgramId", "limit", "cursor"]),
    Route::new(
        "redeemLoyaltyPoints",
        "POST",
        "/api/v1/wallet/end-users/:endUserId/loyalty/redeem",
    )
    .with_key()
    .with_body(&["loyaltyProgramId", "walletAccountId", "points"], &[]),
    // Referrals (invite and earn).
    Route::new(
        "getOrCreateReferralCode",
        "POST",
        "/api/v1/wallet/end-users/:endUserId/referral-code",
    ),
    Route::new(
        "setCustomReferralCode",
        "PUT",
        "/api/v1/wallet/end-users/:endUserId/referral-code",
    )
    .with_body(&["referralCode"], &["campaignId"]),
    Route::new(
        "getEndUserReferral",
        "GET",
        "/api/v1/wallet/end-users/:endUserId/referral",
    )
    .with_query(&["language"]),
    Route::new(
        "createReferralInvite",
        "POST",
        "/api/v1/wallet/end-users/:endUserId/referral-invites",
    )
    .with_body(&["phone"], &["sendSms", "language"]),
    Route::new(
        "listReferralInvites",
        "GET",
        "/api/v1/wallet/end-users/:endUserId/referral-invites",
    )
    .with_query(&["limit"]),
    Route::new(
        "validateReferralCode",
        "GET",
        "/api/v1/wallet/referral-codes/:code",
    )
    .with_query(&["programId", "language"])
    .with_required_query(&["programId"]),
    Route::new("attachReferral", "POST", "/api/v1/wallet/referrals/attach").with_body(
        &["refereeEndUserId"],
        &["referralCode", "referrerEndUserId", "deviceRef"],
    ),
    Route::new(
        "getReferralFunnel",
        "GET",
        "/api/v1/wallet/referrals/funnel",
    )
    .with_query(&["programId", "campaignId", "from", "to"]),
    Route::new(
        "listTopReferrers",
        "GET",
        "/api/v1/wallet/referrals/top-referrers",
    )
    .with_query(&["programId", "campaignId", "from", "to", "limit"])
    .with_required_query(&["programId"]),
    Route::new("listReferrals", "GET", "/api/v1/wallet/referrals").with_query(&[
        "programId",
        "campaignId",
        "status",
        "reason",
        "referrerEndUserId",
        "refereeEndUserId",
        "from",
        "to",
        "cursor",
        "limit",
    ]),
    Route::new("getReferral", "GET", "/api/v1/wallet/referrals/:referralId"),
    // Coupons.
    Route::new("redeemCoupon", "POST", "/api/v1/wallet/coupons/redeem")
        .with_key()
        .with_body(
            &["programId", "endUserId"],
            &["couponCode", "qrPayload", "channel", "requestRef"],
        ),
    Route::new(
        "listEndUserCoupons",
        "GET",
        "/api/v1/wallet/end-users/:endUserId/coupons",
    )
    .with_query(&["programId", "language"])
    .with_required_query(&["programId"]),
    Route::new(
        "createCouponCode",
        "POST",
        "/api/v1/wallet/campaigns/:campaignId/coupon-codes",
    )
    .with_body(&["code"], &["maxRedemptions", "validFrom", "validUntil"]),
    Route::new(
        "generateCouponCodes",
        "POST",
        "/api/v1/wallet/campaigns/:campaignId/coupon-codes/generate",
    )
    .with_key()
    .with_body(&["count"], &["length", "prefix", "validFrom", "validUntil"]),
    Route::new(
        "listCouponCodes",
        "GET",
        "/api/v1/wallet/campaigns/:campaignId/coupon-codes",
    )
    .with_query(&["status", "batchId", "beforeId", "limit"]),
    Route::new(
        "setCouponCodeStatus",
        "POST",
        "/api/v1/wallet/coupon-codes/:couponCodeId/status",
    )
    .with_body(&["status"], &[]),
    Route::new(
        "getCouponCodeQr",
        "GET",
        "/api/v1/wallet/coupon-codes/:couponCodeId/qr",
    ),
    Route::new(
        "listCouponRedemptions",
        "GET",
        "/api/v1/wallet/coupon-redemptions",
    )
    .with_query(&["campaignId", "endUserId", "status", "limit"]),
    // Quests.
    Route::new(
        "listEndUserQuests",
        "GET",
        "/api/v1/wallet/end-users/:endUserId/quests",
    )
    .with_query(&["programId", "language"])
    .with_required_query(&["programId"]),
    Route::new("listQuestProgress", "GET", "/api/v1/wallet/quest-progress").with_query(&[
        "campaignId",
        "endUserId",
        "status",
        "limit",
    ]),
    // Leaderboards.
    Route::new(
        "getLeaderboard",
        "GET",
        "/api/v1/wallet/leaderboards/:campaignId",
    )
    .with_query(&["periodId", "endUserId"]),
    Route::new(
        "listLeaderboardPeriods",
        "GET",
        "/api/v1/wallet/campaigns/:campaignId/leaderboard-periods",
    )
    .with_query(&["limit"]),
    Route::new(
        "listLeaderboardStandings",
        "GET",
        "/api/v1/wallet/leaderboard-periods/:periodId/standings",
    )
    .with_query(&["afterRank", "limit"]),
    // Campaigns through the API (permission `wallet:campaign:api`). Approval
    // stays in the panel (four eyes); a business-funded budget is confirmed
    // with the business's one-time code.
    Route::new(
        "listCampaignTemplates",
        "GET",
        "/api/v1/wallet/campaign-templates",
    ),
    Route::new(
        "createCampaignFromTemplate",
        "POST",
        "/api/v1/wallet/campaign-templates/campaigns",
    )
    .with_body(
        &[
            "templateKey",
            "programId",
            "name",
            "asset",
            "rewardQuantity",
        ],
        &[
            "eventTypeCode",
            "minAmountMinor",
            "rewardType",
            "rewardOptions",
            "payerType",
            "payerAccountRef",
            "totalBudgetMinor",
            "startsAt",
            "endsAt",
            "displayMetadata",
            "refereeRewardQuantity",
            "bonusQuantity",
            "tierEveryN",
        ],
    ),
    Route::new("listCampaigns", "GET", "/api/v1/wallet/campaigns").with_query(&[
        "programId",
        "kind",
        "merchantId",
    ]),
    Route::new("createCampaign", "POST", "/api/v1/wallet/campaigns").with_body(
        &["programId", "name", "asset"],
        &[
            "payerType",
            "payerAccountRef",
            "accrualTiming",
            "accrualDelayDays",
            "startsAt",
            "endsAt",
            "stackable",
            "priority",
            "exclusiveGroup",
            "perOperationCapMinor",
            "minTransactionAmountMinor",
            "totalBudgetMinor",
            "perUserCapMinor",
            "displayMetadata",
            "ruleSet",
            "calculatorType",
            "calculatorParams",
            "kind",
            "rewardForm",
            "rewardTransferable",
            "rewardExpiryDays",
            "rewardConfig",
            "rewardLimits",
            "reviewTimeoutHours",
            "reviewTimeoutAction",
            "budgetAlertPercent",
            "paidRewardOnReversal",
            "rewardType",
            "rewardOptions",
            "variants",
            "ownerMerchantId",
        ],
    ),
    Route::new("getCampaign", "GET", "/api/v1/wallet/campaigns/:campaignId"),
    Route::new(
        "copyCampaign",
        "POST",
        "/api/v1/wallet/campaigns/:campaignId/copy",
    )
    .with_body(&[], &["name", "startsAt", "endsAt"]),
    Route::new(
        "createCampaignVersion",
        "POST",
        "/api/v1/wallet/campaigns/:campaignId/versions",
    )
    .with_body(
        &[],
        &[
            "ruleSet",
            "calculatorType",
            "calculatorParams",
            "rewardConfig",
        ],
    ),
    Route::new(
        "updateCampaignVersion",
        "PATCH",
        "/api/v1/wallet/campaign-versions/:versionId",
    )
    .with_body(
        &[],
        &[
            "ruleSet",
            "calculatorType",
            "calculatorParams",
            "rewardConfig",
        ],
    ),
    Route::new(
        "submitCampaignVersion",
        "POST",
        "/api/v1/wallet/campaign-versions/:versionId/submit",
    ),
    Route::new(
        "setCampaignStatus",
        "POST",
        "/api/v1/wallet/campaigns/:campaignId/status",
    )
    .with_body(&["targetStatus"], &[]),
    Route::new(
        "resumeCampaign",
        "POST",
        "/api/v1/wallet/campaigns/:campaignId/resume",
    ),
    Route::new(
        "updateCampaignDisplay",
        "PUT",
        "/api/v1/wallet/campaigns/:campaignId/display",
    )
    .with_body(&["displayMetadata"], &[]),
    Route::new(
        "updateCampaignEngagementSettings",
        "PUT",
        "/api/v1/wallet/campaigns/:campaignId/engagement-settings",
    )
    .with_body(&[], &["rewardType", "rewardOptions", "variants"]),
    Route::new(
        "updateCampaignCouponPaymentSettings",
        "PUT",
        "/api/v1/wallet/campaigns/:campaignId/coupon-payment",
    )
    .with_body(&["usableAtPayment"], &["minPaymentAmountMinor"]),
    Route::new(
        "requestSponsorActivation",
        "POST",
        "/api/v1/wallet/campaign-versions/:versionId/sponsor-activation",
    ),
    Route::new(
        "resendSponsorCode",
        "POST",
        "/api/v1/wallet/sponsor-requests/:requestId/resend",
    ),
    Route::new(
        "confirmSponsorCode",
        "POST",
        "/api/v1/wallet/sponsor-requests/:requestId/confirm",
    )
    .with_body(&["code"], &[]),
    Route::new(
        "cancelSponsorRequest",
        "POST",
        "/api/v1/wallet/sponsor-requests/:requestId/cancel",
    ),
    Route::new(
        "getSponsorBudget",
        "GET",
        "/api/v1/wallet/campaigns/:campaignId/sponsor-budget",
    ),
    Route::new(
        "increaseSponsorBudget",
        "POST",
        "/api/v1/wallet/campaigns/:campaignId/sponsor-budget/increase",
    )
    .with_body(&["newTotalBudgetMinor"], &[]),
    Route::new(
        "decreaseSponsorBudget",
        "POST",
        "/api/v1/wallet/campaigns/:campaignId/sponsor-budget/decrease",
    )
    .with_body(&["newTotalBudgetMinor"], &[]),
    Route::new(
        "getCampaignEngagementReport",
        "GET",
        "/api/v1/wallet/campaigns/:campaignId/engagement-report",
    )
    .with_query(&["from", "to"]),
    // Budget change of a live campaign you fund yourself (not
    // business-funded); another person approves it in the panel.
    Route::new(
        "requestCampaignBudgetChange",
        "POST",
        "/api/v1/wallet/campaigns/:campaignId/budget-changes",
    )
    .with_body(&["newBudgetMinor", "reason"], &[]),
    Route::new(
        "listCampaignBudgetChanges",
        "GET",
        "/api/v1/wallet/campaigns/:campaignId/budget-changes",
    )
    .with_query(&["status", "limit"]),
    // Campaign announcement: sent once when the campaign first goes live;
    // changeable only before that.
    Route::new(
        "getCampaignAnnouncement",
        "GET",
        "/api/v1/wallet/campaigns/:campaignId/announcement",
    ),
    Route::new(
        "setCampaignAnnouncement",
        "PUT",
        "/api/v1/wallet/campaigns/:campaignId/announcement",
    )
    .with_body(
        &["channels", "audience", "title", "body"],
        &["segmentId", "sendAt"],
    ),
    Route::new(
        "removeCampaignAnnouncement",
        "DELETE",
        "/api/v1/wallet/campaigns/:campaignId/announcement",
    ),
    Route::new(
        "previewCampaignAnnouncement",
        "POST",
        "/api/v1/wallet/campaigns/:campaignId/announcement/preview",
    )
    .with_body(
        &["channels", "audience", "title", "body"],
        &["segmentId", "sendAt"],
    ),
    // Top-up by open banking / request-to-pay / shopping loan (method); the
    // loan steps follow the operation the method top-up returned.
    Route::new("startMethodTopup", "POST", "/api/v1/wallet/topups/method")
        .with_key()
        .with_body(
            &["method", "creditWalletAccountId", "amount", "currency"],
            &[
                "returnUrl",
                "bankCode",
                "iban",
                "accountHolderName",
                "buyer",
                "billingAddress",
                "shippingAddress",
            ],
        ),
    Route::new(
        "startLoanTopupVerification",
        "POST",
        "/api/v1/wallet/topups/:operationId/loan/verification",
    )
    .with_body(&["identityNumber", "birthDate", "phone"], &[]),
    Route::new(
        "getLoanTopupOffers",
        "POST",
        "/api/v1/wallet/topups/:operationId/loan/offers",
    )
    .with_body(&["verificationId", "code"], &[]),
    Route::new(
        "startLoanTopupOffer",
        "POST",
        "/api/v1/wallet/topups/:operationId/loan/start",
    )
    .with_key()
    .with_body(&["offerId"], &[]),
    // Merchant-vouched customer session (permission
    // `wallet:customer-session:create`). No end-user id, identity id, tenant,
    // channel or shop name in the body. `password`: required when the customer
    // is ACTIVE; `newPassword`: required on first activation.
    Route::new(
        "startCustomerSession",
        "POST",
        "/api/v1/wallet/customer-sessions",
    )
    .with_key()
    .with_body(
        &[
            "programId",
            "externalCustomerId",
            "clientInstanceId",
            "clientLabel",
            "locale",
        ],
        &["password"],
    ),
    Route::new(
        "resendCustomerSession",
        "POST",
        "/api/v1/wallet/customer-sessions/resend",
    )
    .with_optional_key()
    .with_body(
        &[
            "programId",
            "externalCustomerId",
            "clientInstanceId",
            "challengeId",
        ],
        &["locale"],
    ),
    Route::new(
        "completeCustomerSession",
        "POST",
        "/api/v1/wallet/customer-sessions/complete",
    )
    .with_optional_key()
    .with_body(
        &[
            "programId",
            "externalCustomerId",
            "clientInstanceId",
            "challengeId",
            "code",
        ],
        &["newPassword", "locale"],
    ),
    Route::new(
        "refreshCustomerSession",
        "POST",
        "/api/v1/wallet/customer-sessions/refresh",
    )
    .with_body(&["refreshToken"], &[]),
    Route::new(
        "revokeCustomerSession",
        "DELETE",
        "/api/v1/wallet/customer-sessions",
    )
    .with_query(&[
        "programId",
        "externalCustomerId",
        "clientInstanceId",
        "reason",
    ])
    .with_required_query(&["programId", "externalCustomerId", "clientInstanceId"]),
];

/// Fields of the nested rows / items the gateway validates element by
/// element: `(route, list field, element fields)`.
pub const WALLET_NESTED_FIELDS: &[(&str, &str, NestedFields)] = &[
    (
        "importCorporateEmployees",
        "rows",
        NestedFields::new(&["phone"], &["displayName", "externalCustomerId", "kycRef"]),
    ),
    (
        "offboardCorporateEmployees",
        "rows",
        NestedFields::new(&[], &["endUserId", "externalCustomerId"]),
    ),
    (
        "createBulkPayout",
        "items",
        NestedFields::new(&["targetType", "targetRef", "amount"], &["beneficiaryName"]),
    ),
];

/// One route of [`WALLET_ROUTES`] by name.
pub fn wallet_route(name: &str) -> Option<&'static Route> {
    WALLET_ROUTES.iter().find(|route| route.name == name)
}
