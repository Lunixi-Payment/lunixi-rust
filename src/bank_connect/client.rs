//! `client.bank_connect()`: connected bank accounts, balances and
//! transactions; `pos_accounts()` for the bank's merchant (POS) records;
//! `transfers()`, `transfer_recipients()` and `fx()` for money movement.

use super::values::{
    BANK_CONNECT_BOOKED_RANGE_MAX_DAYS, BANK_CONNECT_MAX_ACCOUNT_FILTER, BANK_CONNECT_MAX_LIMIT,
    BANK_POS_TRANSACTION_RANGE_MAX_DAYS, BANK_TRANSFER_DESCRIPTION_MAX, BANK_TRANSFER_IBAN_MAX,
    BANK_TRANSFER_RECEIVER_FIELDS, BANK_TRANSFER_RECEIVER_NAME_MAX,
    BANK_TRANSFER_RECEIVER_NAME_MIN, BANK_TRANSFER_RECIPIENT_NICKNAME_MAX,
    BANK_TRANSFER_RECIPIENT_SEARCH_MAX, BANK_TRANSFER_ROUTES, bank_account_status,
    bank_connect_filters, bank_connection_status, bank_fx_order_status, bank_pos_filters,
    bank_pos_transaction_type, bank_transaction_direction, bank_transaction_type,
    bank_transfer_status,
};
use crate::{
    Client, Error, Method, Request, Response, Result,
    route_table::{
        CursorPage, fill_path, find, minor_text, new_idempotency_key, object_of, path_segment,
        require_currency, to_page, unwrap, valid_printable_key,
    },
};
use serde_json::{Map, Value};

const BASE: &str = "/api/v1/bank-connect";
const POS_BASE: &str = "/api/v1/bank-connect/pos-accounts";
const CURSOR_MAX_LENGTH: usize = 2048;

/// Bank accounts — read your connected bank accounts, balances and
/// transactions (`/api/v1/bank-connect`, product `BANK_CONNECT`;
/// `client.bank_connect()`).
///
/// Every call is signed, reads included. Scopes: `bank-connect:view` for
/// banks, connections, accounts and `request_sync`;
/// `bank-connect:transactions:view` for balances and transactions. The key
/// decides the environment (a TEST key reads only test accounts). Connecting
/// a bank happens in the Lunixi dashboard only.
///
/// A bank lists its providers (`providers[]`: `providerCode`,
/// `displayName`, `kind`, `capabilities`, `onboardingMode`, `recommended`;
/// the recommended one first) and a connection names its provider
/// (`providerCode`, `providerDisplayName`) and the status of each capability
/// (`capabilityStatus[]`: `capability`, `status`, `reason`, `since`; see
/// [`bank_capability_status`](crate::bank_capability_status)). Choosing or
/// changing the provider and turning capabilities on or off happen in the
/// Lunixi dashboard only.
///
/// Filters are JSON objects (`Value::Null` for none) checked against
/// [`BANK_CONNECT_FILTERS`](crate::BANK_CONNECT_FILTERS) before sending: an
/// unknown filter, a value outside its set, a `limit` outside 1–100, more
/// than 100 account ids, a malformed amount, `minAmountMinor` above
/// `maxAmountMinor`, `bookedTo` without `bookedFrom` or a window over 92
/// days is `Error::Invalid`. Lists are [`CursorPage`]; other answers are the
/// envelope's `data`.
pub struct BankConnect<'a> {
    client: &'a Client,
}
impl Client {
    /// Returns the bank-connect facade; no independent HTTP client is constructed.
    pub fn bank_connect(&self) -> BankConnect<'_> {
        BankConnect { client: self }
    }
}

/// Outgoing bank transfers (`bank_connect().transfers()`), on a connection
/// whose `capabilities` include `OUTGOING_TRANSFER` (409
/// `bank_connect.capability.disabled` when it is turned off). Every route needs
/// `bank-connect:transfer` and a key with an IP allowlist. With an API key
/// there is no e-mail code: `create` answers `SUBMITTED` and the transfer is
/// queued for the bank; follow it with `get` or the `bank_transfer.*`
/// webhooks. The rail (own account, same bank, FAST or EFT) is set when the
/// transfer is created; `preview` shows it beforehand. Lunixi does not check
/// the balance: the bank decides.
///
/// The receiver is exactly one of `receiverIban` (typed IBAN),
/// `recipientId` (a saved recipient, see
/// [`BankConnectTransferRecipients`]) or `receiverAccountId` (your own
/// account on the same connection: internal transfer).
pub struct BankConnectTransfers<'a> {
    client: &'a Client,
}

/// Saved recipients (`bank_connect().transfer_recipients()`,
/// `/api/v1/bank-connect/transfer-recipients`). Same scope and IP allowlist
/// rule as transfers. The full IBAN is never returned (only `ibanMasked`);
/// send money to a saved recipient with `transfers().create` and
/// `recipientId`. One recipient per IBAN and environment: creating an
/// existing IBAN is 409 `bank_connect.transfer.recipient_exists`
/// (`details.recipientId`).
pub struct BankConnectTransferRecipients<'a> {
    client: &'a Client,
}

/// POS accounts (`bank_connect().pos_accounts()`,
/// `/api/v1/bank-connect/pos-accounts`): your merchant (acquiring) records
/// at a connected bank — merchant accounts, terminals, POS transactions, the
/// value date calendar and the end-of-day summary.
///
/// These are the bank's records: every terminal of yours at the bank is
/// included. They are read only on a connection whose `capabilities`
/// include `POS_ACQUIRING`. Card numbers are masked; amounts are minor-unit
/// text; a field without a value is `null`. Scopes: `bank-connect:view` for
/// accounts, terminals and `request_sync`; `bank-connect:transactions:view`
/// for transactions, the statement and the day summary. 404
/// `bank_connect.acquiring_account.not_found` for an unknown POS account;
/// 400 `bank_connect.acquiring.range_invalid` for a range the service
/// rejects. Filters are checked against
/// [`BANK_POS_FILTERS`](crate::BANK_POS_FILTERS) before sending.
pub struct BankConnectPosAccounts<'a> {
    client: &'a Client,
}

/// Currency exchange between two of your accounts on one connection
/// (`bank_connect().fx()`), on a connection whose `capabilities` include
/// `FX_EXCHANGE` (409 `bank_connect.capability.disabled` when it is turned
/// off): `list_rates` → `create_quote` → `create_order` before
/// `quote.expiresAt`. There is no webhook for exchange orders.
pub struct BankConnectFx<'a> {
    client: &'a Client,
}

impl<'a> BankConnect<'a> {
    /// Outgoing transfers (`bank-connect:transfer`).
    pub fn transfers(&self) -> BankConnectTransfers<'a> {
        BankConnectTransfers {
            client: self.client,
        }
    }
    /// Saved transfer recipients (`bank-connect:transfer`).
    pub fn transfer_recipients(&self) -> BankConnectTransferRecipients<'a> {
        BankConnectTransferRecipients {
            client: self.client,
        }
    }
    /// Currency exchange (`bank-connect:transfer`).
    pub fn fx(&self) -> BankConnectFx<'a> {
        BankConnectFx {
            client: self.client,
        }
    }
    /// POS accounts: the bank's merchant records (`POS_ACQUIRING`).
    pub fn pos_accounts(&self) -> BankConnectPosAccounts<'a> {
        BankConnectPosAccounts {
            client: self.client,
        }
    }
}

impl BankConnect<'_> {
    /// The bank catalogue: whether each bank can be connected and what is
    /// read from it (`GET /banks`; `limit`, `cursor`).
    pub async fn list_banks(&self, filters: &Value) -> Result<CursorPage> {
        self.page("/banks", filters, "listBanks").await
    }
    /// Your bank connections, newest first (`GET /connections`; `status` one
    /// value or a list, `bankId`).
    pub async fn list_connections(&self, filters: &Value) -> Result<CursorPage> {
        self.page("/connections", filters, "listConnections").await
    }
    /// One connection; 404 `bank_connect.connection.not_found` for an unknown one.
    pub async fn get_connection(&self, connection_id: &str) -> Result<Value> {
        let path = format!("/connections/{}", path_segment(connection_id)?);
        Ok(unwrap(&self.read(&path, vec![]).await?))
    }
    /// Your connected accounts, newest first, each with its data `freshness`
    /// (`GET /accounts`; `connectionId`, `bankId`, `currency`, `status`).
    pub async fn list_accounts(&self, filters: &Value) -> Result<CursorPage> {
        self.page("/accounts", filters, "listAccounts").await
    }
    /// One account; 404 `bank_connect.account.not_found` for an unknown one.
    pub async fn get_account(&self, account_id: &str) -> Result<Value> {
        let path = format!("/accounts/{}", path_segment(account_id)?);
        Ok(unwrap(&self.read(&path, vec![]).await?))
    }
    /// Asks for a fresh read of the account from the bank
    /// (`POST /accounts/{accountId}/sync`, HTTP 202). It never reads earlier
    /// than the bank's minimum interval (`SCHEDULED` with `scheduledAt`).
    /// 409 `bank_connect.connection.not_active` unless the connection is
    /// `ACTIVE` or `DEGRADED`; 429 `RATE_LIMITED` when the key sent too many
    /// sync requests in the last minute.
    pub async fn request_sync(&self, account_id: &str) -> Result<Value> {
        let path = format!("{BASE}/accounts/{}/sync", path_segment(account_id)?);
        let response = self.client.send(Request::new(Method::POST, path)).await?;
        Ok(unwrap(&response))
    }
    /// The latest balance of each account (`GET /balances`; `accountId` one
    /// id or a list of at most 100, `currency`).
    pub async fn list_balances(&self, filters: &Value) -> Result<CursorPage> {
        self.page("/balances", filters, "listBalances").await
    }
    /// Transactions, newest recorded first (`GET /transactions`).
    /// `bookedFrom` (inclusive) / `bookedTo` (exclusive) filter on the bank
    /// date: ISO 8601 with a time zone, at most 92 days apart; `bookedTo`
    /// needs `bookedFrom`. `minAmountMinor` / `maxAmountMinor` are inclusive
    /// minor-unit text. `direction`, `canonicalType` (one or a list).
    pub async fn list_transactions(&self, filters: &Value) -> Result<CursorPage> {
        let query = build_query(filters, "listTransactions")?;
        check_booked_range(&query)?;
        let amount = |name: &str| {
            query
                .iter()
                .find(|(key, _)| key == name)
                .and_then(|(_, value)| value.parse::<i64>().ok())
        };
        if let (Some(min), Some(max)) = (amount("minAmountMinor"), amount("maxAmountMinor"))
            && min > max
        {
            return Err(Error::Invalid(
                "bank-connect minAmountMinor must not be greater than maxAmountMinor",
            ));
        }
        Ok(to_page(&self.read("/transactions", query).await?))
    }
    /// One transaction with its detail fields (`balanceAfterMinor`, `documentNo`, `bank`).
    pub async fn get_transaction(&self, transaction_id: &str) -> Result<Value> {
        let path = format!("/transactions/{}", path_segment(transaction_id)?);
        Ok(unwrap(&self.read(&path, vec![]).await?))
    }

    async fn read(&self, path: &str, query: Vec<(String, String)>) -> Result<Response> {
        let mut request = Request::new(Method::GET, format!("{BASE}{path}"));
        request.query = query;
        self.client.send(request).await
    }

    async fn page(&self, path: &str, filters: &Value, route: &str) -> Result<CursorPage> {
        let query = build_query(filters, route)?;
        Ok(to_page(&self.read(path, query).await?))
    }
}

impl BankConnectTransfers<'_> {
    /// A new `Idempotency-Key` (UUID v4). Store it with your payout first to
    /// retry safely across processes.
    pub fn new_idempotency_key() -> String {
        new_idempotency_key()
    }
    /// Payment purpose codes the bank accepts on this connection
    /// (`GET /transfer-purposes`): `{items: [{code, name, order}]}`.
    pub async fn list_purposes(&self, connection_id: &str) -> Result<Value> {
        let query = vec![("connectionId".to_owned(), id_text(connection_id)?)];
        let response =
            route_call(self.client, "listTransferPurposes", &[], query, None, None).await?;
        Ok(unwrap(&response))
    }
    /// Route preview (`POST /transfers/preview`): `{rail, arrival,
    /// receiverBank, receiverIbanMasked, ownAccount, fastStatus, notes}`
    /// ([`bank_transfer_arrival`](crate::bank_transfer_arrival),
    /// [`bank_fast_status`](crate::bank_fast_status),
    /// [`bank_transfer_preview_note`](crate::bank_transfer_preview_note)).
    /// Stores nothing and sends nothing to the bank. `request`: `accountId`,
    /// `amountMinor`, exactly one receiver field (`receiverIban` |
    /// `recipientId` | `receiverAccountId`), optional `currency`. `rail`
    /// `UNKNOWN`: the bank offers no preview; the transfer can still be
    /// sent. `create` applies the same rule (`transfer.plannedRail`).
    pub async fn preview(&self, request: &Value) -> Result<Value> {
        let mut body = check_body("previewTransfer", request)?;
        check_receiver(&mut body)?;
        check_currency(&mut body)?;
        let response = route_call(
            self.client,
            "previewTransfer",
            &[],
            vec![],
            Some(Value::Object(body)),
            None,
        )
        .await?;
        Ok(unwrap(&response))
    }
    /// Creates an outgoing transfer (`POST /transfers`, HTTP 201):
    /// `{transfer, stepUp, replayed}`; the transfer carries `plannedRail`,
    /// `railFallbackFrom` (`FAST` when FAST was definitively rejected and
    /// the transfer was resent via EFT), `recipientId` and
    /// `receiverAccountId`. `request`: `accountId`, exactly one receiver —
    /// `receiverIban` (TR IBAN, at most 42 characters), `recipientId` (a
    /// saved recipient) or `receiverAccountId` (your own account, internal
    /// transfer) —, `receiverName` (2–140 characters; required with
    /// `receiverIban`, otherwise the saved / account name is used when left
    /// out), `amountMinor` (positive minor-unit text, `"150075"` = 1,500.75
    /// TRY), optional `currency`, `paymentPurpose` (a code from
    /// `list_purposes`), `description` (at most 140) and `saveRecipient`
    /// (`{nickname?}`: save the receiver once the bank accepts the transfer;
    /// ignored with `receiverAccountId`).
    ///
    /// `idempotency_key` (8–200 printable ASCII) is a new UUID for `None`;
    /// the request is retried (`Config::max_retries`) after a network error
    /// or a 5xx with the same key and body. The same key with the same body
    /// answers the existing transfer with `replayed: true`; the key used is
    /// in `transfer.idempotencyKey`.
    pub async fn create(&self, request: &Value, idempotency_key: Option<&str>) -> Result<Value> {
        let mut body = check_body("createTransfer", request)?;
        check_transfer_body(&mut body)?;
        let key = key_for(idempotency_key)?;
        let response = route_call(
            self.client,
            "createTransfer",
            &[],
            vec![],
            Some(Value::Object(body)),
            Some(key),
        )
        .await?;
        Ok(unwrap(&response))
    }
    /// Transfers, newest first (`GET /transfers`): `accountId`, `status` (one
    /// or a list of [`bank_transfer_status`]), `createdFrom` (inclusive) /
    /// `createdTo` (exclusive), `limit` 1–100, `cursor`.
    pub async fn list(&self, filters: &Value) -> Result<CursorPage> {
        let query = transfer_query(filters, "listTransfers")?;
        let response = route_call(self.client, "listTransfers", &[], query, None, None).await?;
        Ok(to_page(&response))
    }
    /// One transfer; 404 `bank_connect.transfer.not_found` for an unknown id.
    pub async fn get(&self, transfer_id: &str) -> Result<Value> {
        let response = route_call(
            self.client,
            "getTransfer",
            &[transfer_id],
            vec![],
            None,
            None,
        )
        .await?;
        Ok(unwrap(&response))
    }
}

impl BankConnectTransferRecipients<'_> {
    /// Saved recipients, newest first (`GET /transfer-recipients`): `q`
    /// (1–64 characters; name, nickname or bank name), `limit` 1–100,
    /// `cursor`.
    pub async fn list(&self, filters: &Value) -> Result<CursorPage> {
        let query = transfer_query(filters, "listTransferRecipients")?;
        let response = route_call(
            self.client,
            "listTransferRecipients",
            &[],
            query,
            None,
            None,
        )
        .await?;
        Ok(to_page(&response))
    }
    /// Adds a recipient (`POST /transfer-recipients`, HTTP 201): `iban` (TR
    /// IBAN), `name` (2–140 characters), optional `nickname` (at most 64).
    pub async fn create(&self, request: &Value) -> Result<Value> {
        let mut body = check_body("createTransferRecipient", request)?;
        if let Some(name) = body.get("name") {
            let name = check_name(name, "bank transfer recipient name: 2-140 characters")?;
            body.insert("name".to_owned(), Value::String(name));
        }
        if let Some(nickname) = body.get("nickname") {
            let nickname = check_nickname(nickname)?;
            body.insert("nickname".to_owned(), Value::String(nickname));
        }
        let response = route_call(
            self.client,
            "createTransferRecipient",
            &[],
            vec![],
            Some(Value::Object(body)),
            None,
        )
        .await?;
        Ok(unwrap(&response))
    }
    /// Changes `name` and/or `nickname` (`PATCH
    /// /transfer-recipients/{recipientId}`); the IBAN cannot change.
    /// `nickname: ""` removes the nickname (sent as is); `null` leaves a
    /// field out.
    pub async fn update(&self, recipient_id: &str, changes: &Value) -> Result<Value> {
        let object = object_of(
            changes,
            "updateTransferRecipient changes must be a JSON object",
        )?;
        if object.keys().any(|key| key != "name" && key != "nickname") {
            return Err(Error::Invalid(
                "updateTransferRecipient accepts only name and nickname",
            ));
        }
        let mut body = Map::new();
        if let Some(name) = object.get("name").filter(|value| !value.is_null()) {
            let name = check_name(name, "bank transfer recipient name: 2-140 characters")?;
            body.insert("name".to_owned(), Value::String(name));
        }
        if let Some(nickname) = object.get("nickname").filter(|value| !value.is_null()) {
            body.insert(
                "nickname".to_owned(),
                Value::String(check_nickname(nickname)?),
            );
        }
        if body.is_empty() {
            return Err(Error::Invalid(
                "updateTransferRecipient needs name or nickname",
            ));
        }
        let response = route_call(
            self.client,
            "updateTransferRecipient",
            &[recipient_id],
            vec![],
            Some(Value::Object(body)),
            None,
        )
        .await?;
        Ok(unwrap(&response))
    }
    /// Removes a recipient (`DELETE /transfer-recipients/{recipientId}`);
    /// past transfers are not affected and the IBAN can be added again.
    /// Answers `{deleted: true}`.
    pub async fn delete(&self, recipient_id: &str) -> Result<Value> {
        let response = route_call(
            self.client,
            "deleteTransferRecipient",
            &[recipient_id],
            vec![],
            None,
            None,
        )
        .await?;
        Ok(unwrap(&response))
    }
}

impl BankConnectPosAccounts<'_> {
    /// Your POS accounts (`GET /pos-accounts`; `connectionId`, `limit`,
    /// `cursor`).
    pub async fn list_accounts(&self, filters: &Value) -> Result<CursorPage> {
        let query = pos_query(filters, "listPosAccounts")?;
        Ok(to_page(&self.read(String::new(), query).await?))
    }
    /// One POS account.
    pub async fn get_account(&self, pos_account_id: &str) -> Result<Value> {
        let path = pos_account_path(pos_account_id)?;
        Ok(unwrap(&self.read(path, vec![]).await?))
    }
    /// The terminals of a POS account (`GET /pos-accounts/{id}/terminals`;
    /// `limit`, `cursor`).
    pub async fn list_terminals(
        &self,
        pos_account_id: &str,
        filters: &Value,
    ) -> Result<CursorPage> {
        let path = format!("{}/terminals", pos_account_path(pos_account_id)?);
        let query = pos_query(filters, "listPosTerminals")?;
        Ok(to_page(&self.read(path, query).await?))
    }
    /// POS transactions (`GET /pos-accounts/{id}/transactions`, scope
    /// `bank-connect:transactions:view`). `from` (inclusive) / `to`
    /// (exclusive) filter on the transaction time: ISO 8601 with a time
    /// zone, at most 92 days apart; without them the last 30 days. `type`
    /// one [`bank_pos_transaction_type`](crate::bank_pos_transaction_type)
    /// value or a list; `cardBrand` (VISA, MASTERCARD, TROY, AMEX);
    /// `minAmountMinor` / `maxAmountMinor` inclusive, non-negative
    /// minor-unit text; `provisional` `true` only intraday rows, `false`
    /// only final ones; `terminalId`, `limit`, `cursor`.
    pub async fn list_transactions(
        &self,
        pos_account_id: &str,
        filters: &Value,
    ) -> Result<CursorPage> {
        let path = format!("{}/transactions", pos_account_path(pos_account_id)?);
        let query = pos_query(filters, "listPosTransactions")?;
        check_pos_ranges(&query)?;
        Ok(to_page(&self.read(path, query).await?))
    }
    /// The value date calendar (`GET /pos-accounts/{id}/statement`, scope
    /// `bank-connect:transactions:view`): amounts to be credited per value
    /// date (gross, commission, service fee, net), oldest value date first.
    /// `from` / `to` are `YYYY-MM-DD` value dates, both inclusive; without
    /// `from` today, without `to` 60 days after today. `terminalId`,
    /// `limit`, `cursor`.
    pub async fn list_statement(
        &self,
        pos_account_id: &str,
        filters: &Value,
    ) -> Result<CursorPage> {
        let path = format!("{}/statement", pos_account_path(pos_account_id)?);
        let query = pos_query(filters, "listPosStatement")?;
        Ok(to_page(&self.read(path, query).await?))
    }
    /// End-of-day status and totals of one day (`GET
    /// /pos-accounts/{id}/days/{businessDate}`; `YYYY-MM-DD`, Turkey time;
    /// scope `bank-connect:transactions:view`). `status` is a
    /// [`bank_pos_day_status`](crate::bank_pos_day_status) value.
    pub async fn get_day_summary(
        &self,
        pos_account_id: &str,
        business_date: &str,
    ) -> Result<Value> {
        let day = pos_day(business_date)?;
        let path = format!("{}/days/{day}", pos_account_path(pos_account_id)?);
        Ok(unwrap(&self.read(path, vec![]).await?))
    }
    /// Brings the intraday read forward (`POST /pos-accounts/{id}/sync`, no
    /// body): `{acquiringAccountId, syncStatus, scheduledAt, coalesced}`.
    /// `SCHEDULED` with `scheduledAt` when the bank's read interval has not
    /// passed; a request while one is waiting joins it (`coalesced: true`).
    pub async fn request_sync(&self, pos_account_id: &str) -> Result<Value> {
        let path = format!("{POS_BASE}{}/sync", pos_account_path(pos_account_id)?);
        let response = self.client.send(Request::new(Method::POST, path)).await?;
        Ok(unwrap(&response))
    }

    async fn read(&self, path: String, query: Vec<(String, String)>) -> Result<Response> {
        let mut request = Request::new(Method::GET, format!("{POS_BASE}{path}"));
        request.query = query;
        self.client.send(request).await
    }
}

impl BankConnectFx<'_> {
    /// Current rates on the connection (`GET /fx/rates`):
    /// `{items, refreshSeconds, fetchedAt}`; rates are decimal text.
    pub async fn list_rates(&self, connection_id: &str) -> Result<Value> {
        let query = vec![("connectionId".to_owned(), id_text(connection_id)?)];
        let response = route_call(self.client, "listFxRates", &[], query, None, None).await?;
        Ok(unwrap(&response))
    }
    /// Quotes an exchange (`POST /fx/quotes`, HTTP 201): `sourceAccountId`
    /// (you sell from it), `targetAccountId` (you buy into it) and exactly
    /// one of `sourceAmountMinor` / `targetAmountMinor` (positive minor-unit
    /// text). Nothing is booked.
    pub async fn create_quote(&self, request: &Value) -> Result<Value> {
        let body = check_body("createFxQuote", request)?;
        if body.contains_key("sourceAmountMinor") == body.contains_key("targetAmountMinor") {
            return Err(Error::Invalid(
                "createFxQuote takes exactly one of sourceAmountMinor and targetAmountMinor",
            ));
        }
        if body.get("sourceAccountId") == body.get("targetAccountId") {
            return Err(Error::Invalid("createFxQuote needs two different accounts"));
        }
        let response = route_call(
            self.client,
            "createFxQuote",
            &[],
            vec![],
            Some(Value::Object(body)),
            None,
        )
        .await?;
        Ok(unwrap(&response))
    }
    /// Executes a quote (`POST /fx/orders`, HTTP 201): `{order, replayed}`.
    /// `request`: `quoteId`, optional `description` (at most 140
    /// characters). Same key rule as `transfers().create`. 409
    /// `bank_connect.fx.quote_expired` / `quote_used`: ask for a new quote.
    pub async fn create_order(
        &self,
        request: &Value,
        idempotency_key: Option<&str>,
    ) -> Result<Value> {
        let body = check_body("createFxOrder", request)?;
        if let Some(description) = body.get("description") {
            check_description(description)?;
        }
        let key = key_for(idempotency_key)?;
        let response = route_call(
            self.client,
            "createFxOrder",
            &[],
            vec![],
            Some(Value::Object(body)),
            Some(key),
        )
        .await?;
        Ok(unwrap(&response))
    }
    /// Exchange orders, newest first (`GET /fx/orders`): `status` (one or a
    /// list of [`bank_fx_order_status`]), `limit`, `cursor`.
    pub async fn list_orders(&self, filters: &Value) -> Result<CursorPage> {
        let query = transfer_query(filters, "listFxOrders")?;
        let response = route_call(self.client, "listFxOrders", &[], query, None, None).await?;
        Ok(to_page(&response))
    }
    /// One exchange order; 404 `bank_connect.fx.order_not_found` for an unknown id.
    pub async fn get_order(&self, order_id: &str) -> Result<Value> {
        let response =
            route_call(self.client, "getFxOrder", &[order_id], vec![], None, None).await?;
        Ok(unwrap(&response))
    }
}

// ── Transfer routes ─────────────────────────────────────────────────────────

async fn route_call(
    client: &Client,
    name: &str,
    params: &[&str],
    query: Vec<(String, String)>,
    body: Option<Value>,
    key: Option<String>,
) -> Result<Response> {
    let route = find(BANK_TRANSFER_ROUTES, name)?;
    let mut request = Request::new(route.http_method(), fill_path(route, params)?);
    request.query = query;
    request.body = body;
    request.idempotency_key = key;
    client.send(request).await
}

/// A caller's key is checked (never trimmed); `None` or `""` gets a new UUID v4.
fn key_for(key: Option<&str>) -> Result<String> {
    match key {
        None | Some("") => Ok(new_idempotency_key()),
        Some(key) if valid_printable_key(key) => Ok(key.to_owned()),
        Some(_) => Err(Error::Invalid(
            "bank transfer Idempotency-Key: 8-200 printable ASCII characters without spaces",
        )),
    }
}

const AMOUNT_FIELDS: &[&str] = &["amountMinor", "sourceAmountMinor", "targetAmountMinor"];

/// Whitelists the body against the route: unknown or missing fields fail
/// before sending; `null` and `""` leave a field out; amounts are positive
/// minor-unit text; required text fields are trimmed.
fn check_body(name: &str, request: &Value) -> Result<Map<String, Value>> {
    let route = find(BANK_TRANSFER_ROUTES, name)?;
    let object = object_of(request, "bank transfer request must be a JSON object")?;
    let mut body = Map::new();
    for (key, value) in object {
        if value.is_null() || value.as_str() == Some("") {
            continue;
        }
        if !route.accepts(key) {
            return Err(Error::Invalid(
                "bank transfer request field not accepted (the gateway rejects unknown fields with 400)",
            ));
        }
        let checked = if AMOUNT_FIELDS.contains(&key.as_str()) {
            Value::String(minor_text(
                value,
                true,
                "bank transfer amount: positive minor-unit text",
            )?)
        } else {
            value.clone()
        };
        body.insert(key.clone(), checked);
    }
    for key in route.required {
        let Some(value) = body.get(*key) else {
            return Err(Error::Invalid("required bank transfer field missing"));
        };
        if !AMOUNT_FIELDS.contains(key) {
            let text = value
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .ok_or(Error::Invalid(
                    "bank transfer field must be a non-empty string",
                ))?
                .to_owned();
            body.insert((*key).to_owned(), Value::String(text));
        }
    }
    Ok(body)
}

/// Exactly one of `receiverIban` / `recipientId` / `receiverAccountId` (the
/// gateway answers 400 `receiver.exactly_one_required`), sent trimmed;
/// returns its name.
fn check_receiver(body: &mut Map<String, Value>) -> Result<&'static str> {
    let given: Vec<&'static str> = BANK_TRANSFER_RECEIVER_FIELDS
        .iter()
        .copied()
        .filter(|key| body.contains_key(*key))
        .collect();
    let &[field] = given.as_slice() else {
        return Err(Error::Invalid(
            "bank transfer receiver: exactly one of receiverIban, recipientId, receiverAccountId",
        ));
    };
    let text = body
        .get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or(Error::Invalid(
            "bank transfer receiver must be a non-empty string",
        ))?
        .to_owned();
    if field == "receiverIban" && text.chars().count() > BANK_TRANSFER_IBAN_MAX {
        return Err(Error::Invalid(
            "bank transfer receiverIban: at most 42 characters",
        ));
    }
    body.insert(field.to_owned(), Value::String(text));
    Ok(field)
}

fn check_currency(body: &mut Map<String, Value>) -> Result<()> {
    if body.contains_key("currency") {
        let currency = require_currency(
            body.get("currency"),
            "bank transfer currency: an ISO 4217 code such as TRY",
        )?;
        body.insert("currency".to_owned(), Value::String(currency));
    }
    Ok(())
}

/// Non-empty text of 2–140 characters, trimmed.
fn check_name(value: &Value, message: &'static str) -> Result<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|name| {
            (BANK_TRANSFER_RECEIVER_NAME_MIN..=BANK_TRANSFER_RECEIVER_NAME_MAX)
                .contains(&name.chars().count())
        })
        .map(str::to_owned)
        .ok_or(Error::Invalid(message))
}

/// Text of at most 64 characters, trimmed (`""` removes the nickname on
/// `update`).
fn check_nickname(value: &Value) -> Result<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|nickname| nickname.chars().count() <= BANK_TRANSFER_RECIPIENT_NICKNAME_MAX)
        .map(str::to_owned)
        .ok_or(Error::Invalid(
            "bank transfer recipient nickname: a string of at most 64 characters",
        ))
}

/// `saveRecipient`: an object with an optional `nickname`; an absent or
/// `""` nickname is sent as `{}`.
fn save_recipient(value: &Value) -> Result<Value> {
    let message = "bank transfer saveRecipient: an object with an optional nickname";
    let object = value.as_object().ok_or(Error::Invalid(message))?;
    if object.keys().any(|key| key != "nickname") {
        return Err(Error::Invalid(message));
    }
    let mut out = Map::new();
    if let Some(nickname) = object
        .get("nickname")
        .filter(|nickname| !nickname.is_null() && nickname.as_str() != Some(""))
    {
        out.insert(
            "nickname".to_owned(),
            Value::String(check_nickname(nickname)?),
        );
    }
    Ok(Value::Object(out))
}

fn check_transfer_body(body: &mut Map<String, Value>) -> Result<()> {
    let receiver = check_receiver(body)?;
    if receiver == "receiverIban" && !body.contains_key("receiverName") {
        return Err(Error::Invalid(
            "bank transfer receiverName is required with receiverIban",
        ));
    }
    if let Some(name) = body.get("receiverName") {
        let name = check_name(name, "bank transfer receiverName: 2-140 characters")?;
        body.insert("receiverName".to_owned(), Value::String(name));
    }
    if let Some(save) = body.get("saveRecipient") {
        let save = save_recipient(save)?;
        body.insert("saveRecipient".to_owned(), save);
    }
    check_currency(body)?;
    if let Some(purpose) = body.get("paymentPurpose") {
        let valid = purpose.as_str().is_some_and(|code| {
            (1..=64).contains(&code.len())
                && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        });
        if !valid {
            return Err(Error::Invalid(
                "bank transfer paymentPurpose: a code from list_purposes (letters, digits, underscore; at most 64)",
            ));
        }
    }
    if let Some(description) = body.get("description") {
        check_description(description)?;
    }
    Ok(())
}

fn check_description(value: &Value) -> Result<()> {
    if value
        .as_str()
        .is_some_and(|text| text.chars().count() <= BANK_TRANSFER_DESCRIPTION_MAX)
    {
        Ok(())
    } else {
        Err(Error::Invalid(
            "bank transfer description: a string of at most 140 characters",
        ))
    }
}

fn id_text(value: &str) -> Result<String> {
    let id = value.trim();
    if id.is_empty() {
        Err(Error::Invalid("bank-connect id (a non-empty string)"))
    } else {
        Ok(id.to_owned())
    }
}

/// Filters of `list` / `list_orders` / recipient `list`, checked against the
/// route's query fields.
fn transfer_query(filters: &Value, route: &str) -> Result<Vec<(String, String)>> {
    let allowed = find(BANK_TRANSFER_ROUTES, route)?.query;
    let statuses = if route == "listFxOrders" {
        bank_fx_order_status::ALL
    } else {
        bank_transfer_status::ALL
    };
    pick(filters, allowed, |key, value| match key {
        "status" => list_of(value, statuses, "bank transfer status filter"),
        "accountId" => text_of(value).and_then(|text| id_text(&text)),
        "createdFrom" | "createdTo" => text_of(value),
        "q" => value
            .as_str()
            .map(str::trim)
            .filter(|q| !q.is_empty() && q.chars().count() <= BANK_TRANSFER_RECIPIENT_SEARCH_MAX)
            .map(str::to_owned)
            .ok_or(Error::Invalid("bank transfer recipient q: 1-64 characters")),
        other => common_filter(other, value),
    })
}

// ── POS account filters ─────────────────────────────────────────────────────

fn pos_account_path(pos_account_id: &str) -> Result<String> {
    Ok(format!("/{}", path_segment(pos_account_id)?))
}

fn pos_query(filters: &Value, route: &str) -> Result<Vec<(String, String)>> {
    let allowed = bank_pos_filters(route).ok_or(Error::Invalid("POS account route"))?;
    let statement = route == "listPosStatement";
    pick(filters, allowed, |key, value| match key {
        "connectionId" | "terminalId" => text_of(value).and_then(|text| id_text(&text)),
        "from" | "to" if statement => value
            .as_str()
            .ok_or(Error::Invalid("POS statement date: YYYY-MM-DD"))
            .and_then(pos_day),
        "from" | "to" => text_of(value),
        "type" => list_of(
            value,
            bank_pos_transaction_type::ALL,
            "POS transaction type filter",
        ),
        "cardBrand" => value
            .as_str()
            .map(str::trim)
            .filter(|brand| {
                (1..=16).contains(&brand.len()) && brand.bytes().all(|b| b.is_ascii_alphabetic())
            })
            .map(str::to_owned)
            .ok_or(Error::Invalid(
                "POS cardBrand filter: a card brand such as VISA, MASTERCARD, TROY or AMEX",
            )),
        "minAmountMinor" | "maxAmountMinor" => minor_text(
            value,
            false,
            "POS amount filter: minor-unit text (0 or more)",
        ),
        "provisional" => value
            .as_bool()
            .map(|flag| flag.to_string())
            .ok_or(Error::Invalid("POS provisional filter: true or false")),
        other => common_filter(other, value),
    })
}

/// A `YYYY-MM-DD` date, trimmed.
fn pos_day(value: &str) -> Result<String> {
    let day = value.trim();
    let valid = day.len() == 10
        && day.bytes().enumerate().all(|(index, b)| {
            if index == 4 || index == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        });
    if valid {
        Ok(day.to_owned())
    } else {
        Err(Error::Invalid("POS date: YYYY-MM-DD"))
    }
}

/// When both parse, `from <= to` and at most 92 days apart;
/// `minAmountMinor <= maxAmountMinor`.
fn check_pos_ranges(query: &[(String, String)]) -> Result<()> {
    let get = |name: &str| {
        query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    let parse = |text: Option<&str>| text.and_then(crate::timestamp::parse_rfc3339);
    if let (Some(from), Some(to)) = (parse(get("from")), parse(get("to"))) {
        if from > to {
            return Err(Error::Invalid("POS from must not be after to"));
        }
        if to.duration_since(from).map_or(0, |span| span.as_secs())
            > BANK_POS_TRANSACTION_RANGE_MAX_DAYS as u64 * 86_400
        {
            return Err(Error::Invalid("POS from and to: at most 92 days apart"));
        }
    }
    let amount = |name: &str| get(name).and_then(|value| value.parse::<i64>().ok());
    if let (Some(min), Some(max)) = (amount("minAmountMinor"), amount("maxAmountMinor"))
        && min > max
    {
        return Err(Error::Invalid(
            "POS minAmountMinor must not be greater than maxAmountMinor",
        ));
    }
    Ok(())
}

// ── Bank-account filters ────────────────────────────────────────────────────

fn build_query(filters: &Value, route: &str) -> Result<Vec<(String, String)>> {
    let allowed = bank_connect_filters(route).ok_or(Error::Invalid("bank-connect route"))?;
    pick(filters, allowed, |key, value| match key {
        "status" if route == "listAccounts" => one_of(
            value,
            bank_account_status::ALL,
            "bank account status filter",
        ),
        "status" => list_of(
            value,
            bank_connection_status::ALL,
            "bank connection status filter",
        ),
        "direction" => one_of(
            value,
            bank_transaction_direction::ALL,
            "bank transaction direction filter",
        ),
        "canonicalType" => list_of(
            value,
            bank_transaction_type::ALL,
            "bank transaction canonicalType filter",
        ),
        "accountId" => account_ids(value),
        "bankId" | "connectionId" => text_of(value).and_then(|text| id_text(&text)),
        "currency" => require_currency(
            Some(value),
            "bank-connect currency: an ISO 4217 code such as TRY",
        ),
        "bookedFrom" | "bookedTo" => text_of(value),
        "minAmountMinor" | "maxAmountMinor" => minor_text(
            value,
            false,
            "bank-connect amount filter: minor-unit text (0 or more)",
        ),
        other => common_filter(other, value),
    })
}

/// Reads the allowed filters in order; `null`, `""` and `[]` leave a filter
/// out; an unknown filter is refused.
fn pick(
    filters: &Value,
    allowed: &[&str],
    value_of: impl Fn(&str, &Value) -> Result<String>,
) -> Result<Vec<(String, String)>> {
    if filters.is_null() {
        return Ok(vec![]);
    }
    let object = object_of(filters, "bank-connect filters must be a JSON object")?;
    if object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(Error::Invalid(
            "unknown bank-connect filter (the gateway rejects unknown query fields with 400)",
        ));
    }
    let mut query = vec![];
    for key in allowed {
        let Some(value) = object.get(*key) else {
            continue;
        };
        let empty = match value {
            Value::Null => true,
            Value::String(text) => text.is_empty(),
            Value::Array(list) => list.is_empty(),
            _ => false,
        };
        if !empty {
            query.push(((*key).to_owned(), value_of(key, value)?));
        }
    }
    Ok(query)
}

fn common_filter(key: &str, value: &Value) -> Result<String> {
    match key {
        "limit" => value
            .as_i64()
            .filter(|n| (1..=BANK_CONNECT_MAX_LIMIT).contains(n))
            .map(|n| n.to_string())
            .ok_or(Error::Invalid(
                "bank-connect limit: an integer from 1 to 100",
            )),
        "cursor" => value
            .as_str()
            .filter(|cursor| cursor.len() <= CURSOR_MAX_LENGTH)
            .map(str::to_owned)
            .ok_or(Error::Invalid(
                "bank-connect cursor: the nextCursor of the previous page, unchanged",
            )),
        _ => Err(Error::Invalid("unknown bank-connect filter")),
    }
}

fn text_of(value: &Value) -> Result<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .ok_or(Error::Invalid(
            "bank-connect filter must be a non-empty string",
        ))
}

fn one_of(value: &Value, allowed: &[&str], message: &'static str) -> Result<String> {
    value
        .as_str()
        .filter(|text| allowed.contains(text))
        .map(str::to_owned)
        .ok_or(Error::Invalid(message))
}

/// One value or a list, sent comma-separated.
fn list_of(value: &Value, allowed: &[&str], message: &'static str) -> Result<String> {
    let values = match value {
        Value::Array(list) => list.iter().collect::<Vec<_>>(),
        other => vec![other],
    };
    let checked = values
        .into_iter()
        .map(|entry| one_of(entry, allowed, message))
        .collect::<Result<Vec<_>>>()?;
    Ok(checked.join(","))
}

fn account_ids(value: &Value) -> Result<String> {
    let values = match value {
        Value::Array(list) => list.iter().collect::<Vec<_>>(),
        other => vec![other],
    };
    if values.len() > BANK_CONNECT_MAX_ACCOUNT_FILTER {
        return Err(Error::Invalid(
            "bank-connect accountId: at most 100 account ids",
        ));
    }
    let ids = values
        .into_iter()
        .map(|entry| {
            entry
                .as_str()
                .map(str::trim)
                .filter(|id| !id.is_empty() && !id.contains(','))
                .map(str::to_owned)
                .ok_or(Error::Invalid(
                    "bank-connect accountId: account ids (strings without commas)",
                ))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(ids.join(","))
}

/// `bookedTo` needs `bookedFrom`; when both parse, `bookedFrom <= bookedTo`
/// and at most 92 days apart.
fn check_booked_range(query: &[(String, String)]) -> Result<()> {
    let get = |name: &str| {
        query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    let (from, to) = (get("bookedFrom"), get("bookedTo"));
    if to.is_some() && from.is_none() {
        return Err(Error::Invalid(
            "bank-connect bookedTo needs bookedFrom (a window without a start is unbounded)",
        ));
    }
    let parse = |text: Option<&str>| text.and_then(crate::timestamp::parse_rfc3339);
    if let (Some(from), Some(to)) = (parse(from), parse(to)) {
        if from > to {
            return Err(Error::Invalid(
                "bank-connect bookedFrom must not be after bookedTo",
            ));
        }
        if to.duration_since(from).map_or(0, |span| span.as_secs())
            > BANK_CONNECT_BOOKED_RANGE_MAX_DAYS as u64 * 86_400
        {
            return Err(Error::Invalid(
                "bank-connect bookedFrom and bookedTo: at most 92 days apart",
            ));
        }
    }
    Ok(())
}
