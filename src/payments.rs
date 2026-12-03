use crate::{
    Client, Error, Method, Request, Response, Result,
    client::{require_key, valid_id},
    order_details::{OrderDetailsScope, assert_order_details},
};
use serde::{Serialize, Serializer};
use serde_json::{Value, json};

/// Largest integer represented exactly by JavaScript JSON numbers.
pub const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

/// Result codes of `void` on a `PROCESSING` payment with an open request
/// waiting for the buyer (Request to Pay approval — also
/// `DENIZBANK_REQUEST_TO_PAY` —, bank transfer instruction, QR): the request
/// is cancelled through the shared cancellation and the envelope's `code`
/// (`Response::envelope`, or `Error::Api` `code` when the answer is not 2xx)
/// is the result. Follow the final state with `get` or the webhook.
pub mod payment_pending_action {
    /// The request was closed, no money moved; the payment is `FAILED`.
    pub const CANCELLED: &str = "payment.pending_action.cancelled";
    /// The buyer paid during the cancellation; the payment is `CAPTURED`.
    pub const ALREADY_COMPLETED: &str = "payment.pending_action.already_completed";
    /// The provider does not withdraw the request now; it stays open (the
    /// buyer can reject it in their bank).
    pub const NOT_CANCELLABLE: &str = "payment.pending_action.not_cancellable";
    /// The result is being verified; the payment is `NEEDS_RECONCILIATION`.
    pub const CANCEL_UNCONFIRMED: &str = "payment.pending_action.cancel_unconfirmed";
    /// Nothing is open; try again in a few seconds.
    pub const NOT_OPEN: &str = "payment.pending_action.not_open";
    /// The request is being processed; try again in a few seconds.
    pub const BUSY: &str = "payment.pending_action.busy";
    /// Every code.
    pub const ALL: &[&str] = &[
        CANCELLED,
        ALREADY_COMPLETED,
        NOT_CANCELLABLE,
        CANCEL_UNCONFIRMED,
        NOT_OPEN,
        BUSY,
    ];
}
/// Smallest installment count in `enabled_installments` (single payment).
pub const MIN_ENABLED_INSTALLMENT: u8 = 1;
/// Largest installment count accepted in `enabled_installments`.
pub const MAX_ENABLED_INSTALLMENT: u8 = 36;
/// Buyer details sent only to the gateway. Do not log customer data.
///
/// Every payment endpoint requires the buyer
/// ([`BUYER_REQUIRED_FIELDS`](crate::BUYER_REQUIRED_FIELDS)); `ip` is the
/// buyer's browser IP and may be left out on checkout intents only (the
/// Lunixi form takes it from the browser). The endpoint checks the fields
/// before sending, not this type.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Buyer {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    pub surname: String,
    pub identity_number: String,
    pub email: String,
    pub gsm_number: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ip: Option<String>,
    pub city: String,
    pub country: String,
    pub zip_code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_login_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_address: Option<String>,
}
/// Billing or shipping address. Every field is required
/// ([`ADDRESS_REQUIRED_FIELDS`](crate::ADDRESS_REQUIRED_FIELDS)).
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Address {
    pub contact_name: String,
    pub address: String,
    pub city: String,
    pub country: String,
    pub zip_code: String,
}
/// Checkout line. Price is the line total in integer minor units. `category1`
/// is required ([`BASKET_ITEM_REQUIRED_FIELDS`](crate::BASKET_ITEM_REQUIRED_FIELDS)).
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BasketItem {
    pub id: String,
    pub name: String,
    pub item_type: String,
    pub price: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category1: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category2: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insurance_category: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub insurance_types: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insurance_data: Option<Value>,
    /// Optional Lunixi product category code, sent as `productCategory`; use a
    /// [`product_category`](crate::product_category) constant. Used by payment
    /// methods with legal installment limits (e.g. shopping loan) and other
    /// platform features. `None` omits the field; the API rejects unknown codes.
    #[serde(rename = "productCategory", skip_serializing_if = "Option::is_none")]
    pub product_category: Option<String>,
}
impl BasketItem {
    /// Creates a physical or virtual line. Validated when creating the intent.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        item_type: impl Into<String>,
        price: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            item_type: item_type.into(),
            price: price.into(),
            category1: None,
            category2: None,
            insurance_category: None,
            insurance_types: vec![],
            insurance_data: None,
            product_category: None,
        }
    }
}
/// Checkout form request. Amount excludes provider-calculated installment
/// fees. There is deliberately no raw card or removed root amount field.
///
/// The order details are required: `buyer`, `billing_address` and at least
/// one entry in `basket_items` (`shipping_address` too when an item is
/// `PHYSICAL`). `buyer.ip` may be left out: the Lunixi form takes it from
/// the buyer's browser. `create_intent` names the missing paths before any
/// request ([`Error::MissingOrderDetails`]).
///
/// `enabled_installments` lists the installment counts the hosted form may
/// offer for this payment, e.g. `Some(vec![1, 2, 3])`; `Some(vec![1])` allows
/// a single payment only. The form shows only the counts also allowed by the
/// panel settings, the card and the platform maximum; `None` means no
/// restriction. Counts are 1–36, distinct and include 1, otherwise
/// `create_intent` fails before any request. Sent in ascending order.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntentRequest {
    pub amount: String,
    pub currency: String,
    pub order_id: String,
    pub callback_url: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub basket_items: Vec<BasketItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buyer: Option<Buyer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub billing_address: Option<Address>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shipping_address: Option<Address>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preauth: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub customer_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_user_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payment_method: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wallet_provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payment_channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payment_group: Option<String>,
    #[serde(rename = "force3D", skip_serializing_if = "Option::is_none")]
    pub force_3d: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Value>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ascending_installments"
    )]
    pub enabled_installments: Option<Vec<u8>>,
    /// Pins the payment to a provider and/or one of your connections
    /// ([`RoutingPin`](crate::RoutingPin)). The pin is written to the intent;
    /// the browser never sees it. `STRICT`: the form offers only the methods
    /// the target supports.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routing: Option<crate::RoutingPin>,
}
impl IntentRequest {
    /// Creates a checkout form request from trusted server-side order values.
    pub fn new(
        amount: impl Into<String>,
        currency: impl Into<String>,
        order_id: impl Into<String>,
        callback_url: impl Into<String>,
    ) -> Self {
        Self {
            amount: amount.into(),
            currency: currency.into(),
            order_id: order_id.into(),
            callback_url: callback_url.into(),
            basket_items: vec![],
            buyer: None,
            billing_address: None,
            shipping_address: None,
            metadata: None,
            preauth: None,
            locale: None,
            description: None,
            customer_id: None,
            card_user_key: None,
            payment_method: None,
            wallet_provider: None,
            payment_channel: None,
            payment_group: None,
            force_3d: None,
            settings: None,
            enabled_installments: None,
            routing: None,
        }
    }
    pub(crate) fn validate(&self) -> Result<()> {
        if let Some(pin) = &self.routing {
            pin.validate()?;
        }
        money(&self.amount)?;
        currency(&self.currency)?;
        if self.order_id.trim().is_empty() || self.order_id.len() > 200 {
            return Err(Error::Invalid("order ID"));
        }
        https_callback_url(&self.callback_url)?;
        if let Some(counts) = &self.enabled_installments {
            enabled_installments(counts)?;
        }
        if !self.basket_items.is_empty() {
            let mut total = 0i64;
            for item in &self.basket_items {
                money(&item.price)?;
                if item.id.trim().is_empty()
                    || item.name.trim().is_empty()
                    || !["PHYSICAL", "VIRTUAL"].contains(&item.item_type.as_str())
                {
                    return Err(Error::Invalid("basket item"));
                }
                total = total
                    .checked_add(money(&item.price)?)
                    .ok_or(Error::Invalid("basket total"))?;
            }
            if total != money(&self.amount)? {
                return Err(Error::Invalid("basket total must equal amount"));
            }
        }
        Ok(())
    }
}
/// An absolute HTTPS URL without credentials or fragment.
pub(crate) fn https_callback_url(value: &str) -> Result<()> {
    let u = reqwest::Url::parse(value).map_err(|_| Error::Invalid("callback URL"))?;
    if u.scheme() != "https"
        || u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.fragment().is_some()
    {
        return Err(Error::Invalid("HTTPS callback URL"));
    }
    Ok(())
}
/// A non-empty list of distinct counts from 1 to 36 that contains 1. A
/// duplicate is an error; it is not removed.
pub(crate) fn enabled_installments(counts: &[u8]) -> Result<()> {
    if counts.is_empty() {
        return Err(Error::Invalid(
            "enabled installments: empty list (use None for no restriction)",
        ));
    }
    let mut seen = [false; MAX_ENABLED_INSTALLMENT as usize + 1];
    for &count in counts {
        if !(MIN_ENABLED_INSTALLMENT..=MAX_ENABLED_INSTALLMENT).contains(&count) {
            return Err(Error::Invalid("enabled installments: counts must be 1-36"));
        }
        if seen[count as usize] {
            return Err(Error::Invalid("enabled installments: duplicate count"));
        }
        seen[count as usize] = true;
    }
    if !seen[MIN_ENABLED_INSTALLMENT as usize] {
        return Err(Error::Invalid("enabled installments: must contain 1"));
    }
    Ok(())
}
pub(crate) fn ascending_installments<S: Serializer>(
    counts: &Option<Vec<u8>>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    let mut sorted = counts.clone().unwrap_or_default();
    sorted.sort_unstable();
    sorted.serialize(serializer)
}
pub(crate) fn money(n: &str) -> Result<i64> {
    crate::money::parse_minor(n, true, false)
}
pub(crate) fn currency(s: &str) -> Result<()> {
    if s.len() == 3 && s.bytes().all(|c| c.is_ascii_uppercase()) {
        Ok(())
    } else {
        Err(Error::Invalid("uppercase currency"))
    }
}
/// Typed payment lifecycle facade sharing the client's transport and cache.
pub struct Payments<'a> {
    pub(crate) client: &'a Client,
}
impl Client {
    /// Returns the payment facade; no independent HTTP client is constructed.
    pub fn payments(&self) -> Payments<'_> {
        Payments { client: self }
    }
}
impl Payments<'_> {
    /// Creates an intent using an already persisted attempt idempotency key.
    /// The order details are checked before sending (`buyer.ip` optional).
    pub async fn create_intent(&self, request: &IntentRequest, key: &str) -> Result<Response> {
        request.validate()?;
        require_key(key)?;
        let body = serde_json::to_value(request).map_err(|_| Error::Invalid("intent JSON"))?;
        assert_order_details(&body, "A payment intent", OrderDetailsScope::CheckoutIntent)?;
        self.client
            .send(
                Request::new(Method::POST, "/api/v1/payments/intents")
                    .json(body)
                    .idempotency_key(key),
            )
            .await
    }
    /// Reads authoritative gateway state for reconciliation.
    pub async fn get(&self, id: &str) -> Result<Response> {
        self.client
            .send(Request::new(
                Method::GET,
                format!("/api/v1/payments/{}", valid_id(id)?),
            ))
            .await
    }
    /// Lists payments, preserving the gateway envelope and pagination metadata.
    pub async fn list(&self, query: Vec<(String, String)>) -> Result<Response> {
        let mut r = Request::new(Method::GET, "/api/v1/payments");
        r.query = query;
        self.client.send(r).await
    }
    /// Lists enabled method/provider capabilities; optional method filter.
    /// The code must match `^[A-Z][A-Z0-9_]{0,31}$`; `QR` is sent as `QR_CODE`.
    pub async fn methods(&self, payment_method: Option<&str>) -> Result<Response> {
        let mut r = Request::new(Method::GET, "/api/v1/payments/methods");
        if let Some(m) = payment_method {
            r.query.push((
                "paymentMethod".into(),
                crate::payment_method::normalize(m)?.into(),
            ))
        }
        self.client.send(r).await
    }
    /// Captures all authorized funds when amount is None, otherwise partially.
    pub async fn capture(&self, id: &str, amount: Option<&str>, key: &str) -> Result<Response> {
        self.mutation("capture", id, amount, None, key).await
    }
    /// Refunds the refundable total when amount is None, otherwise partially.
    pub async fn refund(
        &self,
        id: &str,
        amount: Option<&str>,
        reason: Option<&str>,
        key: &str,
    ) -> Result<Response> {
        self.mutation("refund", id, amount, reason, key).await
    }
    async fn mutation(
        &self,
        action: &str,
        id: &str,
        amount: Option<&str>,
        reason: Option<&str>,
        key: &str,
    ) -> Result<Response> {
        valid_id(id)?;
        require_key(key)?;
        if let Some(n) = amount {
            money(n)?;
        }
        if reason.is_some_and(|s| s.len() > 500) {
            return Err(Error::Invalid("reason length"));
        }
        let mut body = json!({"paymentIntentId":id});
        if let Some(n) = amount {
            body["amount"] = json!(n)
        }
        if let Some(s) = reason {
            body["reason"] = json!(s)
        }
        self.client
            .send(
                Request::new(Method::POST, format!("/api/v1/payments/{id}/{action}"))
                    .json(body)
                    .idempotency_key(key),
            )
            .await
    }
    /// Releases an authorization; this is not a captured payment refund. On
    /// a `PROCESSING` payment with an open request waiting for the buyer it
    /// cancels that request; the code is a
    /// [`payment_pending_action`](crate::payment_pending_action) value.
    pub async fn void(&self, id: &str, key: &str) -> Result<Response> {
        valid_id(id)?;
        require_key(key)?;
        self.client
            .send(
                Request::new(Method::POST, format!("/api/v1/payments/{id}/void"))
                    .idempotency_key(key),
            )
            .await
    }
    /// Starts/continues the documented split schema. Pending HTTP 400 is
    /// preserved as Response and never interpreted as a captured payment.
    /// A card leg carries no method block; a non-card leg carries exactly its
    /// own block, one of [`SPLIT_LEG_BLOCK_FIELDS`](crate::SPLIT_LEG_BLOCK_FIELDS)
    /// (`MEAL_CARD`, `OPEN_BANKING`, `SHOPPING_LOAN`, `BANK_TRANSFER` cannot be legs).
    /// The body fields are [`SPLIT_PAYMENT_FIELDS`](crate::SPLIT_PAYMENT_FIELDS);
    /// the order details (`buyer`, `billingAddress`, `basketItems`,
    /// `shippingAddress` for a `PHYSICAL` item) are checked before sending.
    pub async fn split(&self, body: Value, key: &str) -> Result<Response> {
        require_key(key)?;
        let total = body
            .get("totalAmount")
            .and_then(Value::as_str)
            .ok_or(Error::Invalid("split totalAmount"))?;
        money(total)?;
        currency(
            body.get("currency")
                .and_then(Value::as_str)
                .ok_or(Error::Invalid("split currency"))?,
        )?;
        if body
            .get("ownerRef")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            return Err(Error::Invalid("split ownerRef"));
        }
        let legs = body
            .get("legs")
            .and_then(Value::as_array)
            .filter(|a| (1..=5).contains(&a.len()))
            .ok_or(Error::Invalid("split legs"))?;
        let mut sum = 0i64;
        for leg in legs {
            crate::split_payment::validate_leg_blocks(leg)?;
            let n = leg
                .get("amount")
                .and_then(Value::as_str)
                .ok_or(Error::Invalid("split leg amount"))?;
            money(n)?;
            sum = sum
                .checked_add(money(n)?)
                .ok_or(Error::Invalid("split leg sum"))?;
        }
        if sum != money(total)? {
            return Err(Error::Invalid("split amount mismatch"));
        }
        assert_order_details(&body, "A split payment", OrderDetailsScope::Payment)?;
        self.client
            .send(
                Request::new(Method::POST, "/api/v1/payments/split")
                    .json(body)
                    .idempotency_key(key),
            )
            .await
    }
    /// Reads split aggregate/leg state; reconcile amounts before fulfillment.
    pub async fn get_split(&self, id: &str) -> Result<Response> {
        self.client
            .send(Request::new(
                Method::GET,
                format!("/api/v1/payments/split/{}", valid_id(id)?),
            ))
            .await
    }
    /// Asks the gateway to allocate a split refund. Partial/unknown outcomes
    /// require reconciliation and must not be treated as fully refunded.
    pub async fn refund_split(
        &self,
        id: &str,
        amount: &str,
        reason: Option<&str>,
        key: &str,
    ) -> Result<Response> {
        valid_id(id)?;
        money(amount)?;
        require_key(key)?;
        if reason.is_some_and(|s| s.len() > 500) {
            return Err(Error::Invalid("reason length"));
        }
        let mut body = json!({"amount":amount});
        if let Some(s) = reason {
            body["reason"] = json!(s)
        }
        self.client
            .send(
                Request::new(Method::POST, format!("/api/v1/payments/split/{id}/refund"))
                    .json(body)
                    .idempotency_key(key),
            )
            .await
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn intent(counts: Option<Vec<u8>>) -> IntentRequest {
        let mut request = IntentRequest::new(
            "10050",
            "TRY",
            "order-123",
            "https://merchant.example/payments/return",
        );
        request.enabled_installments = counts;
        request
    }
    #[test]
    fn enabled_installments_are_sent_in_ascending_order() -> Result<()> {
        let request = intent(Some(vec![3, 1, 2]));
        request.validate()?;
        let body = serde_json::to_value(&request).map_err(|_| Error::Invalid("intent JSON"))?;
        assert_eq!(body["enabledInstallments"], json!([1, 2, 3]));
        assert_eq!(request.enabled_installments, Some(vec![3, 1, 2]));
        Ok(())
    }
    #[test]
    fn enabled_installments_none_is_omitted() -> Result<()> {
        let body = serde_json::to_value(intent(None)).map_err(|_| Error::Invalid("intent JSON"))?;
        assert!(body.get("enabledInstallments").is_none());
        Ok(())
    }
    #[test]
    fn enabled_installments_accept_bounds_and_single_payment() {
        assert!(intent(Some(vec![1])).validate().is_ok());
        assert!(intent(Some(vec![36, 1])).validate().is_ok());
    }
    #[test]
    fn enabled_installments_reject_broken_lists() {
        for counts in [
            vec![],
            vec![2, 3],
            vec![1, 2, 2],
            vec![0, 1],
            vec![1, 37],
            vec![1, 255],
        ] {
            assert!(
                intent(Some(counts.clone())).validate().is_err(),
                "accepted {counts:?}"
            );
        }
    }
    #[test]
    fn product_category_is_optional_and_camel_cased() -> Result<()> {
        let mut item = BasketItem::new("sku-1", "Example", "PHYSICAL", "10050");
        let plain = serde_json::to_value(&item).map_err(|_| Error::Invalid("item JSON"))?;
        assert!(plain.get("productCategory").is_none());
        item.product_category = Some(crate::product_category::MOBILE_PHONE.into());
        let body = serde_json::to_value(&item).map_err(|_| Error::Invalid("item JSON"))?;
        assert_eq!(body["productCategory"], json!("MOBILE_PHONE"));
        Ok(())
    }
    #[test]
    fn product_category_dictionary_follows_documented_order() {
        let all = crate::product_category::ALL;
        assert_eq!(all.len(), 40);
        assert_eq!(all.first(), Some(&"MOBILE_PHONE"));
        assert_eq!(all.last(), Some(&"OTHER"));
    }
}
