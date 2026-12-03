//! `client.sanction()`: sanctions screening, ongoing monitoring, entity
//! intelligence and the deny list.

use super::values::{
    SANCTION_ACTOR_ROUTES, SANCTION_NESTED_FIELDS, SANCTION_ROUTES, SANCTION_VALUE_SETS,
    sanction_batch_report_format,
};
use crate::{
    Client, Error, Request, Response, Result,
    client::error_code,
    route_table::{
        CursorPage, Route, check_fields, fill_path, find, object_of, present, query_pairs, to_page,
        unwrap,
    },
};
use serde_json::{Map, Value, json};

/// Sanctions screening — `/api/v1/sanction/*` (`client.sanction()`). The
/// key needs the `SANCTION_SERVICE` product and `sanction:view_results`.
///
/// Screening returns matches, not verdicts: the decision is yours. Read a
/// result with [`is_clear_screening`](crate::is_clear_screening): an empty
/// match list is clear only when `coverageStatus` is `COMPLETE`. When the
/// screening cannot run the gateway answers 503 (`Error::Api`); a 2xx answer
/// whose `status` is not `success` is `Error::Api` as well, never an empty
/// result.
///
/// Bodies and filters are JSON objects checked against
/// [`SANCTION_ROUTES`](crate::SANCTION_ROUTES),
/// [`SANCTION_NESTED_FIELDS`](crate::SANCTION_NESTED_FIELDS) and
/// [`SANCTION_VALUE_SETS`](crate::SANCTION_VALUE_SETS) before sending: an
/// unknown field, a missing required field, an empty `any_of` group, a bad
/// nested row or a value outside its set is `Error::Invalid` (the service
/// would silently drop an unknown field). Answers are the envelope's `data`
/// (the screening's own id is `screeningRequestId`); lists are
/// [`CursorPage`].
pub struct Sanction<'a> {
    client: &'a Client,
}
impl Client {
    /// Returns the sanction facade; no independent HTTP client is constructed.
    pub fn sanction(&self) -> Sanction<'_> {
        Sanction { client: self }
    }
}

impl Sanction<'_> {
    /// Person or organization (`POST /screening/name`): `name`, `subjectType?`,
    /// `country?`, `dateOfBirth?`, `identifiers?` (`[{type, value}]`),
    /// `riskDomains?`, `mode?`, `threshold?`, `customerReference?`,
    /// `nationality?`, `residenceCountry?`, `registrationCountry?`.
    ///
    /// `nationality` and `residenceCountry` (a person) and
    /// `registrationCountry` (an organization) are ISO 3166-1 alpha-2 codes
    /// read only by the country risk lists, never by name matching; the
    /// answer's `jurisdictionRisk` reports them. A field that does not apply
    /// to the subject type is refused with 400 `sanction.screen_name.failed`, details.issues[].code `FIELD_NOT_APPLICABLE_FOR_SUBJECT_TYPE`. A
    /// country on the FATF call-for-action list turns an allow into a review
    /// (`REVIEW_HIGH_RISK_JURISDICTION`); a country never blocks.
    pub async fn screen_name(&self, request: &Value) -> Result<Value> {
        self.screen("screenName", request).await
    }
    /// [`Self::screen_name`] with an `Idempotency-Key` header (8–120 printable
    /// ASCII characters without spaces).
    pub async fn screen_name_with_idempotency_key(
        &self,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        self.screen_keyed("screenName", request, idempotency_key)
            .await
    }
    /// Crypto wallet address (`POST /screening/wallet`).
    pub async fn screen_wallet(&self, request: &Value) -> Result<Value> {
        self.screen("screenWallet", request).await
    }
    /// [`Self::screen_wallet`] with an `Idempotency-Key` header (8–120 printable
    /// ASCII characters without spaces).
    pub async fn screen_wallet_with_idempotency_key(
        &self,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        self.screen_keyed("screenWallet", request, idempotency_key)
            .await
    }
    /// Website or host (`POST /screening/website`): `website` (a URL or
    /// host, at most 2048 characters), `customerReference?`. The host is
    /// compared in canonical form (lower case, punycode, no `www.`, port or
    /// path): a hit is the listed host itself (`EXACT_HOST`) or a subdomain
    /// of it (`PARENT_DOMAIN`). The answer carries `screeningRequestId`,
    /// `website`, `domain`, `matched`, `riskScore`, `decision` (`review` or
    /// `allow`, never a block), `hits` and the publication evidence.
    pub async fn screen_website(&self, request: &Value) -> Result<Value> {
        self.screen("screenWebsite", request).await
    }
    /// [`Self::screen_website`] with an `Idempotency-Key` header (8–120 printable
    /// ASCII characters without spaces).
    pub async fn screen_website_with_idempotency_key(
        &self,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        self.screen_keyed("screenWebsite", request, idempotency_key)
            .await
    }
    /// Bank account / IBAN against your own deny list and account risk data
    /// (`POST /screening/account`; no coverage reported).
    pub async fn screen_account(&self, request: &Value) -> Result<Value> {
        self.screen("screenAccount", request).await
    }
    /// [`Self::screen_account`] with an `Idempotency-Key` header (8–120 printable
    /// ASCII characters without spaces).
    pub async fn screen_account_with_idempotency_key(
        &self,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        self.screen_keyed("screenAccount", request, idempotency_key)
            .await
    }
    /// Every party and account of a transaction (`POST /screening/transaction`;
    /// at least one of `parties` or `accounts`).
    pub async fn screen_transaction(&self, request: &Value) -> Result<Value> {
        self.screen("screenTransaction", request).await
    }
    /// [`Self::screen_transaction`] with an `Idempotency-Key` header (8–120
    /// printable ASCII characters without spaces).
    pub async fn screen_transaction_with_idempotency_key(
        &self,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        self.screen_keyed("screenTransaction", request, idempotency_key)
            .await
    }
    /// Public procurement debarment lists by name and TCKN / VKN (at least
    /// one). A list that is not published makes `coverageStatus` `PARTIAL`
    /// (`uncoveredSources` names it): no match is not a clean result for it.
    pub async fn screen_public_procurement_ban(&self, request: &Value) -> Result<Value> {
        self.screen("screenPublicProcurementBan", request).await
    }
    /// [`Self::screen_public_procurement_ban`] with an `Idempotency-Key` header (8–120 printable
    /// ASCII characters without spaces).
    pub async fn screen_public_procurement_ban_with_idempotency_key(
        &self,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        self.screen_keyed("screenPublicProcurementBan", request, idempotency_key)
            .await
    }
    /// Adverse media; runs only when your adverse-media policy is enabled.
    pub async fn screen_adverse_media(&self, request: &Value) -> Result<Value> {
        self.screen("screenAdverseMedia", request).await
    }
    /// Behavioural risk signal evaluation.
    pub async fn evaluate_behavioral_alert(&self, request: &Value) -> Result<Value> {
        self.screen("evaluateBehavioralAlert", request).await
    }
    /// Earlier screenings, newest first (`limit`, `cursor`); `raw` carries
    /// the summary (`runsToday`, `reviewDecisions`, `blockedCount`, `avgLatencyMs`).
    pub async fn list_screening_history(&self, filters: &Value) -> Result<CursorPage> {
        self.page("listScreeningHistory", &[], filters).await
    }
    /// Registers a subject for ongoing monitoring; returns
    /// `{monitoredEntityId}`. A `profile` object (name, dateOfBirth,
    /// country, identifiers …) is sent as the `profileJson` text; pass one of
    /// the two.
    pub async fn register_monitoring(&self, request: &Value) -> Result<Value> {
        let mut body = object_of(request, "sanction request must be a JSON object")?.clone();
        if let Some(profile) = body.remove("profile").filter(|p| !p.is_null()) {
            if body.get("profileJson").is_some_and(|p| !p.is_null()) {
                return Err(Error::Invalid(
                    "registerMonitoring takes profile or profileJson, not both",
                ));
            }
            let text = serde_json::to_string(&profile)
                .map_err(|_| Error::Invalid("registerMonitoring profile"))?;
            body.insert("profileJson".to_owned(), Value::String(text));
        }
        let response = self
            .call(
                "registerMonitoring",
                &[],
                &Value::Null,
                Some(&Value::Object(body)),
            )
            .await?;
        Ok(unwrap(&response))
    }
    /// New-match alerts raised by monitoring (`status`, `limit`, `cursor`, `includeTotal`).
    pub async fn list_monitoring_alerts(&self, filters: &Value) -> Result<CursorPage> {
        self.page("listMonitoringAlerts", &[], filters).await
    }
    /// Monitored subjects (`activeOnly` defaults to `true` on the gateway).
    pub async fn list_monitored_entities(&self, filters: &Value) -> Result<CursorPage> {
        self.page("listMonitoredEntities", &[], filters).await
    }
    /// Matches raised by monitoring (`status`, `limit`, `cursor`).
    pub async fn list_monitoring_matches(&self, filters: &Value) -> Result<CursorPage> {
        self.page("listMonitoringMatches", &[], filters).await
    }
    /// Freshness of the source lists: `{manifest}`. A manifest that could not
    /// be produced (`status: "failure"`) is an error.
    pub async fn get_dataset_freshness(&self) -> Result<Value> {
        let response = self
            .call("getDatasetFreshness", &[], &Value::Null, None)
            .await?;
        screening_data(&response)
    }
    /// Entity search by name (`q`, `limit`).
    pub async fn search_entities(&self, filters: &Value) -> Result<Value> {
        let response = self.call("searchEntities", &[], filters, None).await?;
        Ok(unwrap(&response))
    }
    /// Entity risk profile; `screening_request_id` reads it on that
    /// screening's list publication.
    pub async fn get_entity_profile(
        &self,
        entity_id: &str,
        screening_request_id: Option<&str>,
    ) -> Result<Value> {
        let query = json!({ "screeningRequestId": screening_request_id });
        let response = self
            .call("getEntityProfile", &[entity_id], &query, None)
            .await?;
        Ok(unwrap(&response))
    }
    /// Relationship graph, `depth` 1–3.
    pub async fn get_entity_graph(&self, entity_id: &str, depth: Option<u8>) -> Result<Value> {
        let query = json!({ "depth": depth });
        let response = self
            .call("getEntityGraph", &[entity_id], &query, None)
            .await?;
        Ok(unwrap(&response))
    }
    /// Indirect exposure paths; `entity_ids` are the records of a merged
    /// match (sent comma-separated; empty for none).
    pub async fn get_indirect_exposure(
        &self,
        entity_id: &str,
        max_depth: Option<u8>,
        entity_ids: &[&str],
    ) -> Result<Value> {
        let query = json!({ "maxDepth": max_depth, "entityIds": id_list(entity_ids) });
        let response = self
            .call("getIndirectExposure", &[entity_id], &query, None)
            .await?;
        Ok(unwrap(&response))
    }
    /// Ownership aggregation (50% rule); `entity_ids` as in
    /// `get_indirect_exposure`.
    pub async fn get_ownership_aggregation(
        &self,
        entity_id: &str,
        depth: Option<u8>,
        entity_ids: &[&str],
    ) -> Result<Value> {
        let query = json!({ "depth": depth, "entityIds": id_list(entity_ids) });
        let response = self
            .call("getOwnershipAggregation", &[entity_id], &query, None)
            .await?;
        Ok(unwrap(&response))
    }
    /// Your own deny-list entries (read only with an API key; `limit`, `cursor`).
    pub async fn list_blacklist_entries(&self, filters: &Value) -> Result<CursorPage> {
        self.page("listBlacklistEntries", &[], filters).await
    }

    // ── Bulk screening ──────────────────────────────────────────────────
    // Writes need sanction:batch_screen and `actor_id`, sent as X-Actor-Id
    // (the person in your organization acting; required with an API key).
    // Reads need sanction:batch_view. Heavy writes may answer 503
    // `sanction.batch.capacity_busy` with Retry-After.

    /// The lists a bulk screening job can cover: `{lists}` (`riskDomain`).
    pub async fn list_catalog(&self, filters: &Value) -> Result<Value> {
        let response = self.call("listCatalog", &[], filters, None).await?;
        Ok(unwrap(&response))
    }
    /// Opens a job (`DRAFT`): `name`, `retentionDays?` (1–90, default 30),
    /// `defaultSubjectType?`, `listScope?`, `headlineGroups?`. Returns
    /// `{batch}`. `idempotency_key` makes a retry return the same job; with
    /// `None` a random key is sent, so the SDK's own retries cannot open a
    /// second job.
    pub async fn create_batch(
        &self,
        request: &Value,
        actor_id: &str,
        idempotency_key: Option<&str>,
    ) -> Result<Value> {
        let key = idempotency_key
            .map(str::to_owned)
            .unwrap_or_else(|| format!("sanction-batch-{}", uuid::Uuid::new_v4()));
        let response = self
            .call_as(
                "createBatch",
                &[],
                &Value::Null,
                Some(request),
                Some(actor_id),
                Some(key),
            )
            .await?;
        Ok(unwrap(&response))
    }
    /// Adds API rows to a `DRAFT` job: `chunkNo` (0–99) and `rows` (at most 5000).
    pub async fn append_batch_rows(
        &self,
        batch_id: &str,
        request: &Value,
        actor_id: &str,
    ) -> Result<Value> {
        self.batch_write("appendBatchRows", batch_id, request, actor_id)
            .await
    }
    /// File upload, step 1: `fileName`, `contentType`, `bytes`, `sha256` →
    /// `uploadId`, `partSize`, `expiresAt`, `parts`.
    pub async fn create_batch_upload_session(
        &self,
        batch_id: &str,
        request: &Value,
        actor_id: &str,
    ) -> Result<Value> {
        self.batch_write("createBatchUploadSession", batch_id, request, actor_id)
            .await
    }
    /// File upload, last step: `uploadId` and `parts` (`[{partNo, etag}]`).
    pub async fn complete_batch_upload(
        &self,
        batch_id: &str,
        request: &Value,
        actor_id: &str,
    ) -> Result<Value> {
        self.batch_write("completeBatchUpload", batch_id, request, actor_id)
            .await
    }
    /// Uploads a `.csv` or `.xlsx` file in one call: its sha256, the upload
    /// session, a PUT of every part to its signed URL and the completion.
    /// `file_name`'s extension decides how the file is read. The PUTs go
    /// straight to the storage host with only the body, never the access
    /// token. A failed PUT is not retried and the upload is not completed;
    /// upload again (a new session replaces the open one).
    pub async fn upload_batch_file(
        &self,
        batch_id: &str,
        file_name: &str,
        content: &[u8],
        actor_id: &str,
    ) -> Result<Value> {
        let lower = file_name.to_ascii_lowercase();
        let content_type = if lower.ends_with(".csv") {
            "text/csv"
        } else if lower.ends_with(".xlsx") {
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        } else {
            return Err(Error::Invalid("batch file name must end in .csv or .xlsx"));
        };
        if content.is_empty() {
            return Err(Error::Invalid("batch file is empty"));
        }
        use sha2::Digest as _;
        let sha256: String = sha2::Sha256::digest(content)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let session = self
            .create_batch_upload_session(
                batch_id,
                &json!({
                    "fileName": file_name,
                    "contentType": content_type,
                    "bytes": content.len(),
                    "sha256": sha256,
                }),
                actor_id,
            )
            .await?;
        let parts = upload_parts(&session, content.len())?;
        let mut uploaded = Vec::with_capacity(parts.len());
        let mut offset = 0;
        for (part_no, url, bytes) in parts {
            let etag = self
                .client
                .put_part(&url, &content[offset..offset + bytes])
                .await?;
            uploaded.push(json!({ "partNo": part_no, "etag": etag }));
            offset += bytes;
        }
        self.complete_batch_upload(
            batch_id,
            &json!({ "uploadId": session["uploadId"], "parts": uploaded }),
            actor_id,
        )
        .await
    }
    /// Confirms which file column is which field: `mapping` and
    /// `defaultSubjectType?`. Returns `{batch}` (`VALIDATING`).
    pub async fn set_batch_column_mapping(
        &self,
        batch_id: &str,
        request: &Value,
        actor_id: &str,
    ) -> Result<Value> {
        self.batch_write("setBatchColumnMapping", batch_id, request, actor_id)
            .await
    }
    /// Validation summary: `status`, `counts`, `invalidByReason`, `samples`.
    pub async fn get_batch_validation(&self, batch_id: &str) -> Result<Value> {
        self.batch_read("getBatchValidation", &[batch_id]).await
    }
    /// What the job will cost: `estimateRows`, `estimateAmountMinor`,
    /// `unitFeeMinor`, `currency`, `pricingSource`.
    pub async fn get_batch_estimate(&self, batch_id: &str) -> Result<Value> {
        self.batch_read("getBatchEstimate", &[batch_id]).await
    }
    /// Queues the job, confirming the shown `estimateAmountMinor` (409
    /// `sanction.batch.estimate_mismatch` when it changed).
    pub async fn submit_batch(
        &self,
        batch_id: &str,
        estimate_amount_minor: &str,
        actor_id: &str,
    ) -> Result<Value> {
        let canonical = !estimate_amount_minor.is_empty()
            && estimate_amount_minor.bytes().all(|b| b.is_ascii_digit())
            && (estimate_amount_minor == "0" || !estimate_amount_minor.starts_with('0'));
        if !canonical {
            return Err(Error::Invalid(
                "estimateAmountMinor must be the estimate's integer string in minor units",
            ));
        }
        let body = json!({ "confirmEstimate": true, "estimateAmountMinor": estimate_amount_minor });
        self.batch_write("submitBatch", batch_id, &body, actor_id)
            .await
    }
    /// Cancels the job (`reason?`); rows screened before stay billed.
    pub async fn cancel_batch(
        &self,
        batch_id: &str,
        request: &Value,
        actor_id: &str,
    ) -> Result<Value> {
        self.batch_write("cancelBatch", batch_id, request, actor_id)
            .await
    }
    /// Your jobs, newest first (`limit`, `cursor`, `status`: one or a list).
    pub async fn list_batches(&self, filters: &Value) -> Result<CursorPage> {
        let filters = csv_filters(filters, &["status"]);
        self.page("listBatches", &[], &filters).await
    }
    /// One job: `{batch}`.
    pub async fn get_batch(&self, batch_id: &str) -> Result<Value> {
        self.batch_read("getBatch", &[batch_id]).await
    }
    /// Result rows without hits (`limit`, `cursor`, `decision`, `tier`,
    /// `group`, `listId`, `basis`, `customerReference`, `status`; `decision`
    /// and `status`: one or a list).
    pub async fn list_batch_results(&self, batch_id: &str, filters: &Value) -> Result<CursorPage> {
        let filters = csv_filters(filters, &["decision", "status"]);
        self.page("listBatchResults", &[batch_id], &filters).await
    }
    /// One result row with its hits: `{row}`; `row_no` starts at 1.
    pub async fn get_batch_result_row(&self, batch_id: &str, row_no: u32) -> Result<Value> {
        if row_no == 0 {
            return Err(Error::Invalid("row number starts at 1"));
        }
        let row = row_no.to_string();
        self.batch_read("getBatchResultRow", &[batch_id, &row])
            .await
    }
    /// A signed report URL (300 s): `url`, `expiresAt`, `sha256`, `bytes`,
    /// `fileName`. `format` is one of
    /// [`sanction_batch_report_format`](crate::sanction_batch_report_format);
    /// `lang` (`tr`, `en`) picks the language of `pdf`.
    pub async fn get_batch_report_url(
        &self,
        batch_id: &str,
        format: &str,
        lang: Option<&str>,
    ) -> Result<Value> {
        if !sanction_batch_report_format::ALL.contains(&format) {
            return Err(Error::Invalid(
                "report format (pdf, pdf_tr, pdf_en, xlsx, csv)",
            ));
        }
        if lang.is_some_and(|lang| lang != "tr" && lang != "en") {
            return Err(Error::Invalid("report language (tr, en)"));
        }
        let response = self
            .call(
                "getBatchReportUrl",
                &[batch_id, format],
                &json!({ "lang": lang }),
                None,
            )
            .await?;
        Ok(unwrap(&response))
    }
    /// Erases the job's rows, results and reports now (`reason?`):
    /// `{certificate}`.
    pub async fn erase_batch(
        &self,
        batch_id: &str,
        request: &Value,
        actor_id: &str,
    ) -> Result<Value> {
        self.batch_write("eraseBatch", batch_id, request, actor_id)
            .await
    }
    /// The erasure certificate of an erased job: `{certificate}`.
    pub async fn get_batch_erasure_certificate(&self, batch_id: &str) -> Result<Value> {
        self.batch_read("getBatchErasureCertificate", &[batch_id])
            .await
    }

    async fn batch_write(
        &self,
        name: &str,
        batch_id: &str,
        request: &Value,
        actor_id: &str,
    ) -> Result<Value> {
        let body = if request.is_null() {
            json!({})
        } else {
            request.clone()
        };
        let response = self
            .call_as(
                name,
                &[batch_id],
                &Value::Null,
                Some(&body),
                Some(actor_id),
                None,
            )
            .await?;
        Ok(unwrap(&response))
    }

    async fn batch_read(&self, name: &str, params: &[&str]) -> Result<Value> {
        let response = self.call(name, params, &Value::Null, None).await?;
        Ok(unwrap(&response))
    }

    async fn screen(&self, name: &str, request: &Value) -> Result<Value> {
        let response = self.call(name, &[], &Value::Null, Some(request)).await?;
        screening_data(&response)
    }

    /// A screening with the optional `Idempotency-Key` of the name, wallet,
    /// website, account, transaction and public procurement ban screenings: 8–120
    /// printable ASCII characters (the gateway answers 400
    /// `sanction.idempotency_key.invalid` otherwise).
    async fn screen_keyed(
        &self,
        name: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        let key = idempotency_key.trim();
        if !valid_screening_key(key) {
            return Err(Error::Invalid(
                "idempotency key of a screening (8-120 printable ASCII characters without spaces)",
            ));
        }
        let response = self
            .call_as(
                name,
                &[],
                &Value::Null,
                Some(request),
                None,
                Some(key.to_owned()),
            )
            .await?;
        screening_data(&response)
    }

    async fn page(&self, name: &str, params: &[&str], filters: &Value) -> Result<CursorPage> {
        Ok(to_page(&self.call(name, params, filters, None).await?))
    }

    async fn call(
        &self,
        name: &str,
        params: &[&str],
        filters: &Value,
        body: Option<&Value>,
    ) -> Result<Response> {
        self.call_as(name, params, filters, body, None, None).await
    }

    /// `call` with the X-Actor-Id and Idempotency-Key of the routes that take them.
    async fn call_as(
        &self,
        name: &str,
        params: &[&str],
        filters: &Value,
        body: Option<&Value>,
        actor_id: Option<&str>,
        idempotency_key: Option<String>,
    ) -> Result<Response> {
        let route = find(SANCTION_ROUTES, name)?;
        let actor = if SANCTION_ACTOR_ROUTES.contains(&name) {
            let actor = actor_id.map(str::trim).unwrap_or("");
            if !crate::client::valid_actor_id(actor) {
                return Err(Error::Invalid(
                    "actor id (X-Actor-Id) is required: the person in your organization acting, 1-64 characters of letters, digits and . _ @ + -",
                ));
            }
            Some(actor)
        } else {
            None
        };
        let mut request = Request::new(route.http_method(), fill_path(route, params)?);
        request.query = query_pairs(route.query, filters)?;
        if route.idempotency_key || (route.screening && idempotency_key.is_some()) {
            request.idempotency_key = idempotency_key;
        }
        // An empty body of a route whose fields are all optional is still `{}`.
        if route.method != "GET" && (route.has_body() || body.is_some()) {
            request.body = Some(check_body(route, body.unwrap_or(&Value::Null))?);
        }
        self.client
            .send_as(request, crate::client::JSON_ACCEPT, actor)
            .await
    }
}

/// The key format of the sanction screenings: 8–120 printable ASCII characters.
pub(crate) fn valid_screening_key(key: &str) -> bool {
    key.len() >= 8 && crate::client::safe_header(key, 120)
}

/// Whether the path is a sanction screening that takes an optional `Idempotency-Key`.
pub(crate) fn is_screening_path(path: &str) -> bool {
    path.starts_with("/api/v1/sanction/screening/")
        || path == "/api/v1/sanction/intelligence/public-procurement-ban"
}

/// One value or a list of strings, sent comma-separated (the gateway splits it).
fn csv_filters(filters: &Value, keys: &[&str]) -> Value {
    let mut filters = filters.clone();
    if let Some(object) = filters.as_object_mut() {
        for key in keys {
            if let Some(Value::Array(list)) = object.get(*key) {
                let joined = list
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join(",");
                object.insert((*key).to_owned(), Value::String(joined));
            }
        }
    }
    filters
}

/// The session's parts, used only if they are 1..n with http(s) URLs adding
/// up to the file.
fn upload_parts(session: &Value, size: usize) -> Result<Vec<(u64, String, usize)>> {
    let unusable = Error::Invalid("the batch upload session did not return usable upload parts");
    if session
        .get("uploadId")
        .and_then(Value::as_str)
        .is_none_or(str::is_empty)
    {
        return Err(unusable);
    }
    let list = session
        .get("parts")
        .and_then(Value::as_array)
        .filter(|list| !list.is_empty())
        .ok_or(Error::Invalid(
            "the batch upload session did not return usable upload parts",
        ))?;
    let mut parts = Vec::with_capacity(list.len());
    for (index, part) in list.iter().enumerate() {
        let part_no = part.get("partNo").and_then(Value::as_u64);
        let url = part.get("url").and_then(Value::as_str);
        let bytes = part
            .get("bytes")
            .and_then(Value::as_u64)
            .and_then(|bytes| usize::try_from(bytes).ok());
        match (part_no, url, bytes) {
            (Some(no), Some(url), Some(bytes))
                if no == index as u64 + 1
                    && bytes > 0
                    && (url.starts_with("https://") || url.starts_with("http://")) =>
            {
                parts.push((no, url.to_owned(), bytes));
            }
            _ => return Err(unusable),
        }
    }
    if parts.iter().map(|(_, _, bytes)| bytes).sum::<usize>() != size {
        return Err(unusable);
    }
    Ok(parts)
}

/// Member ids of a merged match, comma-separated (`None` for none).
fn id_list(ids: &[&str]) -> Option<String> {
    let values: Vec<&str> = ids
        .iter()
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
        .collect();
    (!values.is_empty()).then(|| values.join(","))
}

/// A 2xx answer that is not `status: "success"` is refused rather than
/// read: a screening that did not run must never look like an empty result.
fn screening_data(response: &Response) -> Result<Value> {
    let status = response
        .envelope
        .as_ref()
        .and_then(|envelope| envelope.get("status"))
        .and_then(Value::as_str);
    if status.is_some_and(|status| status != "success") {
        let status_code = response
            .envelope
            .as_ref()
            .and_then(|envelope| envelope.get("statusCode"))
            .and_then(Value::as_u64)
            .and_then(|code| u16::try_from(code).ok())
            .unwrap_or(response.status);
        return Err(Error::Api {
            status: status_code,
            code: error_code(response).unwrap_or_else(|| "SCREENING_NOT_COMPLETED".to_owned()),
            request_id: response.request_id.clone(),
        });
    }
    Ok(unwrap(response))
}

fn check_rows(rows: &Value, required: &[&str], optional: &[&str]) -> Result<Value> {
    let list = rows
        .as_array()
        .ok_or(Error::Invalid("sanction nested list must be an array"))?;
    let checked = list
        .iter()
        .map(|row| {
            let object = object_of(row, "sanction nested row must be a JSON object")?;
            check_fields(object, required, optional).map(Value::Object)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Value::Array(checked))
}

fn check_values(value: &Value, allowed: &[&str]) -> Result<()> {
    let values = match value {
        Value::Array(list) => list.iter().collect::<Vec<_>>(),
        other => vec![other],
    };
    if values
        .iter()
        .all(|entry| entry.as_str().is_some_and(|text| allowed.contains(&text)))
    {
        Ok(())
    } else {
        Err(Error::Invalid(
            "sanction value outside its set (risk domain, mode or subject type)",
        ))
    }
}

/// Known fields only, required fields present, the `any_of` group not
/// empty, nested rows element by element and value sets.
fn check_body(route: &Route, body: &Value) -> Result<Value> {
    let object = object_of(body, "sanction request must be a JSON object")?;
    let mut plain: Map<String, Value> = check_fields(object, route.required, route.optional)?;
    if !route.any_of.is_empty()
        && !route
            .any_of
            .iter()
            .any(|key| plain.get(*key).is_some_and(present))
    {
        return Err(Error::Invalid(
            "sanction request needs at least one of its subject fields (any_of)",
        ));
    }
    let keys: Vec<String> = plain.keys().cloned().collect();
    for key in keys {
        let label = format!("{}.{key}", route.name);
        if let Some((_, fields)) = SANCTION_NESTED_FIELDS
            .iter()
            .find(|(name, _)| *name == label)
            && let Some(rows) = plain.get(&key)
        {
            let checked = check_rows(rows, fields.required, fields.optional)?;
            plain.insert(key.clone(), checked);
        }
        if let Some((_, allowed)) = SANCTION_VALUE_SETS.iter().find(|(name, _)| *name == label)
            && let Some(value) = plain.get(&key)
        {
            check_values(value, allowed)?;
        }
    }
    Ok(Value::Object(plain))
}
