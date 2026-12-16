<p align="center">
  <a href="https://lunixi.com"><picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/lunixi-logo-dark.svg">
    <img src=".github/assets/lunixi-logo.svg" alt="Lunixi" height="64">
  </picture></a>
</p>

# Lunixi Rust SDK

**Version 1.0.2 uses canonical minor-unit strings for money.** This is a breaking change from 0.x; update request and response handling together. See [migration](MIGRATION-1.0.md).

Historical release record: Verified crates.io release: **0.1.2**. The published archive was downloaded and its checksum verified on 2026-11-01.

The source patch adds a concrete merchant-site presentation example. **Embedded checkout is the default**: load only the official Lunixi bundle and mount the existing form; methods and multi-card choices stay in the Lunixi panel. Optional hosted mode uses the backend `paymentPageUrl` after exact HTTPS `pay.lunixi.com/payment/` validation. Its token may differ from the embedded token. Missing URLs keep embedded available and hosted on hold/reconciliation with the original attempt/key. Never derive a URL from the browser token. Authorize the customer/order and native browser CSRF before rendering, send `Cache-Control: private, no-store`, preserve the merchant CSP nonce and keep tokens/HTML/redirect URLs out of logs. Generic response data preserves `paymentPageUrl`; no new typed product parity is claimed.

[![CI](https://github.com/Lunixi-Payment/lunixi-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/Lunixi-Payment/lunixi-rust/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**[Documentation](https://docs.lunixi.com/sdks/rust) · [Türkçe](docs/README.tr.md) · [Changelog](CHANGELOG.md) · [Security](SECURITY.md)**

Asynchronous server-side Rust client for Lunixi merchant APIs. Uses Tokio and reqwest with verified Rustls TLS, Ed25519 request signing and strict raw-body v2 webhooks. Compatible with Axum, Actix Web and other Tokio applications. Minimum supported Rust: 1.89 (edition 2024).

## Installation

Install the published [1.0.2 release](https://crates.io/crates/lunixi/1.0.2):

```toml
[dependencies]
lunixi = "2.0.0"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

For the optional transactional SQLite inbox, add `features = ["sqlite"]` to the `lunixi` dependency. SQLite is bundled and requires a C compiler; it is not built by the default SDK feature set.

## One client per merchant

```rust
use lunixi::{Client, Config};

let mut config = Config::new(
    "https://api-gateway.lunixi.com",
    std::env::var("LUNIXI_KEY_ID")?,
    std::env::var("LUNIXI_PRIVATE_KEY_PEM")?,
);
config.max_retries = 2;
let client = Client::new(config)?;
```

Register your Ed25519 public key in the dashboard. Keep the private key on your server or secret manager. PKCS8 PEM, base64 PKCS8 DER, base64 32-byte seed and validated base64 64-byte keypair encodings are accepted. The merchant key selects TEST/LIVE; there is no environment switch. Never put private credentials in a browser bundle.

Clone and share the client: clones share the connection pool and token cache. Authentication is lazy; concurrent token acquisition is coalesced and cached with an expiry margin. Configuration/client/verifier debug output redacts credentials; response debug output omits bodies. Private-key configuration, cached token strings and retained webhook secrets use zeroizing storage. Do not log body/data accessors or serialize credentials yourself.

| Configuration | Default | Behavior |
|---|---|---|
| `timeout` | 30 seconds | HTTP request limit; positive, up to 2 minutes; also use an overall `tokio::time::timeout` |
| `max_retries` | 0 | 0–5; GET or caller-provided stable idempotency key only |
| `max_response_bytes` | 8 MiB | Up to 32 MiB; request JSON limited to 8 MiB |
| `allow_insecure_localhost` | false | HTTP allowed only for explicit loopback/localhost test origins |
| `additional_root_certificates` | empty | Trusted DER CA certificates; certificate/hostname verification stays on |

BaseURL must be a trusted HTTPS origin with no credentials, path or query. Redirects, automatic reqwest retries, environment proxies and Referer propagation are disabled. Merchant request paths cannot change origin, traverse directories or enter the authentication namespace. Never derive BaseURL or API paths from an untrusted browser request.

## Checkout: embedded by default, optional hosted mode

Load the order and basket from your server-side records. Persist the attempt key before calling the API and reuse that key/body after an uncertain outcome.

```rust
use lunixi::{Address, BasketItem, Buyer, IntentRequest};

let mut intent = IntentRequest::new(
    "10050", "TRY", "ORD-1001", "https://merchant.example/payment/return",
);
// Buyer, billing address and basket are required (take them from your order,
// never a placeholder); a PHYSICAL item also needs the shipping address. The
// buyer IP is optional on an intent: the Lunixi form takes it from the browser.
intent.buyer = Some(Buyer {
    name: "Ada".into(), surname: "Yılmaz".into(),
    identity_number: "11111111111".into(), email: "ada@example.com".into(),
    gsm_number: "+905000000000".into(), city: "Istanbul".into(),
    country: "Turkey".into(), zip_code: "34732".into(),
    ..Default::default()
});
intent.billing_address = Some(Address {
    contact_name: "Ada Yılmaz".into(), address: "Altunizade Mah. Örnek Sok. No: 1".into(),
    city: "Istanbul".into(), country: "Turkey".into(), zip_code: "34662".into(),
});
let mut line = BasketItem::new("line-1", "Consulting service", "VIRTUAL", "10050");
line.category1 = Some("Services".into());
intent.basket_items.push(line);
// Optional: the form offers at most 3 installments for this order.
intent.enabled_installments = Some(vec![1, 2, 3]);
let response = client.payments()
    .create_intent(&intent, &persisted_attempt_key).await?;
let checkout_token = response.data.as_ref()
    .and_then(|data| data.get("token"))
    .and_then(|token| token.as_str())
    .filter(|token| !token.is_empty())
    .ok_or(lunixi::Error::Response("missing checkout token"))?;
```

Every payment body carries the order details: `buyer` (`name`, `surname`, `identity_number` — Turkish ID or passport number, `email` — ASCII, `gsm_number`, `city`, `country`, `zip_code`, `ip` — the buyer's browser IP), `billing_address` (`contact_name`, `address`, `city`, `country`, `zip_code`) and at least one basket item (`id`, `name`, `category1`, `item_type`, `price`); a `PHYSICAL` item also needs `shipping_address`. On `create_intent`, `create_marketplace_intent` and marketplace `create_checkout_intent` the buyer `ip` may be left out (`CHECKOUT_INTENT_BUYER_OPTIONAL_FIELDS`). These calls, `direct_method_payment`, `split`, the marketplace card charges, `store_card` (buyer and billing address only) and the wallet card top-up return `Error::MissingOrderDetails` naming the missing paths (`buyer.email`, `basketItems.0.category1`, `shippingAddress`) before any request; `missing_order_details(&body, OrderDetailsScope::Payment)` returns the same list. The gateway answers a missing field with HTTP 400 `payment.order.field_required` and an invalid one with `payment.order.field_invalid` (`order_field_error_code`, `order_field_reason`; the lists are `ORDER_DETAILS_REQUIRED_FIELDS`, `BUYER_REQUIRED_FIELDS`, `ADDRESS_REQUIRED_FIELDS`, `BASKET_ITEM_REQUIRED_FIELDS`).

Return the token only to the authenticated customer for this order, with `Cache-Control: no-store`, and initialize the existing Lunixi checkout form. Keep tokens out of URLs, console/access logs, analytics and error reports. The SDK never builds another card form or collects PAN/CVV in its default examples.

Money uses canonical minor-unit strings: `10050` = 100.50 TRY. Positive values up to `9223372036854775807` are accepted. Basket `price` is the line total; line totals must equal intent `amount`. Removed root fields `price`, `paidPrice`, `autoCapture` are rejected locally, even through the generic transport. Installments/fees belong to the Lunixi form; `enabled_installments` only narrows the installment counts the form offers for this payment (`Some(vec![1])` = single payment only). The form shows only the counts your panel settings, the card and the platform maximum also allow; `None` means no restriction. Counts are 1–36, distinct and include 1, otherwise `create_intent` returns `Error::Invalid` before any request; the list is sent as `enabledInstallments` in ascending order. Documented insurance basket fields are available on `BasketItem`; optional method restrictions only narrow methods already enabled in the Lunixi panel. Optional `BasketItem::product_category` (sent as `productCategory`) is the Lunixi product category, used by payment methods with legal installment limits (e.g. shopping loan) and other platform features; use a `lunixi::product_category` constant (`product_category::ALL` lists the codes known to this version). `None` omits the field and keeps today's behaviour; an unknown code is rejected by the API with HTTP 400. The dictionary only grows, so the field stays an `Option<String>`. Optional booleans use `Option<bool>` so explicit false is preserved.

**A token, browser return, HTTP success or `AUTHORIZED` status is not proof of capture.** Fulfill only after authenticating gateway state and matching stored merchant/order/payment ID, expected amount/currency and final capture/reconciliation state. Apply refund, void and dispute transitions separately.

## Coverage and responses

| Facade | Methods |
|---|---|
| `payments()` | `create_intent`, `get`, `list`, `methods` / `list_payment_methods`, `capture`, `refund`, `refund_to_wallet`, `refund_to_wallet_eligibility`, `void` |
| `payments()` methods | `direct_method_payment`, `confirm_payment_action`, `resend_payment_action` |
| `payments()` promissory notes | `get_promissory_notes`, `cancel_promissory_notes`, `download_promissory_note_document` |
| `payments()` bank transfer | `list_bank_transfer_exceptions`, `accept_bank_transfer_exception`, `mark_bank_transfer_exception_refunded` |
| `payments()` split | `split`, `get_split`, `list_splits`, `refund_split` |
| `payments()` cards | `bin_info`, `installment_options`, `card_taxonomy`, `store_card`, `list_stored_cards`, `get_stored_card`, `deactivate_stored_card` |
| `payments()` marketplace, analytics | `create_marketplace_intent`, `failover_recovery_analytics`, `provider_credential_analytics` |
| `payment_links()` | `create`, `list`, `get`, `update`, `pause`, `resume`, `deactivate`, `action`, `send`, `qr`, `list_attempts`, `list_payments`, `create_image_upload`, `put_image_upload`, `confirm_image_upload`, `upload_image` |
| `reference()` | `list_provinces`, `list_districts`, `list_neighborhoods` |
| `physical_pos()` | `create_payment`, `create_reversal`, `cancel_payment`, `get_payment`, `list_payments`, `list_transactions`, `get_transaction`, `list_ambiguous_payments`, `get_sales_summary`, `get_tax_summary`, `list_settlements`, `start_settlement`, `list_settlement_runs`, `get_settlement_run` |
| `physical_pos_management()` | overview and catalog, stores, registers, logical terminals with bank and provider rows and device links, devices with identity keys, end-of-day policy (account, store, device, effective) |
| `fraud()` | `evaluate`, `record_event`, `record_batch`, `decisions`, `decision`, `latest_for_payment` |
| `wallet()` | `ping` and the sub-facades `programs()`, `end_users()`, `wallets()`, `deposits()`, `corporate()`, `fees()`, `transfers()`, `withdrawals()`, `operations()`, `topups()`, `payments()`, `qr()`, `bulk_payouts()`, `customer_sessions()`; `portal(customer_key, &store)` |
| `bank_connect()` | `list_banks`, `list_connections`, `get_connection`, `list_accounts`, `get_account`, `request_sync`, `list_balances`, `list_transactions`, `get_transaction`; `pos_accounts()` (`list_accounts`, `get_account`, `list_terminals`, `list_transactions`, `list_statement`, `get_day_summary`, `request_sync`), `transfers()` (`list_purposes`, `preview`, `create`, `list`, `get`), `transfer_recipients()` (`list`, `create`, `update`, `delete`), `fx()` (`list_rates`, `create_quote`, `create_order`, `list_orders`, `get_order`) |
| `sanction()` | `screen_name`, `screen_wallet`, `screen_website`, `screen_account`, `screen_transaction`, `screen_public_procurement_ban`, `screen_adverse_media`, `evaluate_behavioral_alert`, `list_screening_history`, monitoring, entity intelligence, `list_blacklist_entries` |
| `insurance()` | products, reference values, quotes, orders, premium payment and refund, policy files, reconciliation, leads |
| `subscriptions()` | `create`, `get`, `list`, `cancel`, `pause`, `resume`, `change_plan`, `audit_logs`; `plans()`, `customers()`, `cards()`, `invoices()`, `portal()`, `products()`, `features()`, `addons()`, `usage()` |
| `kyc()` | `create_session`, `get_session`, `list_sessions`, `set_jurisdiction`, `set_primary_document`, `upload_document`, `timeline`, `submit`, `manual_review`, `evidence_request`, `merchant_policy`, `update_merchant_policy`, `rotate_webhook_secret`, `webhook_outbox`, `retry_webhook_event`, `erasure_requests` |
| `identity()` | `analyze_sync`, `analyze`, `account_links`, `get_session`, `related_sessions`, `timeline`, `top_sources`, `list_sessions`; `agents()`: `verify`, `commit_reservation`, `confirm_reservation`, `release_reservation`, `create_reservation_confirmation_challenge`, `create_reservation_confirmation_challenge_with`, `get_reservation_receipt`, `list_verifications`, `get_verification`, `get_policy`; `agent_mandates()`: `create`, `create_confirmation_challenge`, `get`, `list`, `list_reservations`, `revoke`; `agent_confirmation_keys()`: `register`, `list`, `revoke` |
| `marketplace()` | split charges (`create_checkout_intent`, `charge_marketplace_card`, `charge_marketplace_card2d`, `charge_marketplace_card3d`), sub-dealers, commissions, payouts, audit log |
| `send(Request)` | Signed access to other documented `/api/v1/` merchant endpoints |
| `WebhookVerifier` | Strict v2 HMAC, freshness, ID/type binding and rotation |
| `SqliteInbox` (`sqlite` feature) | Durable transactional replay marker + application update |

```rust
let payment = client.payments().get(&payment_id).await?;
let refund = client.payments()
    .refund(&payment_id, Some("2500"), Some("Customer return"), &persisted_refund_key)
    .await?;
```

`None` amount requests the full capture/refund. `void` releases an authorization; it does not refund a captured payment. Split accepts the documented JSON schema, checks integer leg totals, 1–5 legs and exact balance, and the leg blocks: a card leg carries no method block, a non-card leg carries exactly its own `mobileBilling`, `wallet` or `promissoryNote` block (`MEAL_CARD`, `OPEN_BANKING`, `SHOPPING_LOAN` and `BANK_TRANSFER` cannot be legs). The split body (`SPLIT_PAYMENT_FIELDS`) carries the order details too: `buyer`, `billingAddress`, `basketItems` and, for a `PHYSICAL` item, `shippingAddress`. Other method-specific fields are validated by the gateway. `list_splits` takes the filters in `LIST_SPLIT_PAYMENTS_FILTERS` as query pairs. Split webhook event names are in `split_payment_events`; add `SPLIT_LEG_EVENTS_SUBSCRIPTION` to an endpoint's event types to also receive leg events. Pending split states may return `Response { status: 400, .. }`; they remain unpaid. Reconciliation, partial refunds and failed compensation require explicit handling.

**Refund to wallet.** `refund_to_wallet(&id, &json!({"amount": "1500", "customerId": "cust_10241"}), &persisted_key)` refunds a captured LIVE payment to the buyer's wallet in your wallet program instead of the card (`POST /api/v1/payments/{id}/refund-to-wallet`, permission `payment:refund-to-wallet`, signed, key required as for `refund`). The request takes only `REFUND_TO_WALLET_FIELDS` (`amount`, `reason`, `programId`, `customerId`); leave `amount` out (or pass `Value::Null` / `{}`) to refund the remaining refundable amount, and no body is sent. `customerId` (your own id of the buyer) is a STRONG match; without it only the phone on the order is tried (WEAK). When no wallet user is found the refund goes to the card; marketplace / split payments are refused. The read-only `refund_to_wallet_eligibility(&id, &json!({"customerId": "cust_10241"}))` (`POST …/refund-to-wallet/eligibility`, no key, `REFUND_TO_WALLET_ELIGIBILITY_FIELDS`; an empty request sends `{}`) answers `data` `{ eligible, matchedBy, matchStrength, maskedTarget, defaultDestination: "CARD", reason }` (`refund_to_wallet_matched_by`, `refund_to_wallet_match_strength`, `refund_to_wallet_eligibility_reason`); nothing moves until `refund_to_wallet` is called. Other members are `Error::Invalid` before sending. A payment paid with the wallet is refunded with `refund` and only in full (`WALLET_PARTIAL_REFUND_UNSUPPORTED`).

`Response` preserves `envelope`, `data`, `page_info`, binary `bytes`, content type and safe request ID. `decode_data::<T>()` supports application-owned typed schemas. `serde_json::Value` preserves integer numbers without converting them to floating point. Unknown fields and states remain available for your application to handle safely.

Other services use their documented REST schemas through `send`. For example:

```rust
use lunixi::{Method, Request};
let mut request = Request::new(Method::GET, "/api/v1/payments");
request.query.push(("limit".into(), "20".into()));
let response = client.send(request).await?;
```

Every merchant call is signed. Canonical JSON follows JavaScript numeric-index key ordering and ECMAScript number formatting; duplicate keys, excessive nesting and unsafe integer numbers are rejected. The token request has no body or Digest header. Query parameters are encoded separately and included in the signed path.

Known payment mutations and typed financial helpers require a caller-persisted key of 16–128 non-space printable ASCII characters. Retries preserve key/body, use a fresh nonce, and are bounded. GET/keyed requests may retry network/read failures or 429/500/502/503/504; safe operations may refresh a rejected token once. Unkeyed mutations never automatically retry. Reconcile an uncertain result before creating another payment.

`Error::Api` exposes HTTP status, safe code and request ID. Upstream messages, response bodies, credentials and URLs are omitted from errors. Returned data can still contain customer information or tokens; do not log it.

## Payment methods

`list_payment_methods(None)` (same as `methods`) returns the methods open for your account with their `blockName`, `providerSelection`, `providerSelectionMode` and providers with the `inputFields` to send. Always read the provider code from this answer; never hard-code one. `Some(code)` lists one method; codes are checked locally and `QR` is sent as `QR_CODE`. Codes and value sets are constants: `lunixi::payment_method`, `payment_action_type`, `provider_selection`, `provider_selection_mode`.

`direct_method_payment` starts a payment with any method from your server. Build the body with `DirectMethodPaymentRequest` or pass a raw `serde_json::Value`; both are checked before any request (known fields only, only the chosen method's block, card fields only with `CARD`, block structure, promissory-note plan, shopping-loan basket of 1–100 items, the order details). The persisted idempotency key is required.

```rust
use lunixi::{DirectMethodPaymentRequest, payment_method};
use serde_json::json;

let request = DirectMethodPaymentRequest::new("10000", "TRY", "ORD-1001")
    .with_method_fields(
        payment_method::MOBILE_BILLING,
        Some(&provider_code), // from list_payment_methods
        json!({ "gsmNumber": "+905321234567" }),
    )
    // Order details as above; here the buyer `ip` is required.
    .with_buyer(buyer)
    .with_billing_address(billing_address)
    .with_basket_items(basket_items);
let response = client.payments()
    .direct_method_payment(&request, &persisted_attempt_key).await?;
```

When `data.action` is present (HTTP 202) the buyer must act: `OTP` and `INPUT` are completed with `confirm_payment_action(payment_id, action_id, json!({ "otp": "123456" }))` (only `otp`, `consentAccepted` and `fields` are sent), `resend_payment_action` sends a new code, `REDIRECT` sends the buyer to `action.redirect.url`. Cards use `with_card(card)` and `with_force_3d(true)` for 3D Secure.

### Bank transfer

`BANK_TRANSFER` takes no provider code and the buyer's bank as `{ "bankCode": … }` (`BANK_TRANSFER_OTHER_BANKS_CODE`, `"9999"`, for other banks). The answer carries a `DISPLAY` action with the transfer instruction:

```rust
use lunixi::{BankTransferInstruction, DirectMethodPaymentRequest, payment_method};

let request = DirectMethodPaymentRequest::new("10000", "TRY", "ORD-1002")
    .with_method_fields(payment_method::BANK_TRANSFER, None, json!({ "bankCode": "0062" }))
    .with_buyer(buyer)
    .with_billing_address(billing_address)
    .with_basket_items(basket_items);
let response = client.payments()
    .direct_method_payment(&request, &persisted_attempt_key).await?;
if let Some(instruction) = BankTransferInstruction::from_response(&response) {
    // Show iban, holder_name, amount_minor and payment_code to the buyer.
}
```

The money is matched from your connected bank account; fulfill on `payment.captured`. Late, short and excess transfers become exceptions: `list_bank_transfer_exceptions(&BankTransferExceptionFilters::default().with_status("PENDING_DECISION"))`, then `accept_bank_transfer_exception(id)` or, after you refunded the sender yourself, `mark_bank_transfer_exception_refunded(id)`. Events: `payment_bank_transfer_events`.

### Promissory notes

`PROMISSORY_NOTE` needs a plan: `with_promissory_note_schedule(vec![PromissoryNoteScheduleRow::new("5000", "2027-01-15"), …])` (1–24 rows, amounts adding up to `amount`, ascending `YYYY-MM-DD` dates) or `with_promissory_note_count(n)` (1–24). After the payment, `get_promissory_notes(payment_id)` lists the notes, `cancel_promissory_notes(payment_id, None, None)` cancels every open note (or `Some(&["SN-…"])` for some), and `download_promissory_note_document(payment_id, Some("tr-TR"))` returns the printable PDF in `Response::bytes`. Debtor addresses use the codes of `client.reference()`: `list_provinces`, `list_districts("06")`, `list_neighborhoods(district_code)`. Events: `promissory_note_events`.

## Cards, installments and marketplace checkout

`bin_info("41111111")` returns card, bank and installment eligibility of a 6–19 digit prefix. `installment_options(&InstallmentOptionsRequest::new("10000", "TRY").with_bin_or_pan(bin).with_installment(3))` returns the installment table; with a BIN and an installment above 1 `data` carries the `quoteToken` that `direct_method_payment` sends as `installmentQuoteToken`. `with_enabled_installments` follows the same rule as the intent (1–36, distinct, includes 1). `card_taxonomy()` lists brands, families and banks.

`store_card(&StoreCardRequest::new(card, card_user_key, callback_url).with_buyer(buyer).with_billing_address(address), key)` stores a card for your card holder (the buyer and billing address are required); `list_stored_cards(card_user_key)`, `get_stored_card(token)` and `deactivate_stored_card(token, key)` manage them. The card number and security code never appear in debug output or SDK errors; do not log the request yourself.

`create_marketplace_intent` takes an `IntentRequest` (with its order details) and its sellers:

```rust
use lunixi::{MarketplaceIntentRequest, MarketplaceSeller};

let request = MarketplaceIntentRequest::new(intent, vec![
    MarketplaceSeller::new("dealer-1", "6000"),
    MarketplaceSeller::new("dealer-2", "4000"),
]);
let response = client.payments()
    .create_marketplace_intent(&request, &persisted_attempt_key).await?;
```

The sellers' `amountMinor` values must add up to `amount`; any other total fails locally before a request.

## Payment links

`client.payment_links()` creates and manages payment links. Every call is signed, reads included; the signing key decides the environment.

```rust
use lunixi::{CreatePaymentLinkRequest, PaymentLinkSendRequest, payment_link_usage};

let request = CreatePaymentLinkRequest::fixed(
    payment_link_usage::SINGLE_USE, "150000", "TRY", "Invoice 42",
)
.with_recipient(json!({ "email": "buyer@example.com" }));
let link = client.payment_links().create(&request, &persisted_link_key).await?;
client.payment_links()
    .send(&link_id, &PaymentLinkSendRequest::new("EMAIL"), &persisted_send_key)
    .await?;
```

`create` also accepts a raw `serde_json::Value`; both are checked against `PAYMENT_LINK_SPEC_FIELDS` and the value sets before sending. `update(link_id, expected_row_version, &changes, key)` changes only the given keys (`null` clears one; `usage`, `amountMode` and `currency` are fixed). `pause`, `resume` and `deactivate` take `PaymentLinkActionOptions`. `list`, `list_attempts` and `list_payments` keep `page_info` (`hasMore`, `nextCursor`). `qr(link_id, Some("png"), Some(512))` returns the image in `Response::bytes`.

A link image takes three steps, or one call to `upload_image(file_name, content_type, bytes)`: `create_image_upload` returns the upload target, `put_image_upload(&target, bytes)` sends the file straight to the storage host with only the target's `uploadHeaders` (never the access token or the request signature; not retried), and `confirm_image_upload(asset_id)` publishes it. Use the returned `assetId` as a link's or an item's `imageAssetId`. PNG, JPEG and WebP up to 2 MiB are accepted.

## Physical POS

`client.physical_pos()` starts and follows card payments on in-store devices; `client.physical_pos_management()` manages stores, registers, logical terminals, devices and the end-of-day policy. Requests and filters are JSON objects checked against `PHYSICAL_POS_REQUEST_FIELDS` and `PHYSICAL_POS_FILTERS` before sending: unknown fields, wrong types, missing required fields, a `rowVersion` outside 1–2147483647 and a `limit` outside 1–100 are `Error::Invalid`. Money is canonical minor-unit text (`"4500"`); counts and quantities are JSON numbers.

```rust
use lunixi::{Error, PhysicalPos};
use serde_json::json;

let key = PhysicalPos::new_idempotency_key(); // store it with the order first
let sale = json!({
    "operation": "SALE",
    "target": { "deviceId": device_id },
    "amountMinor": "4500",
    "currency": "TRY",
    "merchantReference": order_id,
    "allowDuplicateReference": false,
});
match client.physical_pos().create_payment(&sale, &key).await {
    Ok(_written) => { /* 202 accepted (not paid) or 200 replayed: follow the webhooks */ }
    Err(Error::PhysicalPosOutcomeUnknown { .. }) => { /* the payment may exist: retry later with the SAME key */ }
    Err(other) => return Err(other.into()),
}
```

A payment write means "accepted", never "paid": follow the outcome with the `physical_pos.payment.*` webhooks or `get_payment`. `create_payment` and `create_reversal` require your stored `Idempotency-Key` (8–200 printable ASCII characters without spaces, sent exactly as given); `cancel_payment`, `start_settlement` and the management creates take `Option<&str>` and use a new UUID for `None`. Every write returns a `PhysicalPosWriteResult` with `data`, `replayed`, `status_code` (202 or 201 new, 200 replay) and the `idempotency_key` sent. Payment writes run their own attempts (1 + `max_retries`) with the same key and body; no HTTP answer, a 2xx without a payment, or a 5xx other than the `PHYSICAL_POS_NOT_STARTED_CODES` is `Error::PhysicalPosOutcomeUnknown`, also when a later attempt answered 4xx. A new key for the same payment can charge the card twice.

Card data is never sent: the card is read on the device. A card-data field name (`pan`, `cardNumber`, `cvv`, `expiry` …) anywhere in a body or filter, or a card number in `merchantReference`, an item name or tax group, or the `merchantReference` / `q` filters, is `Error::PhysicalPosCardDataRejected` with the field path before anything is sent. Gateway answers map to `Error::PhysicalPosCardDataRejected`, `Error::PhysicalPosVoidAfterSettlement` (refund instead) and `Error::PhysicalPosRateLimit` (with `retry_after`). Lists return `PhysicalPosPage` (`items`, `has_more`, `next_cursor`, `total_count` with `includeTotal: true`); pass `next_cursor` as the `cursor` filter. Path identifiers are percent-encoded.

`PhysicalPosWebhookEvent::parse(&verifier, raw_body, &headers)` verifies the signature first, then reads the event: `category` (`payment`, `fiscal_document`, `settlement`, `other`), `history_seq`, `original` (a reversal's original payment), `cashier` (only with a device cashier session) and `is_device_sale`; amounts are checked after verification. End-of-day events carry no `historySeq`; deduplicate every event by `id`. Event names are in `physical_pos_events` and `PHYSICAL_POS_EVENT_TYPES`.

## Wallet, bank accounts, sanctions and insurance

These clients take request bodies and filters as JSON objects (`serde_json::Value`, `Value::Null` for no filters) and check them before anything is sent: an unknown field or filter, a missing required field, a value outside its set or a malformed amount is `Error::Invalid`, and nothing leaves the process. Answers are the envelope's `data`; lists return `CursorPage` (`items`, `has_more`, `next_cursor`, `total_count`, `raw`): pass `next_cursor` back unchanged as the `cursor` filter. Every call is signed, reads included. Money is canonical minor-unit text (`"12550"` = 125.50 TRY), never a JSON number.

**Wallet** (`client.wallet()`). Every route is described once in `WALLET_ROUTES` (method, path, `Idempotency-Key` rule, body and query fields; `wallet_route(name)` looks one up). Routes that require a key take `idempotency_key: &str` (1–128 printable ASCII characters, trimmed); the others take none. Money moves in two steps: `initiate_*` returns `{operationId, integrityHash, nonce, otpRequired, …}` and `complete_*` commits it; the complete calls put `operationId` in the body themselves. The card top-up (`topups().start_card`) requires `buyer` and `billingAddress` (`shippingAddress` optional) and returns `Error::MissingOrderDetails` naming the missing paths before sending.

```rust
use serde_json::json;

let wallet = client.wallet();
let started = wallet.transfers().initiate_w2w(&json!({
    "endUserId": end_user_id,
    "sourceWalletAccountId": account_id,
    "amount": "12550",
    "currency": "TRY",
    "destinationWalletNo": "1000000001",
}), &stored_key).await?;
let done = wallet.transfers().complete_w2w(started["operationId"].as_str().unwrap_or_default(), &json!({
    "endUserId": end_user_id,
    "integrityHash": started["integrityHash"],
    "nonce": started["nonce"],
}), &stored_complete_key).await?;
```

`qr().image(qr_id, format, scale)` returns a `WalletQrImage` (SVG or PNG bytes). Value sets: `wallet_account_type`, `wallet_end_user_status`, `wallet_kyc_level`, `wallet_otp_channel`, `wallet_qr_type`, `wallet_qr_image_format`, `wallet_bulk_target_type`, `wallet_corporate_account_status`.

**Wallet customer session and portal.** An end user created with `customerContact: {"email": …}` (requires `externalCustomerId` and `accountType: "PERSONAL"`; the address is pinned for good) can open a merchant-vouched customer session (`customer_sessions()`, permission `wallet:customer-session:create`; a missing permission is 403 `auth.permission.forbidden`). The code goes to the pinned contact over the channel the platform picks: there is no channel parameter. `start(&body, key, end_user_ip)` requires a key; `resend` and `complete` take `Option<&str>` and send it only when given; `refresh(refresh_token, end_user_ip)` and `revoke(&target, end_user_ip)` take none (`revoke` is a signed `DELETE` with the target in the query). All five calls are sent once (no automatic retry after a 5xx or a network error) and none answers a 401 by sending again; `end_user_ip` is sent as `X-Lunixi-End-User-Ip`. Fields are checked before sending (`WALLET_CUSTOMER_SESSION_RULES`); a failure is `Error::Invalid(<field>)`, never the value.

```rust
let sessions = client.wallet().customer_sessions();
let started = sessions.start(&json!({
    "programId": program_id, "externalCustomerId": customer_id, "clientInstanceId": installation_id,
    "clientLabel": "Mağaza: example.com", "locale": "tr",
}), &login_key, Some(remote_ip)).await?;
let tokens = sessions.complete(&json!({
    "programId": program_id, "externalCustomerId": customer_id, "clientInstanceId": installation_id,
    "challengeId": started["challengeId"], "code": code,
}), None, Some(remote_ip)).await?;
let store = MyEncryptedTokenStore::new(); // implements WalletCustomerTokenStore
let wallet = client.wallet();
let portal = wallet.portal(&format!("{program_id}:{customer_id}"), &store)?;
portal.save_session(&tokens).await?;
let balances = portal.get_balances().await?;
```

`portal()` calls `/api/portal/v1/wallet/me/*` and `/api/portal/v1/wallet/auth/email-change` (`WALLET_PORTAL_ROUTES`) with `Authorization: Bearer <accessToken>` and the signature of the same key; the merchant token is never sent. `with_end_user_ip(ip)` sends the end user's IP as `X-Lunixi-End-User-Ip` on every call. The wallet e-mail change runs `start_email_change` (wallet password, a key of 16–64 `[A-Za-z0-9_-]`) → `verify_current_email_change` (code to the current address) → `complete_email_change` (code to the new address); its `reauthRequired: true` answer deletes the stored session (sign in again). Bodies are taken whole and checked against the table: an unknown field, or a key on a route that takes none, is `Error::Invalid`. Implement `WalletCustomerTokenStore` (`get`, `set`, `delete`, and `with_lock` when several processes share the store; encrypt the `WalletCustomerTokenRecord`s yourself); `InMemoryWalletCustomerTokenStore` is for tests and single processes. The access token is refreshed 30 s (`with_refresh_skew_seconds`) before it expires or after a 401 `AUTH_CUSTOMER_SESSION_INVALID`, one refresh at a time per customer for every portal of the same `Client`; a 409 `AUTH_REFRESH_IN_PROGRESS` waits for the other process instead of sending the refresh token again. Errors: `Error::WalletCustomerSession { kind, session_ended, customer_key, .. }` (`session_ended`: the record is deleted, start a new session; kind `Binding`: signed with another key, the record is kept), `Error::WalletCustomerSessionNotIssued` (start again), `Error::WalletCustomerRevokeIncomplete` (send the same revoke again). Codes: `wallet_customer_session_error_code`.

**Bank accounts** (`client.bank_connect()`). Read filters follow `BANK_CONNECT_FILTERS`: `limit` 1–100, at most 100 account ids, list filters as one value or an array (sent comma-separated), minor-unit amount filters with `minAmountMinor` ≤ `maxAmountMinor`, `bookedTo` only with `bookedFrom`, at most 92 days apart. `transfers()` and `fx()` follow `BANK_TRANSFER_ROUTES` and need `bank-connect:transfer` and a key with an IP allowlist. `transfers().create(&body, key)` and `fx().create_order(&body, key)` check a key you pass (8–200 printable ASCII characters, sent as given) and use a new UUID for `None`; with `Config::max_retries` the request is retried after a network error or a 5xx with the same key and body. Store your own key (`BankConnectTransfers::new_idempotency_key()`) to retry safely across processes; the key used is also in `transfer.idempotencyKey`. `fx().create_quote` takes exactly one of `sourceAmountMinor` / `targetAmountMinor` and two different accounts. A transfer or a preview names exactly one receiver: `receiverIban` (with `receiverName`), `recipientId` (a saved recipient from `transfer_recipients()`) or `receiverAccountId` (your own account on the same connection). `pos_accounts()` reads the bank's merchant (POS) records on connections with `bank_capability::POS_ACQUIRING`; its filters follow `BANK_POS_FILTERS` (transaction `from`/`to` at most 92 days apart, statement dates `YYYY-MM-DD`). A bank lists its providers (`providers[]`, recommended first; `bank_provider_kind`, `bank_onboarding_mode`) and a connection names its provider (`providerCode`, `providerDisplayName`) and the status of each capability (`capabilityStatus[]`, `bank_capability_status`, `bank_capability_status_reason`); `capabilities` lists only the `ENABLED` ones. Choosing or changing the provider and turning capabilities on or off happen in the Lunixi dashboard; a turned-off capability answers 409 `bank_connect_error_code::CAPABILITY_DISABLED` on the transfer and exchange endpoints.

**Sanctions** (`client.sanction()`). Bodies follow `SANCTION_ROUTES`, `SANCTION_NESTED_FIELDS` and `SANCTION_VALUE_SETS`. Screening returns matches, not verdicts: `is_clear_screening(&result)` is true only without any match or hit, sanction / match / case flag or blocking decision, and with `coverageStatus` `COMPLETE` when the answer reports coverage (`PARTIAL`, `DEGRADED` and `null` are never clear). A screening that could not run is `Error::Api` (HTTP 503, or a 2xx whose `status` is not `success`), never an empty result.

Country risk: name screening also takes `nationality`, `residenceCountry` (a person) and `registrationCountry` (an organization), ISO 3166-1 alpha-2, compared only with the country risk lists and never read by name matching. The answer's `jurisdictionRisk` holds `ruleVersion`, `status` (`ASSESSED`, `NO_COUNTRY`, `UNAVAILABLE`), `subjectCountries`, `matches`, `lists`, `effect` (`REVIEW`, `INFO`, `NONE`) and `decisionRaised`. A country on the FATF call-for-action list (`FATF_CALL_FOR_ACTION`) turns an `allow` into a `review` (`REVIEW_HIGH_RISK_JURISDICTION`); the FATF increased-monitoring list (`FATF_INCREASED_MONITORING`) and the EU high-risk third countries (`EU_HIGH_RISK_THIRD_COUNTRIES`) are information only; a country never blocks. A field that does not apply to the subject type, or an invalid code, is refused with 400 `sanction.screen_name.failed` (`details.issues[].code`: `FIELD_NOT_APPLICABLE_FOR_SUBJECT_TYPE`, `NATIONALITY_INVALID`, `RESIDENCE_COUNTRY_INVALID`, `REGISTRATION_COUNTRY_INVALID`). Bulk rows and column mapping take the same three fields.

```rust
let result = client.sanction().screen_name(&json!({ "name": "Customer Name", "subjectType": "person", "nationality": "TR" })).await?;
// result["jurisdictionRisk"]: null on older screenings; effect in sanction_jurisdiction_risk_effect::ALL
let site = client.sanction()
    .screen_website_with_idempotency_key(&json!({ "website": "https://www.example.com/path" }), "site-check-cust-42")
    .await?;
// site["domain"], site["hits"] (matchType in sanction_website_match_type::ALL), site["decision"]
```

Website screening compares the host in canonical form with the websites on the lists: the listed host itself (`EXACT_HOST`) or a subdomain of it (`PARENT_DOMAIN`). The decision is `review` or `allow`, never a block. Webhook `sanction.monitoring.jurisdiction_risk_found`: a monitored subject's country entered the FATF call-for-action list.

The name, wallet, website, account, transaction and public procurement ban screenings take an optional idempotency key, sent as the `Idempotency-Key` header (8–120 printable ASCII characters without spaces; otherwise 400 `sanction.idempotency_key.invalid`); without one no header is sent. A bulk result row read one by one may carry `jurisdictionRisk[]` (`field`, `country`, `listCode`, `listName`, `effect`, `listDate`); the row list does not.

**Insurance** (`client.insurance()`). `create_order`, `confirm_payment`, `issue_policy`, `cancel_order`, `refund_premium` and `create_lead` require an `Idempotency-Key` (8–200 printable ASCII characters); `create_quote` and `bind_payment` take one optionally. A quote's basket is `paymentIntentId` or `context.items`, never both. The field rules of an insurance type's own object are left to the gateway (422 with every field error). `get_policy_document`, `get_policy_receipt` and `get_policy_certificate` return an `InsuranceDocument` (PDF bytes; errors stay JSON); `export_reconciliation` returns an `InsuranceReconciliationExport` with the CSV and its `truncated` / `next_cursor` / `aborted` trailer. `Insurance::consent_from_quote(&option, accepted_at)` builds the order's `consent`; `Insurance::premium_basket_item(&order, name, category1, category2)` builds the premium `BasketItem` of a `MERCHANT` order.

**Webhooks.** After `WebhookVerifier::verify`, read the data with `BankAccountTransactionReceived::from_event` (`bank_account.transaction.received`), `BankTransferWebhookData::from_event` (Bank Connect `bank_transfer.*`, not the payment `payment.bank_transfer.*` events), `BankPosDayClosed::from_event` (`bank_pos.day_closed`), `BankConnectionProviderChanged::from_event` (`bank_connection.provider_changed`), `InsuranceWebhookData::from_event` (`insurance_events::ORDER_EVENTS`) and `InsuranceLeadWebhookData::from_event` (`insurance.lead.submitted`). Event names: `bank_connect_events`, `bank_transfer_events`, `bank_connection_events`, `insurance_events`, `sanction_events`, with the `*_EVENT_TYPES` lists and subscription patterns.

### Wallet basket

`payments().request` and `payments().collect` require `basketItems`: what the buyer pays for, line by line. `qr().create` requires it on a `MERCHANT_DYNAMIC` QR (kept with the QR and copied to the payment) and refuses it on the other QR types. An item carries the card basket item fields (`WALLET_BASKET_ITEM_REQUIRED`: `id`, `name`, `price`, `category1`, `itemType`) and the optional ones (`WALLET_BASKET_ITEM_OPTIONAL`: `category2`, `productCategory`, `quantity`, `unit` (`wallet_basket_unit`), `unitPrice`, `discountAmount`, `vatRate`, `vatAmount`, `sku`, `barcode`, `description`, `imageUrl`, `productUrl`). `price` is the line total in minor units, and the prices add up to `amount`; shipping is an item too. With `unitPrice`, `price` = `unitPrice` × `quantity` − `discountAmount`. At most 200 items. `orderDescription` (at most 140 characters) is the order title the buyer sees.

```rust
wallet.payments().request(&json!({
    "buyerWalletNo": buyer_wallet_no, "amount": "9900", "currency": "TRY", "paymentPurpose": "ORDER",
    "orderRef": order_ref, "orderDescription": "2 items — Coffee, Shipping",
    "basketItems": [
        {"id": "COFFEE-250", "name": "Filter Coffee 250 g", "price": "8900", "category1": "Food",
         "itemType": "PHYSICAL", "quantity": "2", "unitPrice": "4450"},
        {"id": "SHIPPING", "name": "Shipping", "price": "1000", "category1": "Shipping",
         "itemType": "VIRTUAL", "unit": wallet_basket_unit::SERVICE},
    ],
}), &format!("wallet-pay-{order_ref}")).await?;
```

The gateway answers a basket error with 400 and books nothing (`wallet_basket_error_code`: `REQUIRED`, `INVALID`, `TOTAL_MISMATCH`, `TOO_LARGE`). `payments().get` and `operations().get` return the basket on `operation`: `basketItems` (each with `lineNo`), `orderDescription`, `basketItemCount`, `basketDigest` (all null without a basket); lists carry `orderDescription` and `basketItemCount`. The `wallet.payment.*` webhooks carry the basket; above 32 KB only the summary with `basketTruncated: true`.

### Wallet fee rules

Fee rules: quote with the customer (`endUserId`, and `rail` / `recipientType` / `merchantEndUserId` when the rule depends on them) and show the fee with its reason: `appliedRuleName` (the name you gave the rule in the panel, customer-facing), `resultKind` and the remaining free allowance (`allowance`: `unit`, `period`, `limit`, `remaining`). Send the quote's `feeQuoteToken` back when starting the operation: if the fee changed before the customer confirmed (a rule or schedule changed, the allowance was used, or the token is older than 10 minutes), the gateway refuses the start (400 `WALLET_VALIDATION` "… re-quote required", or `WALLET_INTEGRITY_INVALID` for an altered token) and no money moves. Quote again, show the new fee and ask the customer to confirm again with a new key; never retry silently. Operations carry `initiationChannel`, `feeRuleName` and `feeResultKind`. The SDK's errors still carry no gateway message: the SDK reads it only to recognise this refusal and returns `Error::WalletFeeRequoteRequired` (its `reason()` is `fee_requote_required`); `is_wallet_fee_requote_error(&error)` is true for it and for `WALLET_INTEGRITY_INVALID`. A 422 `WALLET_BULK_INSUFFICIENT_FUNDS` (a bulk payout whose balance does not cover amounts + fees + taxes) is `Error::WalletBulkInsufficientFunds` and keeps its amounts in `details` (`requiredMinor`, `availableMinor`, `shortfallMinor`, `amountMinor`, `feeTotalMinor`, `taxTotalMinor`, `currency`).

Card spending quote (`operationType` `CARD_AUTH`): send the optional `merchantCode` (the merchant's 4-digit category code), `spendRegion` (`DOMESTIC`, `INTERNATIONAL`) and `cardEntryMode` (`CONTACTLESS`, `CHIP`, `ECOMMERCE`, `OTHER`) to get the fee a real card spend would be charged. A field you leave out counts as not provided with the spend: a fee rule that looks at it does not apply. With any other `operationType` the gateway refuses these fields (400 `WALLET_VALIDATION`). Values: `wallet_fee_spend_region`, `wallet_fee_card_entry_mode`.

Card top-up quote (`operationType` `TOPUP_CARD`): the card is charged the amount, and the fee and its tax come out of the money added to the wallet. When fee + tax is not less than the amount the quote carries `amountTooLow: true`, and starting that top-up is refused before the card is charged (422 `WALLET_TOPUP_AMOUNT_TOO_LOW`, `wallet_fee_error_code::TOPUP_AMOUNT_TOO_LOW`): ask the customer for a higher amount. `amountTooLow` is `false` for every other movement; a gateway that does not send it yet means `false`.

```rust
use lunixi::{is_wallet_fee_requote_error, wallet_fee_operation_type, wallet_fee_rail, Error};

let quote = wallet.fees().quote(&json!({
    "programId": program_id, "operationType": wallet_fee_operation_type::W2IBAN_WITHDRAW,
    "currency": "TRY", "amount": "50000", "endUserId": end_user_id, "rail": wallet_fee_rail::FAST,
})).await?;
// show feeAmount + taxTotal, appliedRuleName, allowance
let mut request = iban_transfer.clone();
request["feeQuoteToken"] = quote["feeQuoteToken"].clone();
match wallet.transfers().initiate_w2_iban(&request, init_key).await {
    Err(error) if is_wallet_fee_requote_error(&error) => {
        // quote again, show the new fee and ask again (new key)
    }
    other => { other?; }
}

// a bulk payout whose balance does not cover amounts + fees + taxes
if let Err(Error::WalletBulkInsufficientFunds { details, .. }) =
    wallet.bulk_payouts().approve(batch_id, true, None).await
{
    let shortfall = details.get("shortfallMinor"); // minor units, in details["currency"]
}

// what a card spend would cost (card spending only)
let card_quote = wallet.fees().quote(&json!({
    "programId": program_id, "operationType": wallet_fee_operation_type::CARD_AUTH,
    "currency": "TRY", "amount": "50000", "endUserId": end_user_id,
    "merchantCode": "5411", "spendRegion": "INTERNATIONAL", "cardEntryMode": "CONTACTLESS",
})).await?;
```


## Subscriptions, KYC, identity and marketplace

These clients describe every route once in a table (`SUBSCRIPTION_ROUTES`, `KYC_ROUTES`, `IDENTITY_ROUTES`, `MARKETPLACE_ROUTES`: method, path, `Idempotency-Key` rule — `route.idempotency_key_rule()` is `"required"`, `"optional"` or `"none"` —, body and query fields) and check each call against it before anything is sent. Bodies and filters are JSON objects (`Value::Null` for none); an unknown field or filter, a missing required field, a value outside its set or a key where the route takes none is `Error::Invalid`, and the error never carries a value (card data and document images included). Answers are the envelope's `data`; lists return `CursorPage` (send `next_cursor` back as `cursor`, or as `pageToken` for subscription lists, which also report `page_size`). Every call is signed.

**Subscriptions** (`client.subscriptions()`). `create` needs an `Idempotency-Key` (the argument or the request's own `idempotencyKey`; both given, they must agree); it is sent in the header and the body, as for `change_plan`. Plan, customer, card and charge-retry writes accept one (1–200 printable ASCII characters without spaces). Renewals take the buyer from the customer record, so `customers().upsert` requires `externalId`, `name`, `surname`, `email`, `gsmNumber`, `identityNumber`, `billingAddress`, `billingCity`, `billingCountry` and `billingZipCode` (`billingContactName` and the `shipping*` fields are optional; `phone`, `locale` and `metadata` are not accepted); the gateway answers a missing or invalid field with `subscription_customer_error_code`. On subscription and marketplace routes every money member of the body, the filters and the answer must be canonical minor-unit text (`"9900"`; `"0"` for a free plan); a JSON number in an answer is `Error::Response`. `plans().create` checks `price`, the currency and the `billing` rule (`SUBSCRIPTION_BILLING_RULE_FIELDS`, `frequency` upper-cased, `interval` defaulting to 1). Cards are added from the checkout SDK's `paymentMethodToken`; a card-number field is refused. The portal-link routes live under `/api/panel/v1/subscriptions/portal` (the only panel paths the client reaches); `portal().create_sdk_session` returns the proof fields read at the envelope root, and `subscription_portal_url(&link, None)` gives the hosted URL. Helpers: `is_subscription_active`, `is_subscription_terminal`; values in `subscription_*` modules and `subscription_events`.

```rust
use serde_json::json;

let subscription = client.subscriptions().create(&json!({
    "customerId": customer_id,
    "planId": plan_id,
    "collectionMethod": "AUTO_CHARGE",
}), Some(&stored_key)).await?;
```

**KYC** (`client.kyc()`). `create_session` / `evidence_request` send `person` / `company` as `customer` with `customerType`, `metadata` as the `evidenceContextJson` text, check `sessionType` and `ttlMinutes` (1–1440), and put the optional key in the header and the body. `list_sessions` takes only `limit` and `cursor` (`pageSize` / `pageToken` are read as the same). The `kyc.*` webhook is the authority for the result; `kyc_assurance_meets(achieved, required)` and `is_kyc_session_terminal(status)` read it.

**Identity** (`client.identity()`). Device and account-linking signals, not verdicts: `is_identity_device_shared(&links, 2)` and `identity_link_reasons(&links)` read an `account_links` answer. `analyze_sync` / `analyze` send a replay-protection `requestNonce` (1-200 characters); the SDK generates one per call when you give none (the server refuses a synchronous analysis without it, `identity.analysis.nonce_required`). A repeated attempt of the same call carries the same nonce and gets the stored result; a nonce reused with a different body is refused (`identity.analysis.nonce_reuse`).

**Agent verification** (`client.identity().agents()`, API key only). When an AI agent calls your API or MCP tool without a browser, forward the HTTP message signature exactly as it reached your server and get evidence back, not a decision; your own rule decides and no payment is started:

```rust
let evidence = client.identity().agents().verify(&json!({
    "agentProof": {"httpSignature": {
        "signature": signature_header, "signatureInput": signature_input_header,
        "signatureAgent": signature_agent_header,
        "method": "POST", "authority": "shop.example.com", "path": "/mcp",
    }},
    "surface": "mcp",
    "idempotencyKey": "order-7f3a-0001",
    "mandateId": mandate_id, "amount": "12500", "currency": "TRY",
    "subjectRef": "customer-42", "consume": true,
})).await?;
// evidence["agent"]["classification"]: "verified_agent", "verification_failed", "none", ...
```

An agent that cannot be verified is an answer (`verification_failed` or `none`), not an error. Only HTTP message signatures are accepted: `agentProof.botTrust` is refused before sending; a missing `agentProof` is sent as `{}`. The idempotency key goes in the body (8–128 of `A-Z a-z 0-9 . _ : -`), not in a header: the same key returns the first answer (`replayed: true`) and never debits a mandate twice; the same key with another request is 409 `identity.agent_verify.idempotency_conflict`. `mandateId` needs `amount`; `amount` and `currency` go together; amounts are canonical minor-unit text. `proof.token` is present only when `proof.verifiable` is true.

**Agent mandates** (`client.identity().agent_mandates()`) record what a user allowed an agent to do: `create(&json!({"subject": {"type": "account", "id": ...}, "agent": {"issuerId": ...}, "limits": {"perTransactionMax": "50000", "totalMax": "200000", "currency": "TRY"}, "validUntil": "2027-01-08T00:00:00Z"}))`, `get(mandate_id)`, `list(&json!({"limit": 20, "status": "active"}))` (a `CursorPage`, newest first; send `next_cursor` back as `cursor`) and `revoke(mandate_id, Some("user_request"))`. `perTransactionMax` cannot exceed `totalMax`. A mandate that is not found (or another merchant's) is `Error::Api` with status 404 and code `identity.agent_mandate.not_found` (the gateway answers HTTP 404). Requests are checked before sending; errors name the field, never its value. Values: `IDENTITY_AGENT_*` lists and `identity_agent_error_code`.

**Action scope and two-step reservation.** A mandate can list what the agent may do (`actions`, codes from `IDENTITY_AGENT_ACTIONS` such as `transfer.fast` or `account.transactions_read`, or your own `custom:<name>`), which tools it may call (`tools`), on which host (`audience`), how much per time window (`velocity`) and above which amount the user must confirm (`confirmationAbove`). Mandates without these fields behave as before. To debit only when your tool really ran, hold the amount first, then confirm or give it back:

```rust
let tool_arguments = json!({"amount": "12500", "currency": "TRY", "recipient": "payee-001"});
let digest = IdentityAgents::arguments_digest(&tool_arguments)?; // "sha256:…"
let agents = client.identity().agents();
let evidence = agents.verify(&json!({
    "agentProof": {"httpSignature": signature},
    "surface": "mcp", "idempotencyKey": "order-42-attempt-1",
    "mandateId": mandate_id, "amount": "12500", "currency": "TRY", "subjectRef": "customer-42",
    "context": {"toolName": "create_transfer", "recipientRef": "payee-001"},
    "action": "transfer.fast", "argumentsDigest": digest, "reserve": true, "reserveTtlSeconds": 120,
})).await?;
// Present only when mandateReservation.performed is true and the outcome is allowed.
let reservation_id = evidence["mandateReservation"]["reservationId"].as_str().unwrap_or_default();
match run_your_transfer_tool(&tool_arguments).await {
    Ok(_) => {
        agents.commit_reservation(reservation_id, &json!({
            "amount": "12500", "argumentsDigest": digest, "idempotencyKey": "order-42-commit-1",
        })).await?;
    }
    Err(_) => {
        agents.release_reservation(reservation_id, &json!({"idempotencyKey": "order-42-release-1"})).await?;
    }
}
```

`reserve` and `consume` cannot both be true; `reserveTtlSeconds` (10-900, default 300) needs `reserve: true`; a hold that is neither committed nor released is given back when it expires. Commit and release answer `outcome` (`IDENTITY_AGENT_RESERVATION_OUTCOMES`) with `applied`; a committed hold is never reversed; a reservation that is not found is `Error::Api` with status 404 and code `identity.agent_mandate.reservation_not_found`. With `action`, `amount` is no longer required with a mandate (actions that move no money); the context may carry `accountRef`, `lookbackDays` (0-3660), `instrumentRef` and `institutionRef`. `arguments_digest` is `sha256:` and the hex SHA-256 of the canonical JSON (RFC 8785) of the value, with members sorted; whole numbers only, decided by value (`1.0` is `1`): pass amounts and decimals as strings, or it is `Error::Invalid`. The mandate is evidence: it does not start or stop a payment; your own rule decides.

**Integrity.** `"integrity": {"requireBodyBound": true}` in the create request makes the mandate refuse a call whose agent signature does not cover the request body (forward `contentDigest` and `bodyDigest`, see below): nothing is debited or held and the reason is `body_not_bound`. `"requireBodyBound"` on an action overrides it for that action type. The mandate answer shows `integrity` and `actions[].requireBodyBound` when set.

**User confirmation with a passkey.** When a mandate asks for the user's confirmation (an action with `requiresConfirmation`, or an amount above `confirmationAbove`), the user confirms with a passkey on your own domain. Register the passkey's public key once, get a single-use challenge, let your page run the passkey prompt, then send the assertion:

```rust
// Once, after the user created a passkey on your page: register its public key (a JWK).
client.identity().agent_confirmation_keys().register(&json!({
    "subject": {"type": "account", "id": "customer-42"},
    "credentialId": credential_id,
    "publicKey": {"kty": "EC", "crv": "P-256", "x": x, "y": y},
    "algorithm": "ES256",
    "rpId": "shop.example.com",
})).await?;

// A held amount, in three steps: reserve (verify with "reserve": true) → confirm → your tool → commit.
let challenge = agents.create_reservation_confirmation_challenge_with(reservation_id, &json!({
    "recipientDisplay": "TR** **** **** **** **** **26",   // masked by you: at most 6 digits, not stored
})).await?;
if !IdentityAgents::verify_confirmation_challenge(&challenge)
    || challenge["context"]["reservationId"] != reservation_id
    || challenge["context"]["amount"] != "12500"
{
    // Not bound to its context, or not the transaction you are about to run: do not prompt.
    agents.release_reservation(reservation_id, &json!({"idempotencyKey": "order-42-release-1"})).await?;
    return Ok(());
}
// Your page first shows challenge["statement"] exactly as returned (action, amount, currency, recipient,
// agentPublisher). Only when the user accepts it does it call navigator.credentials.get({ publicKey: {
// challenge: <challenge["challenge"], base64url-decoded>, rpId: "shop.example.com", allowCredentials: [...] } })
// and post the result back to your server.
let confirmed = agents.confirm_reservation(reservation_id, &json!({
    "idempotencyKey": "order-42-confirm-1",
    "confirmation": {
        "type": "webauthn", "challengeId": challenge["challengeId"],
        "credentialId": credential_id, "clientDataJSON": client_data_json,
        "authenticatorData": authenticator_data, "signature": signature,   // all base64url
    },
})).await?;
if confirmed["outcome"] != "confirmed" {
    // confirmation_invalid (see confirmationReason), reservation_expired, ...: do not run the tool.
    agents.release_reservation(reservation_id, &json!({"idempotencyKey": "order-42-release-1"})).await?;
    return Ok(());
}
match run_your_transfer_tool(&tool_arguments).await {
    // The hold is confirmed: the commit needs no assertion. The binding fields are optional; each is
    // compared with the confirmed hold only when given.
    Ok(()) => {
        agents.commit_reservation(reservation_id, &json!({
            "amount": "12500", "argumentsDigest": digest, "idempotencyKey": "order-42-commit-1",
            "currency": "TRY", "action": "transfer.fast", "recipientRef": "payee-001",
            "agentKeyId": "agent-key-2026-01",
        })).await?;
        let receipt = agents.get_reservation_receipt(reservation_id).await?;   // stored at commit
    }
    // On failure the release gives the amount back.
    Err(_) => {
        agents.release_reservation(reservation_id, &json!({"idempotencyKey": "order-42-release-1"})).await?;
    }
}
```

The reservation challenge is derived: `challenge` = base64url(SHA-256(`serverNonce` bytes ‖ `contextDigest` bytes)) and `contextDigest` = SHA-256 of the canonical JSON of `context` (mandate, reservation, action, amount, currency, recipient hash when the hold has one, arguments digest, agent publisher, agent key, expiry). `IdentityAgents::verify_confirmation_challenge(&answer)` recomputes both and compares them in constant time; a context whose `typ` is not `agent_confirmation_context`, whose `v` is not 1 or with a member that is not a string or null does not verify, and `contextDigest` may be left out. It does not check that the context is your transaction, so compare `context` with your own record. `IdentityAgents::confirmation_context_digest(&context)` and `IdentityAgents::derive_confirmation_challenge(server_nonce, context_digest)` compute the two values on their own. Show `statement` (`action`, `amount`, `currency`, `recipient` when you sent one, `agentPublisher`) to the user before the passkey prompt, exactly as returned. `create_reservation_confirmation_challenge(reservation_id)` is the same call without a recipient. A `recipientDisplay` is sent as given (the server trims it). One that is longer than 128 characters, blank, carries a control character or more than 6 digits is `Error::Invalid` before sending (the message never carries the value).

Commit binding: `currency`, `action`, `recipientRef` (hashed by the server, never stored) and `agentKeyId` (the `keyid` of the agent call that runs the tool) are checked only when given. A mismatch answers `outcome` `currency_mismatch`, `action_mismatch`, `recipient_mismatch` or `agent_key_mismatch` with `applied: false`; the hold stays open.

Receipt: `agents().get_reservation_receipt(reservation_id)` returns the receipt stored at commit: `receipt` (the agent verification with `verificationId`, `bodyBound` and the signature digest; the hold; the user's confirmation with the credential hash, challenge, context and statement digests; the commit time), `receiptDigest` (SHA-256 of its canonical JSON), `signingAlg`, `verifiable`, and `receiptJws` / `signingKid` only when `verifiable` (asymmetric signature). After the customer's data was erased `receipt` is `null` and `subjectErasedAt` is set. A hold without a receipt (not committed) is `Error::Api` with status 404 and code `identity.agent_mandate.receipt_not_found`.

`confirm_reservation` verifies the assertion and records it on the hold; the hold stays `reserved` (same expiry) and can still be released. Its `outcome` is `confirmed` (already confirmed: `confirmed` with `applied: false`), `confirmation_invalid` with `confirmationReason`, `reservation_expired`, `reservation_committed` or `reservation_released`. You can also send the assertion directly as `confirmation` of `commit_reservation`. Commit, confirm and release answers always carry `userConfirmed` (a verified confirmation is recorded on the hold). When the mandate itself was confirmed with a passkey, a verify that debits or holds reads `agent.mandate.userConfirmed: true`; that is not a confirmation of this use.

A mandate itself can be confirmed: `agent_mandates().create_confirmation_challenge(&request)` with the exact request you will create, then `create` with the same request plus `confirmation`; the mandate then reads `userConfirmation` (`method` `passkey`, `confirmed`, `confirmedAt`, `credentialIdHash`). An assertion that does not verify is 400 `identity.agent_mandate.confirmation_invalid` with `details.reason` (`IDENTITY_AGENT_CONFIRMATION_REASON_CODES`). When a hold needs confirmation, a commit without it answers `confirmation_required` and the hold stays open; a one-step debit (`consume: true`) is refused with `confirmation_required`, so use reserve → confirm → commit. `agent_confirmation_keys().list(&json!({"subject": {...}, "status": "active"}))` (the customer id travels in the body) and `revoke(key_id)`; the public key and the raw credential id are never returned. `agent_mandates().list_reservations(mandate_id, &json!({"status": "reserved"}))` lists a mandate's holds with their state. The SDK checks the shape and sizes of the assertion only; Lunixi verifies it against the registered key.

**Body binding, policy recommendation and verification records.** If the agent's signature covers the request body (`content-digest`), forward the `Content-Digest` header as `contentDigest` and the digest of the body you received as `bodyDigest`: `IdentityAgents::content_digest(&body_bytes)` returns `sha-256=:<base64>:` (bytes as they are, a `&str` as UTF-8). The raw body is never sent. The answer carries `bodyBound` (and `bodyDigestAlgorithm` when bound). When you chose an agent policy in the panel (`strict`, `balanced` or `observe`), verify answers carry `recommendation` (`decision` `allow`, `deny` or `require_confirmation`, `reasonCodes`, `policy`, `policyVersion`; with `observe` also `wouldDecide`). It is advice about the agent's call: it never starts or stops a payment and is not a fraud decision; your own rule still decides, and a hold made by the call stays held until you release it. `agents().get_policy()` reads the chosen policy (changed in the panel only). `agents().list_verifications(&json!({"recommendation": "deny", "createdFrom": "2026-12-01T00:00:00Z"}))` and `get_verification(verification_id)` read the durable record of every verification; a record that is not found is `Error::Api` with status 404 and code `identity.agent_verification.not_found`.

**Agent sessions.** An agent can log in with the user's mandate instead of the user's password. `open_session` verifies the agent's signature, debits one `auth.login` from the mandate and opens a short-lived session bound to the mandate, the customer and the agent (publisher and signing key). On each later call, `introspect_session` (or `verify` with `sessionToken`) tells whether the session is still valid and whether the calling agent is the one that opened it. Lunixi only records the session and reports its state: whether to let the agent in is your decision, and your own site session is not touched.

```rust
let agents = client.identity().agents();

// Login: the agent signed its login request to your server.
let login = agents.open_session(&json!({
    "agentProof": {"httpSignature": login_signature},
    "surface": "mcp",
    "mandateId": mandate_id,
    "subjectRef": "customer-42",
    "idempotencyKey": "login-42-0001",
    "ttlSeconds": 900,
    "idleTimeoutSeconds": 300,
    "context": {"toolName": "login"},
})).await?;
let session = &login["session"];
if session["opened"] != true {
    return refuse_login(&session["reason"]); // gate on session.opened, not on HTTP 200
}
if session["tokenReturned"] == true {
    // The token is returned once. Keep it on your server (encrypted at rest), never in a URL or a log.
    session_store.save("customer-42", &session["id"], &session["token"]).await?;
}

// Each later agent call: the agent presents the token; check it with the signature of this call.
let state = agents.introspect_session(&json!({
    "sessionToken": presented_token,
    "agentProof": {"httpSignature": call_signature},
})).await?;
if state["session"]["status"] != "active" || state["session"]["binding"] != "matched" {
    return refuse_call(); // ended, expired, not_found, or another agent presented the token
}

// Logout.
let session_id = session["id"].as_str().unwrap_or_default();
agents.end_session(session_id, &json!({"endReason": "logout"})).await?;
```

The mandate must be created with action catalog version 2 or later and allow `auth.login` (`IDENTITY_AGENT_ACTIONS`: `auth.login`, `auth.token_refresh`, `auth.logout`, `auth.signup`, `auth.password_reset`, `auth.session_list`; nature `access`); a mandate created earlier answers `opened: false` with `catalog_version_unsupported`, a mandate with 10 open sessions `session_limit`. A replay with the same `idempotencyKey` returns the same session id with `tokenReturned: false` and no `token` (`replayed: true`): use the token of the first answer. `ttlSeconds` is 60-86400 (default 900, never past the mandate's `validUntil`); `idleTimeoutSeconds` is 60-3600 and is renewed on every valid use. `verify` with `sessionToken` answers `session` (`status`, `binding`) and does not debit or hold when the session is not active (`session_not_active`) or the calling agent did not open it (`session_binding_mismatch`); with an agent policy these are also recommendation reason codes. `list_verifications(&json!({"sessionId": id}))` filters the records, and each record carries `sessionId`. `introspect_session` answers `not_found` for an unknown token and for another merchant's token alike; `binding` (`IDENTITY_AGENT_SESSION_BINDINGS`) is present only when you sent `agentProof`. `refresh_session(session_id, &json!({"idempotencyKey": ..., "ttlSeconds": ...}))` extends an active session (the token does not change; the mandate must allow `auth.token_refresh`); `refreshed: false` is an answer with a `reason`. `end_session(session_id, &Value::Null)` is idempotent (`ended: false` when already over); `endReason` is `logout` (default) or `ended_by_merchant`. Revoking the mandate or erasing the customer ends its sessions at once. `agent_mandates().list_sessions(mandate_id, &json!({"status": "active"}))` lists the sessions of a mandate (never the token). The token never appears in an `Error::Invalid` message or a URL; the answer of `open_session` is a `serde_json::Value` that holds it: do not log it.

**One customer's mandates.** `agent_mandates().search(&json!({"subjectRef": ..., "status": ..., "issuerId": ..., "limit": ..., "cursor": ...}))` lists every mandate one customer granted (delegated mandates of the same customer included), newest first, as a `CursorPage` like `list`. The customer id travels in the request body, never in a URL, and Lunixi does not store it; `subjectRef` is checked like `revoke_all`. For the next page send the same request with `"cursor": page.next_cursor` while `page.has_more`.

```rust
let page = client.identity().agent_mandates()
    .search(&json!({"subjectRef": "customer-42", "status": "active", "limit": 50}))
    .await?;
for mandate in &page.items {
    println!("{} {}", mandate["id"], mandate["agent"]["issuerId"]);
}
```

**Emergency stop and bulk revoke.** The emergency stop suspends every agent operation of your account at once; bulk revoke withdraws every mandate of one customer or of one agent publisher.

```rust
let agents = client.identity().agents();
let mandates = client.identity().agent_mandates();

// Stop: no agent debit, hold, confirmation, commit, session opening or refresh until you resume.
agents.set_emergency_stop(&json!({"suspended": true, "reason": "suspected agent abuse"})).await?;

// Revoke every mandate of one customer (or "issuerId": every mandate granted to one publisher), 500 per call.
let request = json!({"subjectRef": "customer-42", "reason": "customer_request"});
loop {
    let result = mandates.revoke_all(&request).await?;
    if result["hasMore"] != true {
        break; // the same request again while hasMore is true
    }
}

// Resume.
agents.set_emergency_stop(&json!({"suspended": false})).await?;
```

While the stop is on, a debit or hold answers `agent_operations_suspended` (mandate outcome, `mandateConsumption.skippedReason`), commit and confirm answer the outcome `agent_operations_suspended` with the hold left open, and opening or refreshing a session is refused with the same reason. `verify` still returns evidence about who the agent is; with an agent policy the recommendation is `deny` with `agent_operations_suspended`. Ending sessions, revoking mandates and releasing holds keep working. `reason` is required when turning the stop on (at most 256 characters, not blank; refused before sending otherwise); a blank reason is not sent when turning it off; setting the current state again changes nothing (`changed: false`). `get_emergency_stop()` answers who changed it, when and why, with recent changes; policy history entries written by the stop carry `change: "emergency_stop"`. `revoke_all` takes exactly one of `subjectRef` and `issuerId` (refused before sending otherwise); each mandate is revoked like `revoke`: its open holds are released (`releaseReason` `mandate_revoked`), its sessions end and its delegated mandates are revoked too, at most `IDENTITY_AGENT_REVOKE_ALL_BATCH_LIMIT` (500) per call.

**Delegation chains.** A mandate created with `"delegation": {"allowed": true, "maxDepth": 2}` lets its agent hand a narrower mandate to another publisher's agent. You create the delegated mandate on behalf of the delegating agent, forwarding that agent's signature:

```rust
let child = client.identity().agent_mandates().create_delegation(&parent_mandate_id, &json!({
    "subject": {"type": "account", "id": "customer-42"},
    "agent": {"issuerId": "partner-agent.example"}, // the publisher receiving the delegation
    "limits": {"perTransactionMax": "10000", "totalMax": "50000", "currency": "TRY"},
    "validUntil": "2027-01-15T00:00:00Z",
    "agentProof": {"httpSignature": delegating_agent_signature}, // verified like verify, replay-protected
    "idempotencyKey": "deleg-42-0001",
})).await?;
// child: parentMandateId, rootMandateId, depth, delegatedByIssuerId, replayed
```

The delegated mandate must fit inside its parent: same customer and currency, scope a subset, every limit at most the parent's, validity inside the parent's, depth at most `delegation.maxDepth` (1-3; the root is depth 0). Constraints you leave out (count, lists, tools, actions, windows, confirmation threshold, body rule) are inherited from the parent by the server; the money limits follow the same rule as a create (left out only for catalog actions alone). Every use of the delegated mandate also counts against every ancestor; a refusal anywhere in the chain carries `refusedByMandateId` (and reasons `parent_not_active`, `issuer_inactive`). A refusal is `Error::Api` 400 `identity.agent_mandate.delegation_refused` with `details.field` and `details.reason` (`IDENTITY_AGENT_DELEGATION_REFUSAL_REASONS`); a delegated mandate takes no passkey `confirmation`. `get_chain(mandate_id)` answers the ancestors (root first) and the direct delegated mandates (ids, depth, status, publishers only); `list(&json!({"parentMandateId": id}))` pages through the direct delegated mandates. The receipt of a hold committed under a delegated mandate carries `chain`; an ancestor's reservation list shows the mirror of that hold with `delegatedFromMandateId`.

**Mandates that move no money.** When every action of a mandate moves no amount (data reads, access, settings), `limits` may be left out: `create(&json!({"subject": ..., "agent": ..., "actions": [{"code": "account.balance_read"}], "validUntil": ...}))`. Leaving the money limits out needs `actions` made of catalog codes only (`IDENTITY_AGENT_ACTIONS`, no `custom:` or unknown code), and then `confirmationAbove` and `velocity[].maxAmount` are refused before sending; which catalog actions carry no amount is the server's decision. Such a mandate refuses any use with an amount (`amount_not_allowed`), and its answer has `limits.perTransactionMax`, `totalMax` and `currency` `null`: read them with `as_str()` and handle `None`.

**Trust layers and agent history.** "Verified" is not the same as "trusted": a verified publisher signature says who the agent is, not that it behaves well. Add `"include": ["trust", "agentHistory"]` to `verify`: the answer then names the layers separately (`trust`: `publisher` — `verified`, `unverified` or `failed` —, `session`, `bodyBound`, `userConfirmed`, `history`) and adds the facts your account has about the publisher (`agentHistory`, `null` when unknown). History is facts, not a score: first and last seen, verifications and failed proofs for the last 24 hours and 30 days (this call excluded); no customer data, and it does not change the recommendation. With more than 10,000 verifications in 30 days `windowCapped` is true and the 30-day counts are a lower bound. `agents().get_issuer_history("agent.example")` (or `get_issuer_history_with(issuer_id, &json!({"keyId": "agent-key-2026-01"}))`) answers the full facts of one publisher registered for your account (also mandate refusals by reason, invalid confirmations, ended sessions by reason); the issuer id is percent-encoded in the path, and a publisher that is not registered is `Error::Api` 404 `identity.agent_history.issuer_not_found`.

**Agent endpoint domains and the publisher directory.** If your MCP or API server answers on a host that is not one of the origins of your identity publishable keys, register it as an agent endpoint domain; the agent signature's `@authority` may then be that host. Passkey origins are not affected.

```rust
let agents = client.identity().agents();
agents.add_endpoint_domain(&json!({"domain": "mcp.shop.example"})).await?;
let domains = agents.list_endpoint_domains().await?; // items, maxItems
agents.remove_endpoint_domain(&domain_id).await?;

// Known agent publishers curated by Lunixi: enable one instead of registering it by hand.
let directory = agents.list_publisher_directory().await?; // items
agents.enable_publisher_directory_entry("example-agent").await?;
agents.disable_publisher_directory_entry("example-agent").await?;
```

A domain is a host with an optional port (`api.shop.example:8443`): no scheme, path, wildcard, user info, whitespace or IP address, at least two labels; one the server would refuse is `Error::Invalid` before sending (`IDENTITY_AGENT_ENDPOINT_DOMAIN_REJECTIONS` lists the reasons). Adding a registered domain again answers `added: false`; at most 50 per account (one more is 409 `identity.agent_endpoint_domain.limit_reached`). Enabling a directory entry is idempotent (`changed: false`); a suspended entry is 409 `identity.agent_publisher_directory.entry_suspended`, a publisher you registered by hand 409 `identity.agent_publisher_directory.issuer_conflict`, an unknown entry 404. When Lunixi suspends an entry, the publisher becomes inactive for every account that enabled it (no verification, mandate debits stop with `issuer_inactive`).

**Marketplace** (`client.marketplace()`). Split charges take the seller legs as a JSON array of `{subDealerId, amountMinor, scenario?}` (`scenario` a JSON object; `serde_json::to_value(&sellers)` of `MarketplaceSeller` values gives the same legs) and `multi_seller_policy` (`ALL_OR_NOTHING` by default); the legs must add up to `amount`, or nothing is sent. They require a persisted `Idempotency-Key` of 16–128 characters, like every payment mutation here. `charge_marketplace_card2d` / `3d` also require the fields of `MARKETPLACE_CHARGE_REQUIRED_FIELDS`, at least one basket item and complete order details; `price` / `paidPrice` and a non-boolean `preauth` are refused. Card data is sent as given and never put in an error. `create_checkout_intent` turns an answer without a token or form into `Error::Api`. `marketplace_onboarding_url(&link, None)` gives the dealer onboarding URL.

## Raw webhooks and durable replay processing

```rust
let verifier = lunixi::WebhookVerifier::new(vec![
    std::env::var("LUNIXI_WEBHOOK_SECRET")?,
])?;
let event = verifier.verify(raw_body, headers)?;
```

Read the bounded raw bytes **before** JSON middleware. Headers use `reqwest::header::HeaderMap` (HTTP 1.x header types); adapt your framework without combining duplicate identity headers. HMAC-SHA256 covers `eventId + "." + exactTimestamp + "." + rawBody`, using constant-time verification. Freshness defaults to five minutes; `with_tolerance` allows 1–900 seconds and cannot disable it. The signed JSON body must include `type`; signed ID/type and header mismatches fail closed. Unknown signature schemes do not authorize a request. Up to three current/previous secrets support rotation.

Verification authenticates the event but does not consume its ID. With feature `sqlite`:

```rust
let inbox = lunixi::SqliteInbox::new(merchant_scope)?;
lunixi::SqliteInbox::ensure_schema(&connection)?; // startup / migration only
let applied = inbox.process(&mut connection, &event, |transaction| {
    // Match the event to the stored order and verified final payment fields.
    // Update order state and outbox rows using THIS transaction.
    apply_verified_order_transition(transaction, &event)
})?;
```

`connection` is your `rusqlite::Connection`; `apply_verified_order_transition` is your application adapter. Run synchronous SQLite work in a blocking worker rather than a Tokio request executor. Marker and state commit together; duplicates skip the callback; an ID reused with a different payload fails closed; callback/storage failure rolls back the marker so delivery can be retried. Use separate merchant scopes, retain markers for your replay policy and use an outbox for network effects. For another database, implement the same unique event marker + payload hash + business update transaction contract.

The [durable receipt example](examples/durable_webhook.rs) verifies a raw delivery from stdin and stores only event IDs/types alongside the replay marker. It is a runnable receipt consumer, not an order fulfillment implementation. Request a fresh dashboard replay for old events; never bypass timestamp checks. Do not acknowledge a persistence failure with HTTP 2xx in your HTTP adapter.

## Examples and development

```sh
cargo run --example checkout
cargo run --features sqlite --example durable_webhook < raw-webhook.json
```

Checkout requires `LUNIXI_BASE_URL`, TEST-only `LUNIXI_KEY_ID`, `LUNIXI_PRIVATE_KEY_PEM` and persisted `LUNIXI_ORDER_ID` / `LUNIXI_ATTEMPT_KEY`. The receipt consumer requires `LUNIXI_WEBHOOK_SECRET`, `LUNIXI_EVENT_ID`, `LUNIXI_SIGNATURE_TIMESTAMP`, `LUNIXI_SIGNATURE` from an authentic delivery. Supply secrets securely; `.env` is not loaded automatically. No actual credentials ship in the repository.

```sh
cargo fmt --all --check
cargo test --locked --all-targets --all-features
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --doc --all-features
cargo audit
cargo deny --all-features check advisories licenses sources
cargo package --locked --allow-dirty --all-features
```

CI uses pinned actions and installs pinned security tools. Tests use genuine local TLS, independently generated Node.js JSON/Ed25519/HMAC fixtures and persistent SQLite files for rollback/restart/concurrent replay cases. All fixture keys/secrets are synthetic. No live merchant calls are required. See [contributing](CONTRIBUTING.md) and [security](SECURITY.md).

## Merchant-page integration example

The source checkout example includes [checkout_presentation.rs](https://github.com/Lunixi-Payment/lunixi-rust/blob/main/examples/support/checkout_presentation.rs): `render_checkout_html(token, nonce)` mounts the official form, while `hosted_checkout_url(paymentPageUrl)` validates an optional redirect. Adapt them in an existing authorized, CSRF-protected merchant controller. `LUNIXI_CHECKOUT_MODE` defaults to `embedded`; `hosted` is explicit. The CLI never prints the generated HTML/token/URL. These are example helpers, not additional SDK product APIs.

Before upgrading from 0.x, follow [the money-string migration](MIGRATION-1.0.md).

### Card rewards

See [Card rewards](docs/card-rewards.md) for signed balance queries, approved reward selections on direct or split payments, and allocation reporting.
