//! Bank accounts, POS accounts, transfers and currency exchange
//! (`/api/v1/bank-connect`): value sets, provider and capability status
//! values, error codes, filters and the transfer route table.

use crate::route_table::Route;

/// Status of a bank connection. Data is read only while a connection is
/// `ACTIVE` or `DEGRADED` (`DEGRADED`: the last reads from the bank failed,
/// so the data may be older; see the account's `freshness`).
pub mod bank_connection_status {
    /// Documents are awaited.
    pub const PENDING_DOCUMENTS: &str = "PENDING_DOCUMENTS";
    /// Under review.
    pub const UNDER_REVIEW: &str = "UNDER_REVIEW";
    /// Being set up.
    pub const PENDING_SETUP: &str = "PENDING_SETUP";
    /// Active.
    pub const ACTIVE: &str = "ACTIVE";
    /// The last reads failed; data may be older.
    pub const DEGRADED: &str = "DEGRADED";
    /// Suspended.
    pub const SUSPENDED: &str = "SUSPENDED";
    /// Disconnected.
    pub const DISCONNECTED: &str = "DISCONNECTED";
    /// Every status.
    pub const ALL: &[&str] = &[
        PENDING_DOCUMENTS,
        UNDER_REVIEW,
        PENDING_SETUP,
        ACTIVE,
        DEGRADED,
        SUSPENDED,
        DISCONNECTED,
    ];
}

/// Status of a connected account.
pub mod bank_account_status {
    /// Active.
    pub const ACTIVE: &str = "ACTIVE";
    /// Inactive.
    pub const INACTIVE: &str = "INACTIVE";
    /// Every status.
    pub const ALL: &[&str] = &[ACTIVE, INACTIVE];
}

/// Money in (`CREDIT`) or out (`DEBIT`). `amountMinor` is always positive.
pub mod bank_transaction_direction {
    /// Money in.
    pub const CREDIT: &str = "CREDIT";
    /// Money out.
    pub const DEBIT: &str = "DEBIT";
    /// Every direction.
    pub const ALL: &[&str] = &[CREDIT, DEBIT];
}

/// Lunixi's bank-independent transaction type (`canonicalType`).
pub mod bank_transaction_type {
    pub const TRANSFER_IN: &str = "TRANSFER_IN";
    pub const TRANSFER_OUT: &str = "TRANSFER_OUT";
    pub const INTERNAL_IN: &str = "INTERNAL_IN";
    pub const INTERNAL_OUT: &str = "INTERNAL_OUT";
    pub const POS_SETTLEMENT: &str = "POS_SETTLEMENT";
    pub const POS_SETTLEMENT_REFUND: &str = "POS_SETTLEMENT_REFUND";
    pub const FEE: &str = "FEE";
    pub const TAX: &str = "TAX";
    pub const CASH_IN: &str = "CASH_IN";
    pub const CASH_OUT: &str = "CASH_OUT";
    pub const CARD: &str = "CARD";
    pub const LOAN: &str = "LOAN";
    pub const FX: &str = "FX";
    pub const INTEREST: &str = "INTEREST";
    pub const OTHER: &str = "OTHER";
    /// Every type.
    pub const ALL: &[&str] = &[
        TRANSFER_IN,
        TRANSFER_OUT,
        INTERNAL_IN,
        INTERNAL_OUT,
        POS_SETTLEMENT,
        POS_SETTLEMENT_REFUND,
        FEE,
        TAX,
        CASH_IN,
        CASH_OUT,
        CARD,
        LOAN,
        FX,
        INTEREST,
        OTHER,
    ];
}

/// Whether a bank can be connected (connections are started in the Lunixi dashboard).
pub mod bank_availability {
    /// The bank can be connected.
    pub const AVAILABLE: &str = "AVAILABLE";
    /// Not yet.
    pub const COMING_SOON: &str = "COMING_SOON";
    /// Every value.
    pub const ALL: &[&str] = &[AVAILABLE, COMING_SOON];
}

/// What a bank or a connection offers (`capabilities`). `OUTGOING_TRANSFER`
/// and `FX_EXCHANGE` open `bank_connect().transfers()` and `fx()`;
/// `POS_ACQUIRING` opens `bank_connect().pos_accounts()`. A bank's
/// `capabilities` are those of its recommended provider; a connection's
/// `capabilities` list only the `ENABLED` ones (see `capabilityStatus` and
/// [`bank_capability_status`](crate::bank_capability_status)). Every
/// capability except `ACCOUNT_LIST` can be turned off in the Lunixi
/// dashboard.
pub mod bank_capability {
    pub const ACCOUNT_LIST: &str = "ACCOUNT_LIST";
    pub const BALANCE: &str = "BALANCE";
    pub const TRANSACTIONS: &str = "TRANSACTIONS";
    pub const OUTGOING_TRANSFER: &str = "OUTGOING_TRANSFER";
    pub const FX_EXCHANGE: &str = "FX_EXCHANGE";
    /// The bank's merchant (POS) records are read
    /// (`bank_connect().pos_accounts()`).
    pub const POS_ACQUIRING: &str = "POS_ACQUIRING";
    /// Every capability.
    pub const ALL: &[&str] = &[
        ACCOUNT_LIST,
        BALANCE,
        TRANSACTIONS,
        OUTGOING_TRANSFER,
        FX_EXCHANGE,
        POS_ACQUIRING,
    ];
}

/// Kind of a provider in a bank's `providers` (`list_banks`). Absent when
/// unknown; keep an unlisted value as it is.
pub mod bank_provider_kind {
    /// The bank's own channel.
    pub const BANK_DIRECT: &str = "BANK_DIRECT";
    /// A channel that serves several banks.
    pub const AGGREGATOR: &str = "AGGREGATOR";
    /// Test environment.
    pub const SIMULATOR: &str = "SIMULATOR";
    /// Every kind.
    pub const ALL: &[&str] = &[BANK_DIRECT, AGGREGATOR, SIMULATOR];
}

/// How a provider is set up (`providers[].onboardingMode`). Absent when
/// unknown; keep an unlisted value as it is.
pub mod bank_onboarding_mode {
    /// The bank's own application process.
    pub const MANUAL: &str = "MANUAL";
    /// Set up through the provider's API.
    pub const API: &str = "API";
    /// Every mode.
    pub const ALL: &[&str] = &[MANUAL, API];
}

/// Status of one capability of a connection (`capabilityStatus[].status` of
/// `list_connections` and `get_connection`). Keep an unlisted value as it
/// is.
pub mod bank_capability_status {
    /// In use (listed in `capabilities`).
    pub const ENABLED: &str = "ENABLED";
    /// Turned off in the Lunixi dashboard.
    pub const DISABLED: &str = "DISABLED";
    /// The connection's credentials or signing certificate do not cover it
    /// yet.
    pub const SETUP_REQUIRED: &str = "SETUP_REQUIRED";
    /// The bank refused this service.
    pub const BANK_DENIED: &str = "BANK_DENIED";
    /// The connection's provider does not offer it.
    pub const UNAVAILABLE: &str = "UNAVAILABLE";
    /// Every status.
    pub const ALL: &[&str] = &[ENABLED, DISABLED, SETUP_REQUIRED, BANK_DENIED, UNAVAILABLE];
}

/// Why a capability is not `ENABLED` (`capabilityStatus[].reason`; absent
/// on `ENABLED`). Keep an unlisted value as it is.
pub mod bank_capability_status_reason {
    /// `DISABLED`: you turned it off.
    pub const MERCHANT_DISABLED: &str = "merchant_disabled";
    /// `SETUP_REQUIRED`: credential fields are missing.
    pub const CREDENTIAL_FIELDS: &str = "credential_fields";
    /// `SETUP_REQUIRED`: the signing certificate is not active.
    pub const SIGNING_CERTIFICATE: &str = "signing_certificate";
    /// `BANK_DENIED`: the bank refused the service.
    pub const PROVIDER_DENIED: &str = "provider_denied";
    /// `UNAVAILABLE`: the provider does not offer it.
    pub const NOT_SUPPORTED_BY_PROVIDER: &str = "not_supported_by_provider";
    /// Every reason.
    pub const ALL: &[&str] = &[
        MERCHANT_DISABLED,
        CREDENTIAL_FIELDS,
        SIGNING_CERTIFICATE,
        PROVIDER_DENIED,
        NOT_SUPPORTED_BY_PROVIDER,
    ];
}

/// Codes of a connection's `statusReasonCode` (an open set of short codes).
pub mod bank_connection_status_reason {
    /// The connection was `DISCONNECTED` because its provider was changed;
    /// the new connection is announced by
    /// [`bank_connection_events::PROVIDER_CHANGED`](crate::bank_connection_events::PROVIDER_CHANGED).
    pub const PROVIDER_MIGRATED: &str = "provider_migrated";
}

/// How an account of the previous connection was matched to the new one
/// (`accountLinks[].matchedBy` of `bank_connection.provider_changed`).
pub mod bank_account_link_matched_by {
    /// Same IBAN.
    pub const IBAN: &str = "IBAN";
    /// Same account number.
    pub const ACCOUNT_NUMBER: &str = "ACCOUNT_NUMBER";
    /// Every value.
    pub const ALL: &[&str] = &[IBAN, ACCOUNT_NUMBER];
}

/// Error codes of the bank-connect endpoints (`Error::Api` `code`).
pub mod bank_connect_error_code {
    /// 409: the capability is turned off on this connection (transfer and
    /// exchange endpoints); `details.capability` names it. It is turned on
    /// in the Lunixi dashboard.
    pub const CAPABILITY_DISABLED: &str = "bank_connect.capability.disabled";
    /// 409: the capability is in use by a bank transfer collection on the
    /// connection's accounts (`details.accountIds`).
    pub const CAPABILITY_IN_USE_BY_COLLECTION: &str =
        "bank_connect.capability.in_use_by_collection";
    /// 409: the connection's provider is no longer available for this bank;
    /// change the provider in the Lunixi dashboard.
    pub const CONNECTION_PROVIDER_NOT_AVAILABLE: &str =
        "bank_connect.connection.provider_not_available";
    /// Every code.
    pub const ALL: &[&str] = &[
        CAPABILITY_DISABLED,
        CAPABILITY_IN_USE_BY_COLLECTION,
        CONNECTION_PROVIDER_NOT_AVAILABLE,
    ];
}

/// `syncStatus` of `request_sync`: `QUEUED` (now or already waiting) or
/// `SCHEDULED` (at `scheduledAt`).
pub mod bank_sync_status {
    pub const QUEUED: &str = "QUEUED";
    pub const SCHEDULED: &str = "SCHEDULED";
    /// Every status.
    pub const ALL: &[&str] = &[QUEUED, SCHEDULED];
}

/// Bank-account webhook event types (same signed envelope as every Lunixi
/// webhook).
pub mod bank_connect_events {
    /// A new transaction (CREDIT or DEBIT) was read from a connected account.
    /// Sent once per transaction seen by a regular read after the connection
    /// became active; the event id is the same on every redelivery.
    pub const TRANSACTION_RECEIVED: &str = "bank_account.transaction.received";
}
/// Subscription pattern of every bank-account event.
pub const BANK_CONNECT_EVENT_PATTERN: &str = "bank_account.*";
/// Every bank-account event type.
pub const BANK_CONNECT_EVENT_TYPES: &[&str] = &[bank_connect_events::TRANSACTION_RECEIVED];

/// Status of an outgoing transfer. `PENDING_OTP` only for dashboard
/// transfers; `COMPLETED` can still become `RETURNED`; `FAILED`,
/// `RETURNED` and `CANCELED` are final.
pub mod bank_transfer_status {
    pub const PENDING_OTP: &str = "PENDING_OTP";
    pub const SUBMITTED: &str = "SUBMITTED";
    pub const PROCESSING: &str = "PROCESSING";
    pub const COMPLETED: &str = "COMPLETED";
    pub const FAILED: &str = "FAILED";
    pub const RETURNED: &str = "RETURNED";
    pub const CANCELED: &str = "CANCELED";
    /// Every status.
    pub const ALL: &[&str] = &[
        PENDING_OTP,
        SUBMITTED,
        PROCESSING,
        COMPLETED,
        FAILED,
        RETURNED,
        CANCELED,
    ];
}

/// The rail the bank chose: own accounts, same bank, FAST, EFT; `UNKNOWN` until it says.
pub mod bank_transfer_rail {
    pub const INTERNAL: &str = "INTERNAL";
    pub const INTRABANK: &str = "INTRABANK";
    pub const FAST: &str = "FAST";
    pub const EFT: &str = "EFT";
    pub const UNKNOWN: &str = "UNKNOWN";
    /// Every rail.
    pub const ALL: &[&str] = &[INTERNAL, INTRABANK, FAST, EFT, UNKNOWN];
}

/// When a previewed transfer arrives (`transfers().preview`): `INSTANT`
/// (own account, same bank, FAST) or `BANK_HOURS` (EFT).
pub mod bank_transfer_arrival {
    pub const INSTANT: &str = "INSTANT";
    pub const BANK_HOURS: &str = "BANK_HOURS";
    pub const UNKNOWN: &str = "UNKNOWN";
    /// Every value.
    pub const ALL: &[&str] = &[INSTANT, BANK_HOURS, UNKNOWN];
}

/// The receiving bank's FAST status in a route preview; `UNKNOWN` means EFT
/// is used (safe default).
pub mod bank_fast_status {
    pub const ACTIVE: &str = "ACTIVE";
    pub const NOT_PARTICIPANT: &str = "NOT_PARTICIPANT";
    pub const OUT_OF_SERVICE: &str = "OUT_OF_SERVICE";
    pub const UNKNOWN: &str = "UNKNOWN";
    /// Every status.
    pub const ALL: &[&str] = &[ACTIVE, NOT_PARTICIPANT, OUT_OF_SERVICE, UNKNOWN];
}

/// Machine codes in the `notes` of `transfers().preview`; they explain why a
/// route was chosen. Treat an unlisted code as informational.
pub mod bank_transfer_preview_note {
    pub const OWN_ACCOUNT_INTERNAL: &str = "own_account_internal";
    pub const OWN_ACCOUNT_OTHER_CONNECTION: &str = "own_account_other_connection";
    pub const OWN_ACCOUNT_CURRENCY_MISMATCH: &str = "own_account_currency_mismatch";
    pub const FAST_LIMIT_EXCEEDED: &str = "fast_limit_exceeded";
    pub const FAST_RECEIVER_NOT_PARTICIPANT: &str = "fast_receiver_not_participant";
    pub const FAST_RECEIVER_OUT_OF_SERVICE: &str = "fast_receiver_out_of_service";
    pub const FAST_PARTICIPANTS_UNKNOWN: &str = "fast_participants_unknown";
    pub const FAST_SENDER_IDENTITY_MISSING: &str = "fast_sender_identity_missing";
    pub const EFT_LARGE_AMOUNT_DESCRIPTION_REQUIRED: &str = "eft_large_amount_description_required";
    /// Every code.
    pub const ALL: &[&str] = &[
        OWN_ACCOUNT_INTERNAL,
        OWN_ACCOUNT_OTHER_CONNECTION,
        OWN_ACCOUNT_CURRENCY_MISMATCH,
        FAST_LIMIT_EXCEEDED,
        FAST_RECEIVER_NOT_PARTICIPANT,
        FAST_RECEIVER_OUT_OF_SERVICE,
        FAST_PARTICIPANTS_UNKNOWN,
        FAST_SENDER_IDENTITY_MISSING,
        EFT_LARGE_AMOUNT_DESCRIPTION_REQUIRED,
    ];
}

/// Where a transfer or exchange order was started.
pub mod bank_transfer_initiated_via {
    pub const PANEL: &str = "PANEL";
    pub const API: &str = "API";
    /// Every value.
    pub const ALL: &[&str] = &[PANEL, API];
}

/// Status of a currency exchange order (created `SUBMITTED`).
pub mod bank_fx_order_status {
    pub const SUBMITTED: &str = "SUBMITTED";
    pub const COMPLETED: &str = "COMPLETED";
    pub const FAILED: &str = "FAILED";
    /// Every status.
    pub const ALL: &[&str] = &[SUBMITTED, COMPLETED, FAILED];
}

/// Which amount of a quote you fixed: `SOURCE` (sell) or `TARGET` (buy).
pub mod bank_fx_requested_side {
    pub const SOURCE: &str = "SOURCE";
    pub const TARGET: &str = "TARGET";
    /// Every side.
    pub const ALL: &[&str] = &[SOURCE, TARGET];
}

/// Bank Connect transfer webhook event types (`bank_transfer.*`; distinct
/// from the payment events in
/// [`payment_bank_transfer_events`](crate::payment_bank_transfer_events)).
/// One event per transfer and type; the event id is the same on every
/// redelivery.
pub mod bank_transfer_events {
    /// A transfer was created (API: `SUBMITTED`; dashboard: `PENDING_OTP`).
    pub const CREATED: &str = "bank_transfer.created";
    /// The bank completed the transfer.
    pub const COMPLETED: &str = "bank_transfer.completed";
    /// The transfer failed; `failureCode` says why.
    pub const FAILED: &str = "bank_transfer.failed";
    /// The receiving bank sent a completed transfer back.
    pub const RETURNED: &str = "bank_transfer.returned";
}
/// Subscription pattern of every transfer event.
pub const BANK_TRANSFER_EVENT_PATTERN: &str = "bank_transfer.*";
/// Every transfer event type.
pub const BANK_TRANSFER_EVENT_TYPES: &[&str] = &[
    bank_transfer_events::CREATED,
    bank_transfer_events::COMPLETED,
    bank_transfer_events::FAILED,
    bank_transfer_events::RETURNED,
];

/// Type of a POS transaction in the bank's records; the amount is positive,
/// the direction comes from the type.
pub mod bank_pos_transaction_type {
    pub const SALE: &str = "SALE";
    pub const INSTALLMENT_SALE: &str = "INSTALLMENT_SALE";
    pub const REFUND: &str = "REFUND";
    pub const VOID: &str = "VOID";
    pub const PREAUTH_CLOSE: &str = "PREAUTH_CLOSE";
    pub const BONUS_SALE: &str = "BONUS_SALE";
    pub const OTHER: &str = "OTHER";
    /// Every type.
    pub const ALL: &[&str] = &[
        SALE,
        INSTALLMENT_SALE,
        REFUND,
        VOID,
        PREAUTH_CLOSE,
        BONUS_SALE,
        OTHER,
    ];
}

/// Channel of a POS transaction: `CARD_PRESENT`, `ECOMMERCE`, `MOTO` (mail or
/// telephone order) or `UNKNOWN`.
pub mod bank_pos_channel {
    pub const CARD_PRESENT: &str = "CARD_PRESENT";
    pub const ECOMMERCE: &str = "ECOMMERCE";
    pub const MOTO: &str = "MOTO";
    pub const UNKNOWN: &str = "UNKNOWN";
    /// Every channel.
    pub const ALL: &[&str] = &[CARD_PRESENT, ECOMMERCE, MOTO, UNKNOWN];
}

/// Source of a POS transaction row. `DAILY`: intraday (provisional).
/// `END_OF_DAY`: the bank's final record. `FORWARD`: the forward value date
/// list.
pub mod bank_pos_transaction_source {
    pub const DAILY: &str = "DAILY";
    pub const END_OF_DAY: &str = "END_OF_DAY";
    pub const FORWARD: &str = "FORWARD";
    /// Every source.
    pub const ALL: &[&str] = &[DAILY, END_OF_DAY, FORWARD];
}

/// Status of a POS account or terminal. `MISSING`: not in the bank's latest
/// list; the record is kept.
pub mod bank_pos_record_status {
    pub const ACTIVE: &str = "ACTIVE";
    pub const MISSING: &str = "MISSING";
    /// Every status.
    pub const ALL: &[&str] = &[ACTIVE, MISSING];
}

/// End-of-day read status of one POS account day (`get_day_summary`).
pub mod bank_pos_day_status {
    pub const PENDING: &str = "PENDING";
    pub const COMPLETE: &str = "COMPLETE";
    pub const FAILED: &str = "FAILED";
    /// Every status.
    pub const ALL: &[&str] = &[PENDING, COMPLETE, FAILED];
}

/// POS account webhook event types (product `BANK_CONNECT`, same signed
/// envelope as every Lunixi webhook).
pub mod bank_pos_events {
    /// A POS account's day closed: the bank's end of day was read for the
    /// first time (once per account and day, usually after 01:30 the next
    /// day). Read the data with
    /// [`BankPosDayClosed`](crate::BankPosDayClosed).
    pub const DAY_CLOSED: &str = "bank_pos.day_closed";
}
/// Subscription pattern of every POS account event.
pub const BANK_POS_EVENT_PATTERN: &str = "bank_pos.*";
/// Every POS account event type.
pub const BANK_POS_EVENT_TYPES: &[&str] = &[bank_pos_events::DAY_CLOSED];

/// Bank connection webhook event types (product `BANK_CONNECT`, same signed
/// envelope as every Lunixi webhook).
pub mod bank_connection_events {
    /// The provider of one of your bank connections was changed (in the
    /// Lunixi dashboard). The previous connection becomes `DISCONNECTED`
    /// (`statusReasonCode` `provider_migrated`) and a new connection takes
    /// its place; `accountLinks` pairs each previous account with its new
    /// account. Sent once per change; the event id is the same on every
    /// redelivery. Read the data with
    /// [`BankConnectionProviderChanged`](crate::BankConnectionProviderChanged).
    pub const PROVIDER_CHANGED: &str = "bank_connection.provider_changed";
}
/// Subscription pattern of every bank connection event.
pub const BANK_CONNECTION_EVENT_PATTERN: &str = "bank_connection.*";
/// Every bank connection event type.
pub const BANK_CONNECTION_EVENT_TYPES: &[&str] = &[bank_connection_events::PROVIDER_CHANGED];

/// Query fields each POS account list accepts.
pub const BANK_POS_FILTERS: &[(&str, &[&str])] = &[
    ("listPosAccounts", &["limit", "cursor", "connectionId"]),
    ("listPosTerminals", &["limit", "cursor"]),
    (
        "listPosTransactions",
        &[
            "limit",
            "cursor",
            "terminalId",
            "from",
            "to",
            "type",
            "cardBrand",
            "minAmountMinor",
            "maxAmountMinor",
            "provisional",
        ],
    ),
    (
        "listPosStatement",
        &["limit", "cursor", "terminalId", "from", "to"],
    ),
];
/// Widest `from` … `to` window of one POS transaction request, in days.
pub const BANK_POS_TRANSACTION_RANGE_MAX_DAYS: i64 = 92;
/// `cardBrand` filter of POS transactions (VISA, MASTERCARD, TROY, AMEX; the
/// gateway accepts 1–16 letters).
pub const BANK_POS_CARD_BRAND_PATTERN: &str = r"^[A-Za-z]{1,16}$";

/// The filters of one POS account list (`BANK_POS_FILTERS`).
pub fn bank_pos_filters(route: &str) -> Option<&'static [&'static str]> {
    BANK_POS_FILTERS
        .iter()
        .find(|(name, _)| *name == route)
        .map(|(_, filters)| *filters)
}

/// Transfer, exchange and saved recipient routes: method, path, body
/// fields, query fields and the `Idempotency-Key` rule. Every route is
/// signed and needs `bank-connect:transfer` plus a key with an IP allowlist.
pub const BANK_TRANSFER_ROUTES: &[Route] = &[
    Route::new(
        "listTransferPurposes",
        "GET",
        "/api/v1/bank-connect/transfer-purposes",
    )
    .with_query(&["connectionId"]),
    Route::new(
        "previewTransfer",
        "POST",
        "/api/v1/bank-connect/transfers/preview",
    )
    .with_body(
        &["accountId", "amountMinor"],
        &[
            "receiverIban",
            "recipientId",
            "receiverAccountId",
            "currency",
        ],
    ),
    Route::new("createTransfer", "POST", "/api/v1/bank-connect/transfers")
        .with_key()
        .with_body(
            &["accountId", "amountMinor"],
            &[
                "receiverIban",
                "recipientId",
                "receiverAccountId",
                "receiverName",
                "currency",
                "paymentPurpose",
                "description",
                "saveRecipient",
            ],
        ),
    Route::new("listTransfers", "GET", "/api/v1/bank-connect/transfers").with_query(&[
        "limit",
        "cursor",
        "accountId",
        "status",
        "createdFrom",
        "createdTo",
    ]),
    Route::new(
        "getTransfer",
        "GET",
        "/api/v1/bank-connect/transfers/:transferId",
    ),
    Route::new("listFxRates", "GET", "/api/v1/bank-connect/fx/rates").with_query(&["connectionId"]),
    Route::new("createFxQuote", "POST", "/api/v1/bank-connect/fx/quotes").with_body(
        &["sourceAccountId", "targetAccountId"],
        &["sourceAmountMinor", "targetAmountMinor"],
    ),
    Route::new("createFxOrder", "POST", "/api/v1/bank-connect/fx/orders")
        .with_key()
        .with_body(&["quoteId"], &["description"]),
    Route::new("listFxOrders", "GET", "/api/v1/bank-connect/fx/orders")
        .with_query(&["limit", "cursor", "status"]),
    Route::new(
        "getFxOrder",
        "GET",
        "/api/v1/bank-connect/fx/orders/:orderId",
    ),
    Route::new(
        "listTransferRecipients",
        "GET",
        "/api/v1/bank-connect/transfer-recipients",
    )
    .with_query(&["limit", "cursor", "q"]),
    Route::new(
        "createTransferRecipient",
        "POST",
        "/api/v1/bank-connect/transfer-recipients",
    )
    .with_body(&["iban", "name"], &["nickname"]),
    Route::new(
        "updateTransferRecipient",
        "PATCH",
        "/api/v1/bank-connect/transfer-recipients/:recipientId",
    )
    .with_body(&[], &["name", "nickname"]),
    Route::new(
        "deleteTransferRecipient",
        "DELETE",
        "/api/v1/bank-connect/transfer-recipients/:recipientId",
    ),
];

/// The receiver of a transfer or a preview: exactly one of these fields.
pub const BANK_TRANSFER_RECEIVER_FIELDS: &[&str] =
    &["receiverIban", "recipientId", "receiverAccountId"];
/// Longest saved recipient `nickname` (characters).
pub const BANK_TRANSFER_RECIPIENT_NICKNAME_MAX: usize = 64;
/// Longest `q` of `transfer_recipients().list` (characters).
pub const BANK_TRANSFER_RECIPIENT_SEARCH_MAX: usize = 64;

/// `Idempotency-Key` of transfers and exchange orders: 8–200 printable ASCII characters.
pub const BANK_TRANSFER_IDEMPOTENCY_KEY_PATTERN: &str = r"^[\x21-\x7E]{8,200}$";
/// `paymentPurpose`: a code from `list_purposes`.
pub const BANK_TRANSFER_PAYMENT_PURPOSE_PATTERN: &str = r"^[A-Za-z0-9_]{1,64}$";
/// Longest `description` of a transfer or an exchange order (characters).
pub const BANK_TRANSFER_DESCRIPTION_MAX: usize = 140;
/// Shortest `receiverName` (characters).
pub const BANK_TRANSFER_RECEIVER_NAME_MIN: usize = 2;
/// Longest `receiverName` (characters).
pub const BANK_TRANSFER_RECEIVER_NAME_MAX: usize = 140;
/// Longest `receiverIban` (spaces included); the service checks the TR IBAN.
pub const BANK_TRANSFER_IBAN_MAX: usize = 42;

/// Query filters each bank-account read accepts (the gateway rejects any
/// other with 400).
pub const BANK_CONNECT_FILTERS: &[(&str, &[&str])] = &[
    ("listBanks", &["limit", "cursor"]),
    ("listConnections", &["limit", "cursor", "status", "bankId"]),
    (
        "listAccounts",
        &[
            "limit",
            "cursor",
            "connectionId",
            "bankId",
            "currency",
            "status",
        ],
    ),
    (
        "listBalances",
        &["limit", "cursor", "accountId", "currency"],
    ),
    (
        "listTransactions",
        &[
            "limit",
            "cursor",
            "accountId",
            "bookedFrom",
            "bookedTo",
            "direction",
            "minAmountMinor",
            "maxAmountMinor",
            "canonicalType",
        ],
    ),
];

/// Largest page (`limit` 1–100; the gateway's default is 25).
pub const BANK_CONNECT_MAX_LIMIT: i64 = 100;
/// Most account ids one `accountId` filter may carry.
pub const BANK_CONNECT_MAX_ACCOUNT_FILTER: usize = 100;
/// Widest `bookedFrom` … `bookedTo` window of one transaction request, in days.
pub const BANK_CONNECT_BOOKED_RANGE_MAX_DAYS: i64 = 92;

/// The filters of one bank-account read (`BANK_CONNECT_FILTERS`).
pub fn bank_connect_filters(route: &str) -> Option<&'static [&'static str]> {
    BANK_CONNECT_FILTERS
        .iter()
        .find(|(name, _)| *name == route)
        .map(|(_, filters)| *filters)
}
