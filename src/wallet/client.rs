//! `client.wallet()`: the merchant server-to-server wallet surface.

use super::customer_tokens::WalletCustomerTokenStore;
use super::portal::WalletPortal;
use super::rules::{
    apply_rules, checked_query, customer_contact, end_user_ip, end_user_phone, wallet_route_rules,
};
use super::values::{
    WALLET_AMOUNT_FIELDS, WALLET_AMOUNT_MAX_DIGITS, WALLET_NESTED_FIELDS, WALLET_ROUTES,
    wallet_qr_image_format,
};
use crate::{
    Client, Error, Request, Response, Result,
    client::{JSON_ACCEPT, SendOptions, error_code},
    route_table::{
        CursorPage, Route, check_fields, fill_path, find, minor_text, object_of, query_pairs,
        to_page, unwrap, valid_wallet_key,
    },
};
use serde_json::{Map, Value, json};
use std::fmt;

const IMAGE_ACCEPT: &str = "image/svg+xml, image/png, application/json";

/// Wallet — `/api/v1/wallet/*`, the merchant server-to-server surface of the
/// closed-loop wallet (`client.wallet()`).
///
/// Every route is signed, reads included; the merchant, its programs and its
/// end users come from the signing key. The key needs the `WALLET_SERVICE`
/// product (403 `PRODUCT_NOT_ENABLED`) and the wallet permission behind the
/// route (403 `WALLET_INSUFFICIENT_SCOPE`).
///
/// Bodies and filters are JSON objects checked against
/// [`WALLET_ROUTES`](crate::WALLET_ROUTES) before anything is sent: an
/// unknown field, a missing required field, an amount that is not
/// minor-unit text (`"12550"` = 125.50 TRY) or an invalid `Idempotency-Key`
/// (1–128 printable ASCII characters, trimmed) is `Error::Invalid`.
/// Answers are the envelope's `data`; lists are [`CursorPage`].
///
/// Money moves in two steps: `initiate_*` reserves the limit and returns
/// `{operationId, integrityHash, nonce, otpRequired, …}`; `complete_*` with
/// the same `integrityHash` and `nonce` (and the OTP when `otpRequired`)
/// commits it. The complete calls put `operationId` in the body themselves.
pub struct Wallet<'a> {
    client: &'a Client,
}
impl Client {
    /// Returns the wallet facade; no independent HTTP client is constructed.
    pub fn wallet(&self) -> Wallet<'_> {
        Wallet { client: self }
    }
}

/// A QR code image (`qr().image`): SVG or PNG bytes.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct WalletQrImage {
    /// `image/svg+xml` or `image/png`.
    pub content_type: Option<String>,
    /// The image.
    pub bytes: Vec<u8>,
}
impl fmt::Debug for WalletQrImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WalletQrImage")
            .field("content_type", &self.content_type)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

macro_rules! sub_facades {
    ($($(#[$doc:meta])* $name:ident => $accessor:ident;)*) => {
        $(
            $(#[$doc])*
            pub struct $name<'a> {
                client: &'a Client,
            }
        )*
        impl<'a> Wallet<'a> {
            $(
                $(#[$doc])*
                pub fn $accessor(&self) -> $name<'a> {
                    $name { client: self.client }
                }
            )*
        }
    };
}

sub_facades! {
    /// Wallet programs of the signing merchant.
    WalletPrograms => programs;
    /// End users and their wallets, balances, KYC level and limits.
    WalletEndUsers => end_users;
    /// Currency accounts of a wallet and wallet lookup.
    WalletAccounts => wallets;
    /// Bank-transfer deposit instructions.
    WalletDeposits => deposits;
    /// Corporate accounts and their employees.
    WalletCorporate => corporate;
    /// Fee quotes.
    WalletFees => fees;
    /// Wallet-to-wallet and wallet-to-IBAN transfers (two steps).
    WalletTransfers => transfers;
    /// Withdrawals to the end user's own bank account (two steps).
    WalletWithdrawals => withdrawals;
    /// Wallet operations and receipts.
    WalletOperations => operations;
    /// Card and agent top-ups.
    WalletTopups => topups;
    /// Payments to the merchant (wallet terminal of the signing key).
    WalletPayments => payments;
    /// QR codes.
    WalletQr => qr;
    /// Bulk payouts (maker-checker: the approver is a different key).
    WalletBulkPayouts => bulk_payouts;
    /// Event rewards: report customer events, read the rewards they earned, export grants.
    WalletRewards => rewards;
    /// Promo credit: grant a campaign credit to an end user, list and reverse it.
    WalletPromoCredits => promo_credits;
    /// Customer groups (segments): lists, members, bulk add / remove on a manually managed group.
    WalletSegments => segments;
    /// Loyalty of an end user: summary (points, expiring points, tier, badges), points ledger, redeem.
    WalletLoyalty => loyalty;
    /// Referrals (invite and earn): referral codes, invites, attaching a referee, funnel and lists.
    WalletReferrals => referrals;
    /// Coupons: redeem, the end user's coupons, campaign coupon codes and redemptions.
    WalletCoupons => coupons;
    /// Quests: an end user's quests and quest progress.
    WalletQuests => quests;
    /// Leaderboards: standings, periods and period standings of a campaign.
    WalletLeaderboards => leaderboards;
    /// Campaigns (wallet:campaign:api): templates, versions, status, display, business-funded budget and reports.
    WalletCampaigns => campaigns;
    /// Merchant-vouched customer session (`/api/v1/wallet/customer-sessions`,
    /// permission `wallet:customer-session:create`). The end user must have
    /// been created with `customerContact`; the code goes to that pinned
    /// contact over the channel the platform picks (no channel parameter).
    /// All five calls are sent once (no automatic retry after a 5xx or a
    /// network error) and a 401 is a verdict on the request, never answered
    /// by sending again. `end_user_ip` is sent as `X-Lunixi-End-User-Ip`.
    WalletCustomerSessions => customer_sessions;
}

impl<'a> Wallet<'a> {
    /// The customer's own portal routes (`/api/portal/v1/wallet/me/*`) with a
    /// merchant-vouched session stored under `customer_key` in `token_store`.
    /// Every call carries `Authorization: Bearer <accessToken>` and the
    /// Ed25519 signature of this client's key; the merchant access token is
    /// never sent. `customer_key`: 1–512 characters (for example
    /// `"{programId}:{externalCustomerId}"`).
    pub fn portal<'s, S: WalletCustomerTokenStore>(
        &self,
        customer_key: &str,
        token_store: &'s S,
    ) -> Result<WalletPortal<'s, S>>
    where
        'a: 's,
    {
        WalletPortal::new(self.client, token_store, customer_key)
    }
}

impl Wallet<'_> {
    /// Checks the key reaches the wallet (signature, product, a
    /// `wallet:*:manage` permission) (`GET /ping`).
    pub async fn ping(&self) -> Result<Value> {
        data(self.client, "ping", &[], &Value::Null, None, None).await
    }
}

impl WalletPrograms<'_> {
    /// The wallet programs of the signing merchant (`GET /programs/me`).
    pub async fn list_mine(&self) -> Result<CursorPage> {
        page(self.client, "listMyPrograms", &[], &Value::Null).await
    }
    /// Sets the end user whose wallet collects the program's merchant
    /// payments (`PUT /programs/{programId}/collection-anchor`):
    /// `{collectionEndUserId?, reason?, expectedVersion?}`; leaving
    /// `collectionEndUserId` out clears the anchor.
    pub async fn set_collection_anchor(&self, program_id: &str, request: &Value) -> Result<Value> {
        let body = body_or_empty(request);
        data(
            self.client,
            "setCollectionAnchor",
            &[program_id],
            &Value::Null,
            Some(&body),
            None,
        )
        .await
    }
}

impl WalletEndUsers<'_> {
    /// Creates an end user and their default wallet (`POST /end-users`; key required).
    /// `phone` is required for PERSONAL. A BUSINESS end user may be opened
    /// without it; then `externalCustomerId` is required, `phoneMasked` is
    /// `null` and the wallet cannot be found by phone.
    pub async fn create(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        let body = Some(request);
        data(
            self.client,
            "createEndUser",
            &[],
            &Value::Null,
            body,
            Some(idempotency_key),
        )
        .await
    }
    /// End users (`GET /end-users`): `programId`, `accountType`, `status`,
    /// `corporateAccountId`, `merchantCategoryState`, `limit`, `cursor`.
    pub async fn list(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listEndUsers", &[], filters).await
    }
    /// One end user (`GET /end-users/{endUserId}`).
    pub async fn get(&self, end_user_id: &str) -> Result<Value> {
        data(
            self.client,
            "getEndUser",
            &[end_user_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Finds an end user by your own customer id
    /// (`GET /end-users/by-external/{externalCustomerId}`).
    pub async fn get_by_external_id(
        &self,
        external_customer_id: &str,
        program_id: Option<&str>,
    ) -> Result<Value> {
        let query = json!({ "programId": program_id });
        data(
            self.client,
            "getEndUserByExternalId",
            &[external_customer_id],
            &query,
            None,
            None,
        )
        .await
    }
    /// Freezes an end user (`POST /end-users/{endUserId}/freeze`; key required).
    pub async fn freeze(
        &self,
        end_user_id: &str,
        reason: Option<&str>,
        idempotency_key: &str,
    ) -> Result<Value> {
        let body = json!({ "reason": reason });
        data(
            self.client,
            "freezeEndUser",
            &[end_user_id],
            &Value::Null,
            Some(&body),
            Some(idempotency_key),
        )
        .await
    }
    /// Closes an end user (`POST /end-users/{endUserId}/close`; key required). Every balance must
    /// be zero (409 `WALLET_BALANCE_NOT_ZERO`) and nothing may be pending (409
    /// `WALLET_ENDUSER_PENDING_OPERATIONS`); pending rewards are taken back.
    pub async fn close(
        &self,
        end_user_id: &str,
        reason: Option<&str>,
        idempotency_key: &str,
    ) -> Result<Value> {
        let body = json!({ "reason": reason });
        data(
            self.client,
            "closeEndUser",
            &[end_user_id],
            &Value::Null,
            Some(&body),
            Some(idempotency_key),
        )
        .await
    }
    /// Reopens a CLOSED end user, a returning customer (`POST /end-users/{endUserId}/reopen`; key
    /// required). `external_customer_id` links the customer's new number at your business (kept
    /// when `None`); when another end user has it the gateway answers 409 `WALLET_ENDUSER_EXISTS`
    /// ([`Error::Api`](crate::Error::Api) keeps only the code; find that end user with
    /// `get_by_external_id`).
    pub async fn reopen(
        &self,
        end_user_id: &str,
        reason: Option<&str>,
        external_customer_id: Option<&str>,
        idempotency_key: &str,
    ) -> Result<Value> {
        let body = json!({ "reason": reason, "externalCustomerId": external_customer_id });
        data(
            self.client,
            "reopenEndUser",
            &[end_user_id],
            &Value::Null,
            Some(&body),
            Some(idempotency_key),
        )
        .await
    }
    /// Balances of every account of the end user (`GET /end-users/{endUserId}/balances`).
    pub async fn get_balances(&self, end_user_id: &str) -> Result<Value> {
        data(
            self.client,
            "getBalances",
            &[end_user_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// The end user's KYC level (`GET /end-users/{endUserId}/kyc-level`).
    pub async fn get_kyc_level(&self, end_user_id: &str) -> Result<Value> {
        data(
            self.client,
            "getKycLevel",
            &[end_user_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Records the KYC level from your own verification
    /// (`PUT /end-users/{endUserId}/kyc-level`; `sourceRef` = your KYC
    /// session id; key required).
    pub async fn update_kyc_level(
        &self,
        end_user_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        data(
            self.client,
            "updateKycLevel",
            &[end_user_id],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Limit usage per operation type (`GET /end-users/{endUserId}/limits`);
    /// `operationType` and `currency` narrow the answer.
    pub async fn get_limits(&self, end_user_id: &str, filters: &Value) -> Result<Value> {
        data(
            self.client,
            "getLimits",
            &[end_user_id],
            filters,
            None,
            None,
        )
        .await
    }
    /// Opens another wallet for the end user
    /// (`POST /end-users/{endUserId}/wallets`: `{name?, currencies?}`; key required).
    pub async fn create_wallet(
        &self,
        end_user_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        let body = body_or_empty(request);
        data(
            self.client,
            "createWallet",
            &[end_user_id],
            &Value::Null,
            Some(&body),
            Some(idempotency_key),
        )
        .await
    }
}

impl WalletAccounts<'_> {
    /// Adds a currency account to a wallet (`POST /wallets/{walletId}/accounts`; key required).
    pub async fn create_account(
        &self,
        wallet_id: &str,
        currency: &str,
        idempotency_key: &str,
    ) -> Result<Value> {
        let body = json!({ "currency": currency });
        data(
            self.client,
            "createWalletAccount",
            &[wallet_id],
            &Value::Null,
            Some(&body),
            Some(idempotency_key),
        )
        .await
    }
    /// Resolves a wallet number or phone to `{exists, walletNo, maskedName}`
    /// before a transfer (`POST /wallets/lookup`).
    pub async fn lookup(&self, request: &Value) -> Result<Value> {
        data(
            self.client,
            "lookupWallet",
            &[],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
}

impl WalletDeposits<'_> {
    /// Bank transfer details the end user pays into to top up
    /// (`GET /end-users/{endUserId}/deposit-instructions`).
    pub async fn list_instructions(&self, end_user_id: &str) -> Result<Value> {
        data(
            self.client,
            "listDepositInstructions",
            &[end_user_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Creates a deposit instruction (`{walletAccountId, currency?}`).
    pub async fn create_instruction(&self, end_user_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "createDepositInstruction",
            &[end_user_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Test only: books an incoming bank transfer as the bank rail would
    /// (`POST /bank-integrations/inbound-credits`).
    pub async fn simulate_inbound_credit(&self, request: &Value) -> Result<Value> {
        data(
            self.client,
            "simulateInboundCredit",
            &[],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
}

impl WalletCorporate<'_> {
    /// Creates a corporate account (`POST /corporate-accounts`; key required).
    pub async fn create(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        data(
            self.client,
            "createCorporateAccount",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Corporate accounts (`programId`, `status`, `limit`, `cursor`).
    pub async fn list(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listCorporateAccounts", &[], filters).await
    }
    /// Imports up to 1000 employees at once, all or nothing
    /// (`rows: [{phone, displayName?, externalCustomerId?, kycRef?}]`; key required).
    pub async fn import_employees(
        &self,
        corporate_account_id: &str,
        rows: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        let body = json!({ "rows": rows });
        data(
            self.client,
            "importCorporateEmployees",
            &[corporate_account_id],
            &Value::Null,
            Some(&body),
            Some(idempotency_key),
        )
        .await
    }
    /// Offboards employees (`rows: [{endUserId? | externalCustomerId?}]`; key required).
    pub async fn offboard_employees(
        &self,
        corporate_account_id: &str,
        rows: &Value,
        reason: Option<&str>,
        idempotency_key: &str,
    ) -> Result<Value> {
        let body = json!({ "rows": rows, "reason": reason });
        data(
            self.client,
            "offboardCorporateEmployees",
            &[corporate_account_id],
            &Value::Null,
            Some(&body),
            Some(idempotency_key),
        )
        .await
    }
}

impl WalletFees<'_> {
    /// The fee, tax and total charge an operation would cost (`POST /fees/quote`).
    ///
    /// Optional `endUserId`, `rail`, `recipientType`, `merchantEndUserId` apply
    /// the customer's fee rules; the answer adds `appliedRuleKey`,
    /// `appliedRuleName`, `resultKind`, `tariffFee`, `clamp`, `allowance` and,
    /// with `endUserId`, a signed `feeQuoteToken`: send it back to `initiate_*`
    /// to hold the fee shown ([`crate::is_wallet_fee_requote_error`] when refused).
    ///
    /// Card spending (`operationType` `CARD_AUTH`): the optional `merchantCode`
    /// (4 digits), `spendRegion` ([`crate::wallet_fee_spend_region`]) and
    /// `cardEntryMode` ([`crate::wallet_fee_card_entry_mode`]) give the fee a
    /// real card spend would be charged; a field left out counts as not
    /// provided with the spend. With another `operationType` the gateway
    /// refuses them (400 `WALLET_VALIDATION`).
    ///
    /// Card top-up (`TOPUP_CARD`): `amountTooLow` is `true` when fee + tax is
    /// not less than the amount; starting that top-up is refused (422
    /// [`crate::wallet_fee_error_code::TOPUP_AMOUNT_TOO_LOW`], an `Error::Api`;
    /// the card is not charged).
    pub async fn quote(&self, request: &Value) -> Result<Value> {
        data(
            self.client,
            "quoteFees",
            &[],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
}

impl WalletTransfers<'_> {
    /// Quotes a wallet-to-wallet transfer (`POST /transfers/w2w/quote`).
    pub async fn quote_w2w(&self, request: &Value) -> Result<Value> {
        data(
            self.client,
            "quoteW2W",
            &[],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Starts a wallet-to-wallet transfer (`POST /transfers/w2w`; key required).
    pub async fn initiate_w2w(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        data(
            self.client,
            "initiateW2W",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Commits a wallet-to-wallet transfer
    /// (`POST /transfers/w2w/{operationId}/complete`; key required).
    pub async fn complete_w2w(
        &self,
        operation_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        complete(
            self.client,
            "completeW2W",
            operation_id,
            request,
            idempotency_key,
        )
        .await
    }
    /// Sends the code of a wallet-to-wallet transfer again
    /// (`POST /transfers/w2w/{operationId}/otp/resend`; no key). Body:
    /// `endUserId`; optional `otpDestination` (the first send's) and `locale`.
    /// Only for a transfer started with the merchant API that is still waiting
    /// for the code; the channel and the destination stay as on the first
    /// send. Refused before `resendAvailableAt` and after the most sends; the
    /// previous code stops working.
    pub async fn resend_w2w_otp(&self, operation_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "resendW2WOtp",
            &[operation_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Cancels a wallet-to-wallet transfer
    /// (`POST /transfers/w2w/{operationId}/cancel`; no key). Body: `endUserId`.
    /// Only for a transfer started with the merchant API that is not completed
    /// (`INITIALIZED`, `CHALLENGED`); a completed or held one is refused
    /// (`WALLET_OPERATION_STATE_INVALID`). The transfer becomes `FAILED`
    /// (`failureCode` `WALLET_TRANSFER_CANCELLED`), the reserved limit is
    /// released and `wallet.transfer.failed` is sent; no money moves. A repeat
    /// returns the same answer: `operationId`, `status`, `failureCode`.
    pub async fn cancel_w2w(&self, operation_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "cancelW2W",
            &[operation_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Quotes a transfer to an IBAN (`POST /transfers/w2iban/quote`).
    pub async fn quote_w2_iban(&self, request: &Value) -> Result<Value> {
        data(
            self.client,
            "quoteW2Iban",
            &[],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Starts a transfer to an IBAN (`POST /transfers/w2iban`; key required).
    pub async fn initiate_w2_iban(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        data(
            self.client,
            "initiateW2Iban",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Commits a transfer to an IBAN
    /// (`POST /transfers/w2iban/{operationId}/complete`; key required).
    pub async fn complete_w2_iban(
        &self,
        operation_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        complete(
            self.client,
            "completeW2Iban",
            operation_id,
            request,
            idempotency_key,
        )
        .await
    }
}

impl WalletWithdrawals<'_> {
    /// Quotes a withdrawal (`POST /withdrawals/bank/quote`).
    pub async fn quote(&self, request: &Value) -> Result<Value> {
        data(
            self.client,
            "quoteBankWithdrawal",
            &[],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Starts a withdrawal (`POST /withdrawals/bank`; key required).
    pub async fn initiate(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        data(
            self.client,
            "initiateBankWithdrawal",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Commits a withdrawal (`POST /withdrawals/bank/{operationId}/complete`; key required).
    pub async fn complete(
        &self,
        operation_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        complete(
            self.client,
            "completeBankWithdrawal",
            operation_id,
            request,
            idempotency_key,
        )
        .await
    }
    /// `{operation, history}` (`GET /withdrawals/{operationId}`).
    pub async fn get(&self, operation_id: &str) -> Result<Value> {
        data(
            self.client,
            "getWithdrawal",
            &[operation_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
}

impl WalletOperations<'_> {
    /// Operations (`endUserId`, `walletAccountId`, `status`, `operationType`,
    /// `destinationWalletAccountId`, `participantWalletAccountId` (source OR destination
    /// account, one cursor), `createdFrom` (inclusive) / `createdTo` (exclusive)
    /// ISO 8601, `orderRefPrefix` (case-sensitive, at most 128), `idempotencyKey`
    /// (the exact key of the request that opened the operation; an empty list:
    /// none yet, the request may still be running), `limit`, `cursor`).
    pub async fn list(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listOperations", &[], filters).await
    }
    /// `{operation, history}` (`GET /operations/{operationId}`).
    pub async fn get(&self, operation_id: &str) -> Result<Value> {
        data(
            self.client,
            "getOperation",
            &[operation_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// The operation's receipt (`GET /operations/{operationId}/receipt`).
    pub async fn get_receipt(&self, operation_id: &str) -> Result<Value> {
        data(
            self.client,
            "getOperationReceipt",
            &[operation_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
}

impl WalletTopups<'_> {
    /// Starts a card top-up (`POST /topups/card`; key required). Render
    /// `checkoutFormContent` (or follow `redirectUrl` / `threeDsHtml`); the
    /// wallet is credited when the payment completes (`wallet.topup.completed`).
    /// `buyer` and `billingAddress` are required (`shippingAddress` optional);
    /// a missing field fails before sending with
    /// [`Error::MissingOrderDetails`](crate::Error::MissingOrderDetails).
    pub async fn start_card(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        crate::order_details::assert_order_details(
            request,
            "A wallet card top-up",
            crate::OrderDetailsScope::BuyerAndBillingAddress,
        )?;
        data(
            self.client,
            "startCardTopup",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// `{operation, history}` (`GET /topups/{operationId}`).
    pub async fn get(&self, operation_id: &str) -> Result<Value> {
        data(
            self.client,
            "getTopup",
            &[operation_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Refunds a card top-up to the card (`POST /topups/{operationId}/refund`).
    /// Four eyes: `approverPrincipal` is required and must differ from
    /// `requesterPrincipal`.
    pub async fn refund(&self, operation_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "refundTopup",
            &[operation_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Cash top-up through an agent of the program (`POST /agent-topups`; key required).
    pub async fn agent(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        data(
            self.client,
            "agentTopup",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Starts a top-up by open banking, request-to-pay or shopping loan (method)
    /// (`POST /topups/method`; key required). Body: `method`, `creditWalletAccountId`, `amount`,
    /// `currency`; optional `returnUrl`, `bankCode`, `iban`, `accountHolderName`, `buyer`,
    /// `billingAddress`, `shippingAddress`.
    pub async fn start_method(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        data(
            self.client,
            "startMethodTopup",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Shopping-loan top-up: starts the customer's verification (a code is sent)
    /// (`POST /topups/:operationId/loan/verification`). Body: `identityNumber`, `birthDate`,
    /// `phone`.
    pub async fn start_loan_verification(
        &self,
        operation_id: &str,
        request: &Value,
    ) -> Result<Value> {
        data(
            self.client,
            "startLoanTopupVerification",
            &[operation_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Shopping-loan top-up: the loan offers after the code
    /// (`POST /topups/:operationId/loan/offers`). Body: `verificationId`, `code`.
    pub async fn get_loan_offers(&self, operation_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "getLoanTopupOffers",
            &[operation_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Shopping-loan top-up: starts the chosen offer (`POST /topups/:operationId/loan/start`; key
    /// required). Body: `offerId`.
    pub async fn start_loan(
        &self,
        operation_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        data(
            self.client,
            "startLoanTopupOffer",
            &[operation_id],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
}

impl WalletPayments<'_> {
    /// Asks the buyer (by wallet number or phone) to pay (`POST /payments/buy`;
    /// key required); approve it with `approve`. A `businessAccountId` in
    /// the body is refused: the creditor is the signing key's wallet terminal.
    /// `basketItems` is required: what the buyer pays for, line by line (1-200
    /// items, `WALLET_BASKET_ITEM_REQUIRED` / `WALLET_BASKET_ITEM_OPTIONAL`);
    /// the item prices add up to `amount`. `orderDescription` (at most 140
    /// characters) is the order title the buyer sees. Optional `couponCode`
    /// and `pointsToUse` (positive integer string) apply a coupon and loyalty
    /// points at payment; the answer adds `discountTotal`, `customerCharge`
    /// (taken from the buyer's balance) and `discounts`. The business receives
    /// the full `amount`.
    pub async fn request(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        data(
            self.client,
            "requestPayment",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Platform payment (`POST /payments/platform/buy`; key required; key
    /// permission `wallet:payment:platform`): the buyer pays any business
    /// wallet of the program, named by the business's own customer id
    /// (`businessExternalCustomerId`, required). The buyer is
    /// `buyerExternalCustomerId`, `buyerWalletNo` or `buyerPhone`. Same body as
    /// `request` without `cashierRef` (400); same answer. Approve with
    /// `approve`; with this permission `refund` works only on payments started
    /// here.
    pub async fn platform_buy(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        data(
            self.client,
            "requestPlatformPayment",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Coupon / points preview at payment (`POST /payments/quote`): coupon
    /// discount, points used and their value, remaining amount and the most
    /// points usable. Body: `amount`, `currency`; optional `buyerWalletNo`,
    /// `buyerPhone`, `couponCode`, `pointsToUse` (omit it to read only
    /// `maxUsablePoints`). Reserves nothing; fees and tax are not part of it.
    pub async fn quote(&self, request: &Value) -> Result<Value> {
        data(
            self.client,
            "quotePaymentDiscount",
            &[],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Approves a requested payment for the buyer
    /// (`POST /payments/{operationId}/approve`; key required).
    pub async fn approve(
        &self,
        operation_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        data(
            self.client,
            "approvePayment",
            &[operation_id],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Collects with the payment code the buyer shows (`POST /collect`; key required).
    /// `basketItems` is required, as for `request`. Optional `couponCode`
    /// applies a coupon at payment; points are chosen by the customer when
    /// creating the code (`pointsToUse` here is refused, 400
    /// `WALLET_POINTS_NOT_ACCEPTED`). The answer carries `discountTotal`,
    /// `customerCharge` and `discounts`.
    pub async fn collect(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        data(
            self.client,
            "collectByCode",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// `{operation, history}` (`GET /payments/{operationId}`); `operation`
    /// carries the basket (`WALLET_BASKET_DETAIL_FIELDS`) and the coupon /
    /// points discount (`discountAmount`, `discounts`).
    pub async fn get(&self, operation_id: &str) -> Result<Value> {
        data(
            self.client,
            "getPayment",
            &[operation_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Refunds a completed payment in full or in part
    /// (`POST /payments/{operationId}/refund`; key required). Without `amount`
    /// and `items` the remaining amount is refunded; `items`
    /// (`lineNo`, `amount?`, `quantity?`) names the returned basket lines. The
    /// payment becomes `REVERSED` with the last refund; `currency` and
    /// `orderRef` are optional checks. The key is the refund's identity: retry
    /// a timeout or 5xx with the same key; a new key is a new refund.
    pub async fn refund(
        &self,
        operation_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        data(
            self.client,
            "refundPayment",
            &[operation_id],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// The commission of a business account
    /// (`GET /business-accounts/{businessAccountId}/commission`).
    pub async fn get_commission(&self, business_account_id: &str) -> Result<Value> {
        data(
            self.client,
            "getBusinessCommission",
            &[business_account_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
}

impl WalletQr<'_> {
    /// Creates a QR code (`POST /qr`; key required). Static codes carry no
    /// amount; dynamic ones require it. A `MERCHANT_DYNAMIC` code requires
    /// `basketItems` (and takes `orderDescription`); the other types refuse a
    /// basket.
    pub async fn create(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        data(
            self.client,
            "createQr",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// QR codes (`programId`, `qrType`, `status`, `targetEndUserId`, `limit`, `cursor`).
    pub async fn list(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listQr", &[], filters).await
    }
    /// One QR code (`GET /qr/{qrId}`).
    pub async fn get(&self, qr_id: &str) -> Result<Value> {
        data(self.client, "getQr", &[qr_id], &Value::Null, None, None).await
    }
    /// The QR as an image (`GET /qr/{qrId}/image`): `format`
    /// [`wallet_qr_image_format`] (`svg` by default, or `png`), `scale` 1–20.
    pub async fn image(
        &self,
        qr_id: &str,
        format: Option<&str>,
        scale: Option<u8>,
    ) -> Result<WalletQrImage> {
        if format.is_some_and(|f| !wallet_qr_image_format::ALL.contains(&f)) {
            return Err(Error::Invalid("QR image format (svg or png)"));
        }
        if scale.is_some_and(|s| !(1..=20).contains(&s)) {
            return Err(Error::Invalid("QR image scale (an integer 1-20)"));
        }
        let query = json!({ "format": format, "scale": scale });
        let response = call(self.client, "getQrImage", &[qr_id], &query, None, None).await?;
        if response.envelope.is_some() || response.bytes.is_empty() {
            return Err(Error::Response("QR image"));
        }
        Ok(WalletQrImage {
            content_type: response.content_type,
            bytes: response.bytes,
        })
    }
    /// Revokes a QR code (`POST /qr/{qrId}/revoke`).
    pub async fn revoke(&self, qr_id: &str) -> Result<Value> {
        data(self.client, "revokeQr", &[qr_id], &Value::Null, None, None).await
    }
    /// Decodes a scanned QR payload (`POST /qr/parse`).
    pub async fn parse(&self, payload: &str) -> Result<Value> {
        let body = json!({ "payload": payload });
        data(self.client, "parseQr", &[], &Value::Null, Some(&body), None).await
    }
}

impl WalletBulkPayouts<'_> {
    /// Creates a bulk payout (`POST /bulk-payouts`; key required). Items are
    /// `{targetType, targetRef, amount, beneficiaryName?}`.
    pub async fn create(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        data(
            self.client,
            "createBulkPayout",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Bulk payouts (`programId`, `status`, `limit`).
    pub async fn list(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listBulkPayouts", &[], filters).await
    }
    /// One bulk payout (`GET /bulk-payouts/{batchId}`).
    pub async fn get(&self, batch_id: &str) -> Result<Value> {
        data(
            self.client,
            "getBulkPayout",
            &[batch_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// The items of a bulk payout (`status`, `limit`).
    pub async fn list_items(&self, batch_id: &str, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listBulkPayoutItems", &[batch_id], filters).await
    }
    /// Submits the batch for approval (`POST /bulk-payouts/{batchId}/submit`).
    pub async fn submit(&self, batch_id: &str) -> Result<Value> {
        data(
            self.client,
            "submitBulkPayout",
            &[batch_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Approves (`approve: true`) or declines (`false`, with `reason`) the
    /// batch (`POST /bulk-payouts/{batchId}/approve`). The approver must be a
    /// different key than the creator. A batch with fees whose balance does
    /// not cover amounts + fees + taxes is not approved:
    /// [`Error::WalletBulkInsufficientFunds`] with the amounts in `details`.
    pub async fn approve(
        &self,
        batch_id: &str,
        approve: bool,
        reason: Option<&str>,
    ) -> Result<Value> {
        let body = json!({ "approve": approve, "reason": reason });
        data(
            self.client,
            "approveBulkPayout",
            &[batch_id],
            &Value::Null,
            Some(&body),
            None,
        )
        .await
    }
    /// Rejects the batch (`POST /bulk-payouts/{batchId}/reject`).
    pub async fn reject(&self, batch_id: &str, reason: Option<&str>) -> Result<Value> {
        let body = json!({ "reason": reason });
        data(
            self.client,
            "rejectBulkPayout",
            &[batch_id],
            &Value::Null,
            Some(&body),
            None,
        )
        .await
    }
    /// Processes an approved batch (`POST /bulk-payouts/{batchId}/process`).
    pub async fn process(&self, batch_id: &str) -> Result<Value> {
        data(
            self.client,
            "processBulkPayout",
            &[batch_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Retries the failed items (`POST /bulk-payouts/{batchId}/retry-failed`).
    pub async fn retry_failed(&self, batch_id: &str) -> Result<Value> {
        data(
            self.client,
            "retryFailedBulkPayout",
            &[batch_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
}

impl WalletRewards<'_> {
    /// Reward event types defined for your program (`GET /reward-event-types`). Filters:
    /// `programId`, `status` (`ACTIVE`, `DISABLED`, `ARCHIVED`; all, archived included, when
    /// omitted).
    pub async fn list_event_types(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listRewardEventTypes", &[], filters).await
    }
    /// Reports a customer event that may earn a reward. The same eventId again earns nothing new
    /// (replayed: true) (`POST /reward-events`). Body: `programId`, `eventTypeCode`, `eventId`,
    /// `endUserId`, `occurredAt`; optional `attributes`, `triggeringOperationId`, `deviceRef`,
    /// `attestation`.
    pub async fn submit_event(&self, request: &Value) -> Result<Value> {
        data(
            self.client,
            "submitRewardEvent",
            &[],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Previews which rewards an event would earn; nothing is written
    /// (`POST /reward-events/dry-run`). Body: `programId`, `eventTypeCode`, `eventId`, `endUserId`,
    /// `occurredAt`; optional `attributes`, `triggeringOperationId`, `deviceRef`, `attestation`.
    pub async fn dry_run_event(&self, request: &Value) -> Result<Value> {
        data(
            self.client,
            "dryRunRewardEvent",
            &[],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Sends the verifier attestation of an event whose type is verified by a signed attestation
    /// (written once) (`POST /reward-events/:rewardEventId/attestation`). Body: `attestation`.
    pub async fn attest_event(&self, reward_event_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "attestRewardEvent",
            &[reward_event_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Reported reward events (`GET /reward-events`). Filters: `programId`, `endUserId`, `status`,
    /// `eventTypeCode`, `limit`.
    pub async fn list_events(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listRewardEvents", &[], filters).await
    }
    /// One reward event (`GET /reward-events/:rewardEventId`).
    pub async fn get_event(&self, reward_event_id: &str) -> Result<Value> {
        data(
            self.client,
            "getRewardEvent",
            &[reward_event_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Cancels a reward event (its pending rewards are not paid)
    /// (`POST /reward-events/:rewardEventId/cancel`). Optional: `reason` (`Value::Null` sends
    /// `{}`).
    pub async fn cancel_event(&self, reward_event_id: &str, request: &Value) -> Result<Value> {
        let body = body_or_empty(request);
        data(
            self.client,
            "cancelRewardEvent",
            &[reward_event_id],
            &Value::Null,
            Some(&body),
            None,
        )
        .await
    }
    /// Rewards earned from events (`GET /reward-awards`). Filters: `campaignId`, `status`,
    /// `endUserId`, `beneficiaryRole`, `limit`.
    pub async fn list_awards(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listRewardAwards", &[], filters).await
    }
    /// Rewards granted to end users (every source) (`GET /reward-grants`). Filters: `campaignId`,
    /// `endUserId`, `status`, `sourceKind`, `limit`.
    pub async fn list_grants(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listRewardGrants", &[], filters).await
    }
    /// Granted rewards as export rows (rows, nextCursor) (`GET /reward-grants/export`). Filters:
    /// `from`, `to`, `campaignId`, `limit`, `cursor`.
    pub async fn export_grants(&self, filters: &Value) -> Result<Value> {
        data(self.client, "exportRewardGrants", &[], filters, None, None).await
    }
    /// The unified reward ledger: every reward type (cashback, event, referral, promo credit,
    /// coupon, quest, leaderboard, badge) in one stream, oldest first, as rows and nextCursor;
    /// amounts are minor-unit strings (`GET /reward-ledger/export`). Filters: `from`, `to` (window
    /// at most 366 days), `campaignId`, `endUserId`, `types` (comma-separated, e.g.
    /// `CASHBACK,BADGE`), `limit` (1-1000), `cursor`. Permission `wallet:report:read`.
    pub async fn export_ledger(&self, filters: &Value) -> Result<Value> {
        data(self.client, "exportRewardLedger", &[], filters, None, None).await
    }
    /// What the end user can earn now (campaigns open to them)
    /// (`GET /end-users/:endUserId/earn-opportunities`). Filters: `programId`, `language`,
    /// `merchantId` (only campaigns at this business) (`programId` required).
    pub async fn get_earn_opportunities(
        &self,
        end_user_id: &str,
        filters: &Value,
    ) -> Result<Value> {
        data(
            self.client,
            "getEarnOpportunities",
            &[end_user_id],
            filters,
            None,
            None,
        )
        .await
    }
    /// The end user's reward movements (cashback, event reward, referral, promo credit, coupon,
    /// quest, leaderboard), newest first (`GET /end-users/:endUserId/reward-history`). Filters:
    /// `language`, `limit` (1-100), `cursor`, `kinds` (comma-separated, e.g.
    /// `CASHBACK,EVENT,REFERRAL`; at most 10). Permission `wallet:enduser:read`.
    pub async fn list_history(&self, end_user_id: &str, filters: &Value) -> Result<CursorPage> {
        page(
            self.client,
            "listEndUserRewardHistory",
            &[end_user_id],
            filters,
        )
        .await
    }
}

impl WalletPromoCredits<'_> {
    /// Grants promo credit to an end user from a campaign budget. The same externalRef never grants
    /// twice (`POST /promo-credits`; key required). Body: `programId`, `campaignId`, `endUserId`,
    /// `amountMinor`, `reasonCode`, `externalRef`; optional `reasonText`.
    pub async fn grant(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        data(
            self.client,
            "grantPromoCredit",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Promo credits (`GET /promo-credits`). Filters: `campaignId`, `endUserId`, `status`, `limit`.
    pub async fn list(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listPromoCredits", &[], filters).await
    }
    /// Reverses a promo credit (`POST /promo-credits/:promoCreditId/reverse`). Optional: `reason`
    /// (`Value::Null` sends `{}`).
    pub async fn reverse(&self, promo_credit_id: &str, request: &Value) -> Result<Value> {
        let body = body_or_empty(request);
        data(
            self.client,
            "reversePromoCredit",
            &[promo_credit_id],
            &Value::Null,
            Some(&body),
            None,
        )
        .await
    }
}

impl WalletSegments<'_> {
    /// Customer groups (`GET /segments`). Filter: `programId`.
    pub async fn list(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listSegments", &[], filters).await
    }
    /// Members of a group, cursor paged (`GET /segments/:segmentId/members`). Filters: `limit`
    /// (1-200), `cursor`.
    pub async fn list_members(&self, segment_id: &str, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listSegmentMembers", &[segment_id], filters).await
    }
    /// Adds customers to a manually managed group (`POST /segments/:segmentId/members`; key
    /// required). Body: `endUserIds` (1-1000), `reason` (3-400 characters). Row results `ADDED`,
    /// `ALREADY_MEMBER`, `NOT_FOUND`.
    pub async fn add_members(
        &self,
        segment_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        data(
            self.client,
            "addSegmentMembers",
            &[segment_id],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Removes customers from a manually managed group
    /// (`POST /segments/:segmentId/members/remove`; key required). Body: `endUserIds` (1-1000),
    /// `reason`. Row results `REMOVED`, `NOT_MEMBER`.
    pub async fn remove_members(
        &self,
        segment_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        data(
            self.client,
            "removeSegmentMembers",
            &[segment_id],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
}

impl WalletLoyalty<'_> {
    /// Points balance per loyalty program with the points expiring soon, tier with `nextTier`,
    /// and badges (`GET /end-users/:endUserId/loyalty`). Filters: `loyaltyProgramId`,
    /// `expiringWithinDays` (1-366, default 30).
    pub async fn get_summary(&self, end_user_id: &str, filters: &Value) -> Result<Value> {
        data(
            self.client,
            "getLoyaltySummary",
            &[end_user_id],
            filters,
            None,
            None,
        )
        .await
    }
    /// Points movements, newest first (`GET /end-users/:endUserId/loyalty/ledger`). Filters:
    /// `loyaltyProgramId` (required when there are several loyalty programs), `limit` (1-200),
    /// `cursor`.
    pub async fn list_ledger(&self, end_user_id: &str, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listLoyaltyLedger", &[end_user_id], filters).await
    }
    /// Converts points into balance on the customer's own wallet account, at the program's rate
    /// (`POST /end-users/:endUserId/loyalty/redeem`; key required). Body: `loyaltyProgramId`,
    /// `walletAccountId`, `points` (positive integer string).
    pub async fn redeem(
        &self,
        end_user_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        data(
            self.client,
            "redeemLoyaltyPoints",
            &[end_user_id],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
}

impl WalletReferrals<'_> {
    /// The end user's referral code; created on first call
    /// (`POST /end-users/:endUserId/referral-code`).
    pub async fn get_or_create_code(&self, end_user_id: &str) -> Result<Value> {
        data(
            self.client,
            "getOrCreateReferralCode",
            &[end_user_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Sets a custom referral code for the end user (`PUT /end-users/:endUserId/referral-code`).
    /// Body: `referralCode`; optional `campaignId`.
    pub async fn set_custom_code(&self, end_user_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "setCustomReferralCode",
            &[end_user_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// The end user's referral summary (code, invites, rewards)
    /// (`GET /end-users/:endUserId/referral`). `rewardAvailable`: the referral campaign is live
    /// and its budget is not used up. Filters: `language`.
    pub async fn get_summary(&self, end_user_id: &str, filters: &Value) -> Result<Value> {
        data(
            self.client,
            "getEndUserReferral",
            &[end_user_id],
            filters,
            None,
            None,
        )
        .await
    }
    /// Invites a phone number on behalf of the end user
    /// (`POST /end-users/:endUserId/referral-invites`). Body: `phone`; optional `sendSms` (`true`:
    /// Lunixi sends the invite SMS with the SMS provider your business set up in the panel; without
    /// one, 422 and no invite is recorded) and `language`. The answer carries `invite` and
    /// `smsStatus` (`null` without `sendSms`, else `QUEUED`).
    pub async fn create_invite(&self, end_user_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "createReferralInvite",
            &[end_user_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// The end user's invites (`GET /end-users/:endUserId/referral-invites`). Filters: `limit`.
    pub async fn list_invites(&self, end_user_id: &str, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listReferralInvites", &[end_user_id], filters).await
    }
    /// Checks a referral code before sign-up (an invalid code says only valid: false)
    /// (`GET /referral-codes/:code`). Filters: `programId`, `language` (`programId` required).
    pub async fn validate_code(&self, code: &str, filters: &Value) -> Result<Value> {
        data(
            self.client,
            "validateReferralCode",
            &[code],
            filters,
            None,
            None,
        )
        .await
    }
    /// Attaches a new end user (referee) to the referrer, by code or by referrer id
    /// (`POST /referrals/attach`). Body: `refereeEndUserId`; optional `referralCode`,
    /// `referrerEndUserId`, `deviceRef`.
    pub async fn attach(&self, request: &Value) -> Result<Value> {
        data(
            self.client,
            "attachReferral",
            &[],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Referral funnel counts (`GET /referrals/funnel`). Filters: `programId`, `campaignId`,
    /// `from`, `to`.
    pub async fn get_funnel(&self, filters: &Value) -> Result<Value> {
        data(self.client, "getReferralFunnel", &[], filters, None, None).await
    }
    /// Referrers ranked by referral count (`GET /referrals/top-referrers`). Filters: `programId`,
    /// `campaignId`, `from`, `to`, `limit` (`programId` required).
    pub async fn list_top_referrers(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listTopReferrers", &[], filters).await
    }
    /// Referrals (`GET /referrals`). Filters: `programId`, `campaignId`, `status`, `reason`,
    /// `referrerEndUserId`, `refereeEndUserId`, `from`, `to`, `cursor`, `limit`.
    pub async fn list(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listReferrals", &[], filters).await
    }
    /// One referral (`GET /referrals/:referralId`).
    pub async fn get(&self, referral_id: &str) -> Result<Value> {
        data(
            self.client,
            "getReferral",
            &[referral_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
}

impl WalletCoupons<'_> {
    /// Redeems a coupon code (or coupon QR) for an end user (`POST /coupons/redeem`; key required).
    /// Body: `programId`, `endUserId`; optional `couponCode`, `qrPayload`, `channel`, `requestRef`.
    pub async fn redeem(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        data(
            self.client,
            "redeemCoupon",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// The end user's coupons (`GET /end-users/:endUserId/coupons`). Filters: `programId`,
    /// `language` (`programId` required).
    pub async fn list_for_end_user(
        &self,
        end_user_id: &str,
        filters: &Value,
    ) -> Result<CursorPage> {
        page(self.client, "listEndUserCoupons", &[end_user_id], filters).await
    }
    /// Adds a coupon code to a coupon campaign (`POST /campaigns/:campaignId/coupon-codes`). Body:
    /// `code`; optional `maxRedemptions`, `validFrom`, `validUntil`.
    pub async fn create_code(&self, campaign_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "createCouponCode",
            &[campaign_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Generates a batch of coupon codes. The same key never generates a second batch
    /// (`POST /campaigns/:campaignId/coupon-codes/generate`; key required). Body: `count`; optional
    /// `length`, `prefix`, `validFrom`, `validUntil`.
    pub async fn generate_codes(
        &self,
        campaign_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        data(
            self.client,
            "generateCouponCodes",
            &[campaign_id],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// The coupon codes of a campaign (`GET /campaigns/:campaignId/coupon-codes`). Filters:
    /// `status`, `batchId`, `beforeId`, `limit`.
    pub async fn list_codes(&self, campaign_id: &str, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listCouponCodes", &[campaign_id], filters).await
    }
    /// Activates or deactivates a coupon code (`POST /coupon-codes/:couponCodeId/status`). Body:
    /// `status`.
    pub async fn set_code_status(&self, coupon_code_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "setCouponCodeStatus",
            &[coupon_code_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// The QR payload of a coupon code (`GET /coupon-codes/:couponCodeId/qr`).
    pub async fn get_code_qr(&self, coupon_code_id: &str) -> Result<Value> {
        data(
            self.client,
            "getCouponCodeQr",
            &[coupon_code_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Coupon redemptions (`GET /coupon-redemptions`). Filters: `campaignId`, `endUserId`,
    /// `status`, `limit`.
    pub async fn list_redemptions(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listCouponRedemptions", &[], filters).await
    }
}

impl WalletQuests<'_> {
    /// The end user's quests and their progress (`GET /end-users/:endUserId/quests`). Filters:
    /// `programId`, `language` (`programId` required).
    pub async fn list_for_end_user(
        &self,
        end_user_id: &str,
        filters: &Value,
    ) -> Result<CursorPage> {
        page(self.client, "listEndUserQuests", &[end_user_id], filters).await
    }
    /// Quest progress across end users (`GET /quest-progress`). Filters: `campaignId`, `endUserId`,
    /// `status`, `limit`.
    pub async fn list_progress(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listQuestProgress", &[], filters).await
    }
}

impl WalletLeaderboards<'_> {
    /// The leaderboard of a campaign (current period unless periodId)
    /// (`GET /leaderboards/:campaignId`). Filters: `periodId`, `endUserId`.
    pub async fn get(&self, campaign_id: &str, filters: &Value) -> Result<Value> {
        data(
            self.client,
            "getLeaderboard",
            &[campaign_id],
            filters,
            None,
            None,
        )
        .await
    }
    /// The leaderboard periods of a campaign (`GET /campaigns/:campaignId/leaderboard-periods`).
    /// Filters: `limit`.
    pub async fn list_periods(&self, campaign_id: &str, filters: &Value) -> Result<CursorPage> {
        page(
            self.client,
            "listLeaderboardPeriods",
            &[campaign_id],
            filters,
        )
        .await
    }
    /// The standings of a leaderboard period (afterRank pages)
    /// (`GET /leaderboard-periods/:periodId/standings`). Filters: `afterRank`, `limit`.
    pub async fn list_standings(&self, period_id: &str, filters: &Value) -> Result<CursorPage> {
        page(
            self.client,
            "listLeaderboardStandings",
            &[period_id],
            filters,
        )
        .await
    }
}

impl WalletCampaigns<'_> {
    /// Ready campaign templates (`GET /campaign-templates`).
    pub async fn list_templates(&self) -> Result<CursorPage> {
        page(self.client, "listCampaignTemplates", &[], &Value::Null).await
    }
    /// Creates a campaign (and its first DRAFT version) from a template
    /// (`POST /campaign-templates/campaigns`). Body: `templateKey`, `programId`, `name`, `asset`,
    /// `rewardQuantity`; optional `eventTypeCode`, `minAmountMinor`, `rewardType`, `rewardOptions`,
    /// `payerType`, `payerAccountRef`, `totalBudgetMinor`, `startsAt`, `endsAt`, `displayMetadata`,
    /// `refereeRewardQuantity`, `bonusQuantity`, `tierEveryN`.
    pub async fn create_from_template(&self, request: &Value) -> Result<Value> {
        data(
            self.client,
            "createCampaignFromTemplate",
            &[],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Campaigns (`GET /campaigns`). Filters: `programId`, `kind`.
    pub async fn list(&self, filters: &Value) -> Result<CursorPage> {
        page(self.client, "listCampaigns", &[], filters).await
    }
    /// Creates a campaign with its first DRAFT version (`POST /campaigns`). Body: `programId`,
    /// `name`, `asset`; optional `payerType`, `payerAccountRef`, `accrualTiming`,
    /// `accrualDelayDays`, `startsAt`, `endsAt`, `stackable`, `priority`, `exclusiveGroup`,
    /// `perOperationCapMinor`, `minTransactionAmountMinor`, `totalBudgetMinor`, `perUserCapMinor`,
    /// `displayMetadata`, `ruleSet`, `calculatorType`, `calculatorParams`, `kind`, `rewardForm`,
    /// `rewardTransferable`, `rewardExpiryDays`, `rewardConfig`, `rewardLimits`,
    /// `reviewTimeoutHours`, `reviewTimeoutAction`, `budgetAlertPercent`, `paidRewardOnReversal`,
    /// `rewardType`, `rewardOptions`, `variants`.
    pub async fn create(&self, request: &Value) -> Result<Value> {
        data(
            self.client,
            "createCampaign",
            &[],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// One campaign with its versions (`GET /campaigns/:campaignId`).
    pub async fn get(&self, campaign_id: &str) -> Result<Value> {
        data(
            self.client,
            "getCampaign",
            &[campaign_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Copies a campaign as a new DRAFT (`POST /campaigns/:campaignId/copy`). Optional: `name`,
    /// `startsAt`, `endsAt` (`Value::Null` sends `{}`).
    pub async fn copy(&self, campaign_id: &str, request: &Value) -> Result<Value> {
        let body = body_or_empty(request);
        data(
            self.client,
            "copyCampaign",
            &[campaign_id],
            &Value::Null,
            Some(&body),
            None,
        )
        .await
    }
    /// Adds a DRAFT version to a campaign (`POST /campaigns/:campaignId/versions`). Optional:
    /// `ruleSet`, `calculatorType`, `calculatorParams`, `rewardConfig` (`Value::Null` sends `{}`).
    pub async fn create_version(&self, campaign_id: &str, request: &Value) -> Result<Value> {
        let body = body_or_empty(request);
        data(
            self.client,
            "createCampaignVersion",
            &[campaign_id],
            &Value::Null,
            Some(&body),
            None,
        )
        .await
    }
    /// Changes a DRAFT version (`PATCH /campaign-versions/:versionId`). Optional: `ruleSet`,
    /// `calculatorType`, `calculatorParams`, `rewardConfig` (`Value::Null` sends `{}`).
    pub async fn update_version(&self, version_id: &str, request: &Value) -> Result<Value> {
        let body = body_or_empty(request);
        data(
            self.client,
            "updateCampaignVersion",
            &[version_id],
            &Value::Null,
            Some(&body),
            None,
        )
        .await
    }
    /// Submits a DRAFT version for approval (a different person approves it in the panel)
    /// (`POST /campaign-versions/:versionId/submit`).
    pub async fn submit_version(&self, version_id: &str) -> Result<Value> {
        data(
            self.client,
            "submitCampaignVersion",
            &[version_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Pauses or ends a campaign (targetStatus PAUSED or ENDED)
    /// (`POST /campaigns/:campaignId/status`). Body: `targetStatus`.
    pub async fn set_status(&self, campaign_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "setCampaignStatus",
            &[campaign_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Resumes a paused campaign on its approved version (`POST /campaigns/:campaignId/resume`);
    /// not a new go-live. 409 `WALLET_CAMPAIGN_ENDS_AT_PASSED` / `WALLET_CAMPAIGN_BUDGET_EXHAUSTED`.
    pub async fn resume(&self, campaign_id: &str) -> Result<Value> {
        data(
            self.client,
            "resumeCampaign",
            &[campaign_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Replaces what the customer sees (displayMetadata) (`PUT /campaigns/:campaignId/display`).
    /// Body: `displayMetadata`.
    pub async fn update_display(&self, campaign_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "updateCampaignDisplay",
            &[campaign_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Changes the reward type, reward options and variants
    /// (`PUT /campaigns/:campaignId/engagement-settings`). Optional: `rewardType`, `rewardOptions`,
    /// `variants` (`Value::Null` sends `{}`).
    pub async fn update_engagement_settings(
        &self,
        campaign_id: &str,
        request: &Value,
    ) -> Result<Value> {
        let body = body_or_empty(request);
        data(
            self.client,
            "updateCampaignEngagementSettings",
            &[campaign_id],
            &Value::Null,
            Some(&body),
            None,
        )
        .await
    }
    /// Payment-time use of a coupon campaign's coupons, also on a live campaign
    /// (`PUT /campaigns/:campaignId/coupon-payment`). Body: `usableAtPayment` (bool); optional
    /// `minPaymentAmountMinor` (positive integer string, only when on). Turning it on needs a cash
    /// reward and a named payer account.
    pub async fn update_coupon_payment_settings(
        &self,
        campaign_id: &str,
        request: &Value,
    ) -> Result<Value> {
        data(
            self.client,
            "updateCampaignCouponPaymentSettings",
            &[campaign_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Asks the funding business to approve a business-funded campaign with a one-time code
    /// (answer: masked target) (`POST /campaign-versions/:versionId/sponsor-activation`).
    pub async fn request_sponsor_activation(&self, version_id: &str) -> Result<Value> {
        data(
            self.client,
            "requestSponsorActivation",
            &[version_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Resends the business approval code (`POST /sponsor-requests/:requestId/resend`).
    pub async fn resend_sponsor_code(&self, request_id: &str) -> Result<Value> {
        data(
            self.client,
            "resendSponsorCode",
            &[request_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Confirms with the code the business received; the budget is held and the campaign goes live
    /// (`POST /sponsor-requests/:requestId/confirm`). Body: `code`.
    pub async fn confirm_sponsor_code(&self, request_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "confirmSponsorCode",
            &[request_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Cancels a pending business approval (`POST /sponsor-requests/:requestId/cancel`).
    pub async fn cancel_sponsor_request(&self, request_id: &str) -> Result<Value> {
        data(
            self.client,
            "cancelSponsorRequest",
            &[request_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// The budget held from the business wallet and its usage
    /// (`GET /campaigns/:campaignId/sponsor-budget`).
    pub async fn get_sponsor_budget(&self, campaign_id: &str) -> Result<Value> {
        data(
            self.client,
            "getSponsorBudget",
            &[campaign_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Raises the business-funded budget to newTotalBudgetMinor
    /// (`POST /campaigns/:campaignId/sponsor-budget/increase`). Body: `newTotalBudgetMinor`.
    pub async fn increase_sponsor_budget(
        &self,
        campaign_id: &str,
        request: &Value,
    ) -> Result<Value> {
        data(
            self.client,
            "increaseSponsorBudget",
            &[campaign_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Lowers the business-funded budget to newTotalBudgetMinor
    /// (`POST /campaigns/:campaignId/sponsor-budget/decrease`). Body: `newTotalBudgetMinor`.
    pub async fn decrease_sponsor_budget(
        &self,
        campaign_id: &str,
        request: &Value,
    ) -> Result<Value> {
        data(
            self.client,
            "decreaseSponsorBudget",
            &[campaign_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Engagement report of a campaign (`GET /campaigns/:campaignId/engagement-report`). Filters:
    /// `from`, `to`.
    pub async fn get_engagement_report(&self, campaign_id: &str, filters: &Value) -> Result<Value> {
        data(
            self.client,
            "getCampaignEngagementReport",
            &[campaign_id],
            filters,
            None,
            None,
        )
        .await
    }
    /// Requests a new total budget for a live campaign you fund yourself (not
    /// business-funded); another authorised person approves it in the panel
    /// (`POST /campaigns/:campaignId/budget-changes`). Body: `newBudgetMinor`
    /// (positive integer string, not below spent + reserved), `reason` (3-400
    /// characters). Returns `change`.
    pub async fn request_budget_change(&self, campaign_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "requestCampaignBudgetChange",
            &[campaign_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Budget change requests of a campaign and their decisions, newest
    /// first, as `changes` (`GET /campaigns/:campaignId/budget-changes`).
    /// Filters: `status` (`PENDING`, `APPLIED`, `REJECTED`, `CANCELLED`),
    /// `limit` (1-100, default 20).
    pub async fn list_budget_changes(&self, campaign_id: &str, filters: &Value) -> Result<Value> {
        data(
            self.client,
            "listCampaignBudgetChanges",
            &[campaign_id],
            filters,
            None,
            None,
        )
        .await
    }
    /// The campaign announcement: `announcement` (null without one) and
    /// `editable` (`GET /campaigns/:campaignId/announcement`).
    pub async fn get_announcement(&self, campaign_id: &str) -> Result<Value> {
        data(
            self.client,
            "getCampaignAnnouncement",
            &[campaign_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// Saves the announcement sent once when the campaign first goes live;
    /// only before that (`PUT /campaigns/:campaignId/announcement`). Body:
    /// `channels` (1-3 of `IN_APP`, `EMAIL`, `SMS`), `audience`
    /// (`CAMPAIGN_ELIGIBLE` or `SEGMENT`), `segmentId` (required with
    /// `SEGMENT`), `title` (1-160, one line), `body` (1-4000; at most 320 with
    /// `SMS`), optional `sendAt` (ISO 8601 with a time zone; sent at the later
    /// of first go-live and `sendAt`).
    pub async fn set_announcement(&self, campaign_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "setCampaignAnnouncement",
            &[campaign_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
    /// Removes the announcement; only before the campaign first goes live
    /// (`DELETE /campaigns/:campaignId/announcement`).
    pub async fn remove_announcement(&self, campaign_id: &str) -> Result<Value> {
        data(
            self.client,
            "removeCampaignAnnouncement",
            &[campaign_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }
    /// How many consenting customers the announcement would reach now:
    /// `recipients`, `byChannel`, `scanned`, `capped`. Same body as
    /// `set_announcement`; saves nothing
    /// (`POST /campaigns/:campaignId/announcement/preview`).
    pub async fn preview_announcement(&self, campaign_id: &str, request: &Value) -> Result<Value> {
        data(
            self.client,
            "previewCampaignAnnouncement",
            &[campaign_id],
            &Value::Null,
            Some(request),
            None,
        )
        .await
    }
}

impl WalletCustomerSessions<'_> {
    /// Sends the code to the pinned contact (`POST /customer-sessions`; key
    /// required): `{programId, externalCustomerId, clientInstanceId,
    /// clientLabel, locale, password?}`. `password` (the wallet password) is
    /// required when the customer is ACTIVE (signing in again, or an end user
    /// whose enrollment answered `LINKED_EXISTING`). Answer: `{challengeId,
    /// destinationMasked, deliveryChannel, expiresAt, codeLength,
    /// resendAvailableAt, passwordSetupRequired, otpPurpose}`.
    pub async fn start(
        &self,
        request: &Value,
        idempotency_key: &str,
        end_user_ip: Option<&str>,
    ) -> Result<Value> {
        call_session(
            self.client,
            "startCustomerSession",
            &Value::Null,
            Some(request),
            Some(idempotency_key),
            end_user_ip,
        )
        .await
    }
    /// Sends the same challenge's code again (`POST /customer-sessions/resend`;
    /// key optional): `{programId, externalCustomerId, clientInstanceId,
    /// challengeId, locale?}`.
    pub async fn resend(
        &self,
        request: &Value,
        idempotency_key: Option<&str>,
        end_user_ip: Option<&str>,
    ) -> Result<Value> {
        call_session(
            self.client,
            "resendCustomerSession",
            &Value::Null,
            Some(request),
            idempotency_key,
            end_user_ip,
        )
        .await
    }
    /// Consumes the code (`POST /customer-sessions/complete`; key optional):
    /// `{programId, externalCustomerId, clientInstanceId, challengeId, code,
    /// newPassword?, locale?}`; `newPassword` on first activation. Returns the
    /// tokens: store them with `portal(…).save_session(&answer)`.
    /// [`Error::WalletCustomerSessionNotIssued`] = no session was opened;
    /// start again.
    pub async fn complete(
        &self,
        request: &Value,
        idempotency_key: Option<&str>,
        end_user_ip: Option<&str>,
    ) -> Result<Value> {
        call_session(
            self.client,
            "completeCustomerSession",
            &Value::Null,
            Some(request),
            idempotency_key,
            end_user_ip,
        )
        .await
    }
    /// Rotates the tokens (`POST /customer-sessions/refresh`), signed with
    /// the key that opened the session. Re-sending a refresh token the
    /// gateway already rotated revokes the session
    /// ([`WalletCustomerSessionErrorKind::RefreshReused`](crate::WalletCustomerSessionErrorKind)).
    /// Prefer the portal, which serialises refreshes per customer.
    pub async fn refresh(&self, refresh_token: &str, end_user_ip: Option<&str>) -> Result<Value> {
        let body = json!({ "refreshToken": refresh_token });
        call_session(
            self.client,
            "refreshCustomerSession",
            &Value::Null,
            Some(&body),
            None,
            end_user_ip,
        )
        .await
    }
    /// Ends this installation's access (`DELETE /customer-sessions`, the
    /// target in the query, no body): `{programId, externalCustomerId,
    /// clientInstanceId, reason?}` (`wallet_customer_session_revoke_reason`;
    /// the gateway's default is `WALLET_DETACHED`). Idempotent:
    /// [`Error::WalletCustomerRevokeIncomplete`] = send the same call again.
    pub async fn revoke(&self, target: &Value, end_user_ip: Option<&str>) -> Result<Value> {
        call_session(
            self.client,
            "revokeCustomerSession",
            target,
            None,
            None,
            end_user_ip,
        )
        .await
    }
}

// ── Plumbing ────────────────────────────────────────────────────────────────

fn body_or_empty(request: &Value) -> Value {
    if request.is_null() {
        json!({})
    } else {
        request.clone()
    }
}

/// The complete DTOs require `operationId` in the body as well; the path wins.
async fn complete(
    client: &Client,
    route: &str,
    operation_id: &str,
    request: &Value,
    key: &str,
) -> Result<Value> {
    let mut body = object_of(
        &body_or_empty(request),
        "wallet request must be a JSON object",
    )?
    .clone();
    if body
        .get("operationId")
        .is_some_and(|given| !given.is_null() && given.as_str() != Some(operation_id))
    {
        return Err(Error::Invalid(
            "wallet operationId in the body must match the operation being completed",
        ));
    }
    body.insert("operationId".to_owned(), Value::from(operation_id));
    data(
        client,
        route,
        &[operation_id],
        &Value::Null,
        Some(&Value::Object(body)),
        Some(key),
    )
    .await
}

fn amount_of(value: &Value) -> Result<String> {
    let text = minor_text(
        value,
        true,
        "wallet amount: minor units as digit text (\"12550\" for 125.50)",
    )?;
    if text.len() > WALLET_AMOUNT_MAX_DIGITS {
        return Err(Error::Invalid("wallet amount: at most 18 digits"));
    }
    Ok(text)
}

fn checked_object(
    value: &Value,
    required: &[&str],
    optional: &[&str],
) -> Result<Map<String, Value>> {
    let object = object_of(value, "wallet request must be a JSON object")?;
    let mut plain = check_fields(object, required, optional)?;
    for field in WALLET_AMOUNT_FIELDS {
        if let Some(amount) = plain.get(*field) {
            let text = amount_of(amount)?;
            plain.insert((*field).to_owned(), Value::String(text));
        }
    }
    Ok(plain)
}

/// Checks a body against its route: known fields only, required fields
/// present, field rules, amounts as minor-unit text, nested rows element by
/// element, `customerContact`.
fn check_body(route: &Route, body: &Value) -> Result<Value> {
    let mut plain = checked_object(body, route.required, route.optional)?;
    apply_rules(wallet_route_rules(route.name), &mut plain)?;
    if let Some(contact) = plain.get("customerContact") {
        let contact = customer_contact(&plain, contact)?;
        plain.insert("customerContact".to_owned(), contact);
    }
    if route.name == "createEndUser" {
        end_user_phone(&plain)?;
    }
    if let Some((_, list, fields)) = WALLET_NESTED_FIELDS
        .iter()
        .find(|(name, _, _)| *name == route.name)
    {
        let rows = plain
            .get(*list)
            .and_then(Value::as_array)
            .filter(|rows| !rows.is_empty())
            .ok_or(Error::Invalid("wallet rows / items: a non-empty array"))?;
        let checked = rows
            .iter()
            .map(|row| checked_object(row, fields.required, fields.optional).map(Value::Object))
            .collect::<Result<Vec<_>>>()?;
        plain.insert((*list).to_owned(), Value::Array(checked));
    }
    Ok(Value::Object(plain))
}

/// One route of `WALLET_ROUTES` as a checked request.
fn build(
    route: &Route,
    params: &[&str],
    filters: &Value,
    body: Option<&Value>,
    key: Option<&str>,
) -> Result<Request> {
    let mut request = Request::new(route.http_method(), fill_path(route, params)?);
    let rules = wallet_route_rules(route.name);
    request.query = if rules.is_empty() && route.required_query.is_empty() {
        query_pairs(route.query, filters)?
    } else {
        checked_query(route, rules, filters)?
    };
    if route.has_body() && route.method != "DELETE" {
        request.body = Some(check_body(route, body.unwrap_or(&json!({})))?);
    } else if body.is_some_and(|b| !b.is_null()) {
        return Err(Error::Invalid("this wallet route takes no body"));
    }
    let optional = route.idempotency_key_optional;
    match (route.idempotency_key || (optional && key.is_some()), key) {
        (true, Some(key)) => {
            let key = key.trim();
            if !valid_wallet_key(key) {
                return Err(Error::Invalid(
                    "wallet Idempotency-Key: 1-128 printable ASCII characters",
                ));
            }
            request.idempotency_key = Some(key.to_owned());
        }
        (true, None) => {
            return Err(Error::Invalid(
                "stable Idempotency-Key required for this wallet route",
            ));
        }
        (false, Some(_)) => {
            return Err(Error::Invalid(
                "this wallet route does not take an Idempotency-Key",
            ));
        }
        (false, None) => {}
    }
    Ok(request)
}

/// Sends one route of `WALLET_ROUTES`, signed.
async fn call(
    client: &Client,
    name: &str,
    params: &[&str],
    filters: &Value,
    body: Option<&Value>,
    key: Option<&str>,
) -> Result<Response> {
    let route = find(WALLET_ROUTES, name)?;
    let request = build(route, params, filters, body, key)?;
    if route.binary {
        client.send_binary(request, IMAGE_ACCEPT).await
    } else {
        client.send(request).await
    }
}

async fn data(
    client: &Client,
    name: &str,
    params: &[&str],
    filters: &Value,
    body: Option<&Value>,
    key: Option<&str>,
) -> Result<Value> {
    Ok(unwrap(
        &call(client, name, params, filters, body, key).await?,
    ))
}

async fn page(client: &Client, name: &str, params: &[&str], filters: &Value) -> Result<CursorPage> {
    Ok(to_page(
        &call(client, name, params, filters, None, None).await?,
    ))
}

/// Sends one customer session route: a single attempt (no automatic retry
/// after a 5xx or a network error), no 401 re-authentication, the end-user IP
/// as `X-Lunixi-End-User-Ip`; a non-2xx answer is the typed session error.
pub(crate) async fn call_session(
    client: &Client,
    name: &str,
    filters: &Value,
    body: Option<&Value>,
    key: Option<&str>,
    ip: Option<&str>,
) -> Result<Value> {
    let route = find(WALLET_ROUTES, name)?;
    let request = build(route, &[], filters, body, key)?;
    let ip = ip.map(end_user_ip).transpose()?;
    let exchange = client
        .dispatch_with(
            request,
            JSON_ACCEPT,
            SendOptions {
                retry: false,
                reauth: false,
                end_user_ip: ip.as_deref(),
                ..SendOptions::default()
            },
        )
        .await?;
    let response = exchange.response;
    if (200..300).contains(&response.status) {
        if let Some(value) = &response.envelope {
            crate::money::validate_fields(value, true)?;
        }
        return Ok(unwrap(&response));
    }
    Err(super::customer_tokens::typed_error(
        response.status,
        error_code(&response).unwrap_or_else(|| "HTTP_ERROR".to_owned()),
        response.request_id.clone(),
        exchange.retry_after,
        None,
        false,
    ))
}
