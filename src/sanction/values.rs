//! Sanctions screening values, the route table and the clear-read rule
//! (`/api/v1/sanction`).

use crate::route_table::{NestedFields, Route};
use serde_json::Value;

/// Risk domains a screening can be narrowed to (`riskDomains`). Left out: every domain.
pub mod sanction_risk_domain {
    pub const SANCTIONS: &str = "sanctions";
    pub const PEP: &str = "pep";
    pub const RCA: &str = "rca";
    pub const WANTED: &str = "wanted";
    pub const REGULATORY: &str = "regulatory";
    pub const DEBARMENT: &str = "debarment";
    pub const OWNERSHIP: &str = "ownership";
    pub const VESSEL: &str = "vessel";
    pub const SECURITIES: &str = "securities";
    /// Every domain.
    pub const ALL: &[&str] = &[
        SANCTIONS, PEP, RCA, WANTED, REGULATORY, DEBARMENT, OWNERSHIP, VESSEL, SECURITIES,
    ];
}

/// Name-screening presets (`mode`). Sent with `riskDomains`, their intersection is screened.
pub mod sanction_screen_mode {
    pub const SANCTIONS_ONLY: &str = "sanctions_only";
    pub const SANCTIONS_PEP: &str = "sanctions_pep";
    pub const FULL_RISK: &str = "full_risk";
    /// Every mode.
    pub const ALL: &[&str] = &[SANCTIONS_ONLY, SANCTIONS_PEP, FULL_RISK];
}

/// Wallet-screening depth (`mode` of `screen_wallet`).
pub mod sanction_wallet_screen_mode {
    pub const WALLET_SANCTIONS: &str = "wallet_sanctions";
    pub const WALLET_RISK: &str = "wallet_risk";
    pub const WALLET_FULL_AML: &str = "wallet_full_aml";
    /// Every mode.
    pub const ALL: &[&str] = &[WALLET_SANCTIONS, WALLET_RISK, WALLET_FULL_AML];
}

/// Subject types (`subjectType`).
pub mod sanction_subject_type {
    pub const PERSON: &str = "person";
    pub const ORGANIZATION: &str = "organization";
    /// Every type.
    pub const ALL: &[&str] = &[PERSON, ORGANIZATION];
}

/// How much of the requested scope a screening covered (`coverageStatus`).
/// `PARTIAL`: some requested domain has no list (`uncoveredRiskDomains`,
/// `uncoveredSources`). `DEGRADED`: the candidate search was limited; run
/// the screening again.
pub mod sanction_coverage_status {
    pub const COMPLETE: &str = "COMPLETE";
    pub const PARTIAL: &str = "PARTIAL";
    pub const DEGRADED: &str = "DEGRADED";
    /// Every status.
    pub const ALL: &[&str] = &[COMPLETE, PARTIAL, DEGRADED];
}

/// Match strength of a hit.
pub mod sanction_hit_type {
    pub const EXACT: &str = "exact";
    pub const PROBABLE: &str = "probable";
    pub const POSSIBLE: &str = "possible";
    /// Every type.
    pub const ALL: &[&str] = &[EXACT, PROBABLE, POSSIBLE];
}

/// Why a screening's coverage is not `COMPLETE` (`coverageReasons`).
/// `JURISDICTION_LISTS_UNAVAILABLE` is informational: the country risk lists
/// could not be read, so the country was not assessed; the name result and
/// `coverageStatus` are unchanged.
pub mod sanction_coverage_reason {
    pub const NO_APPLICABLE_DOMAIN: &str = "NO_APPLICABLE_DOMAIN";
    pub const DOMAIN_NOT_PUBLISHED: &str = "DOMAIN_NOT_PUBLISHED";
    pub const DATASET_NOT_PUBLISHED: &str = "DATASET_NOT_PUBLISHED";
    pub const JURISDICTION_LISTS_UNAVAILABLE: &str = "JURISDICTION_LISTS_UNAVAILABLE";
    /// Every reason.
    pub const ALL: &[&str] = &[
        NO_APPLICABLE_DOMAIN,
        DOMAIN_NOT_PUBLISHED,
        DATASET_NOT_PUBLISHED,
        JURISDICTION_LISTS_UNAVAILABLE,
    ];
}

/// Country risk lists of name screening (`jurisdictionRisk`). The subject's
/// countries (`country`, `nationality`, `residenceCountry`,
/// `registrationCountry`) are compared with each list one by one.
/// `FATF_CALL_FOR_ACTION` (effect `REVIEW`) turns an allow into a review;
/// `FATF_INCREASED_MONITORING` and `EU_HIGH_RISK_THIRD_COUNTRIES` (EU
/// Delegated Regulation 2016/1675) are information only (`INFO`). A country
/// never blocks on its own.
pub mod sanction_jurisdiction_list_code {
    pub const FATF_CALL_FOR_ACTION: &str = "FATF_CALL_FOR_ACTION";
    pub const FATF_INCREASED_MONITORING: &str = "FATF_INCREASED_MONITORING";
    pub const EU_HIGH_RISK_THIRD_COUNTRIES: &str = "EU_HIGH_RISK_THIRD_COUNTRIES";
    /// Every list.
    pub const ALL: &[&str] = &[
        FATF_CALL_FOR_ACTION,
        FATF_INCREASED_MONITORING,
        EU_HIGH_RISK_THIRD_COUNTRIES,
    ];
}

/// Effect of a country risk match; `jurisdictionRisk.effect` is the
/// strongest, `NONE` without a match.
pub mod sanction_jurisdiction_risk_effect {
    pub const REVIEW: &str = "REVIEW";
    pub const INFO: &str = "INFO";
    pub const NONE: &str = "NONE";
    /// Every effect.
    pub const ALL: &[&str] = &[REVIEW, INFO, NONE];
}

/// `jurisdictionRisk.status`: `ASSESSED` (a country was compared),
/// `NO_COUNTRY` (none was given), `UNAVAILABLE` (the lists were not read).
pub mod sanction_jurisdiction_risk_status {
    pub const ASSESSED: &str = "ASSESSED";
    pub const NO_COUNTRY: &str = "NO_COUNTRY";
    pub const UNAVAILABLE: &str = "UNAVAILABLE";
    /// Every status.
    pub const ALL: &[&str] = &[ASSESSED, NO_COUNTRY, UNAVAILABLE];
}

/// Why a website hit matched (`hits[].matchType`): the listed host itself
/// (`EXACT_HOST`, score 100) or a subdomain of it (`PARENT_DOMAIN`, score 80).
pub mod sanction_website_match_type {
    pub const EXACT_HOST: &str = "EXACT_HOST";
    pub const PARENT_DOMAIN: &str = "PARENT_DOMAIN";
    /// Every match type.
    pub const ALL: &[&str] = &[EXACT_HOST, PARENT_DOMAIN];
}

/// Screening webhook event types (same signed envelope as every Lunixi
/// webhook). They also fire from KYC's AML screening: reconcile by the
/// carried customer or session reference.
pub mod sanction_events {
    pub const MATCH_DETECTED: &str = "screening.match.detected";
    pub const FALSE_POSITIVE_CLEARED: &str = "screening.false_positive.cleared";
    pub const MONITORING_ALERT_CREATED: &str = "ongoing_monitoring.alert.created";
    pub const MONITORING_CLEAR: &str = "ongoing_monitoring.clear";
    /// A bulk screening job finished (`batchId`, `status`, `counts`,
    /// `scopeHash`, `resultsSha256`, `startedAt`, `finishedAt`, `expiresAt`);
    /// the event id is `<type>:<batchId>`.
    pub const BATCH_SCREENING_COMPLETED: &str = "sanction.batch_screening.completed";
    /// A bulk screening job failed: the completed payload plus `failureCode`.
    pub const BATCH_SCREENING_FAILED: &str = "sanction.batch_screening.failed";
    /// A bulk screening job was erased (`batchId`, `erasedAt`, `certificateSha256`).
    pub const BATCH_SCREENING_ERASED: &str = "sanction.batch_screening.erased";
    /// A monitored subject's country was added to the FATF call-for-action
    /// list (`monitoredEntityId`, `externalCustomerId`, `subjectName`,
    /// `fields`, `country`, `listCode`, `listName`, `listDate`,
    /// `listVersionId`, `screeningRequestId`, `detectedAt`, `caseId`,
    /// `severity`).
    pub const MONITORING_JURISDICTION_RISK_FOUND: &str =
        "sanction.monitoring.jurisdiction_risk_found";
    /// Every event type.
    pub const ALL: &[&str] = &[
        MATCH_DETECTED,
        FALSE_POSITIVE_CLEARED,
        MONITORING_ALERT_CREATED,
        MONITORING_CLEAR,
        BATCH_SCREENING_COMPLETED,
        BATCH_SCREENING_FAILED,
        BATCH_SCREENING_ERASED,
        MONITORING_JURISDICTION_RISK_FOUND,
    ];
}

/// Bulk screening job states: `DRAFT → UPLOADED → VALIDATING → VALIDATED →
/// QUEUED → RUNNING → REPORTING → COMPLETED`, or `FAILED` (`failureCode`),
/// `CANCELLED`, `ERASED`.
pub mod sanction_batch_status {
    pub const DRAFT: &str = "DRAFT";
    pub const UPLOADED: &str = "UPLOADED";
    pub const VALIDATING: &str = "VALIDATING";
    pub const VALIDATED: &str = "VALIDATED";
    pub const QUEUED: &str = "QUEUED";
    pub const RUNNING: &str = "RUNNING";
    pub const REPORTING: &str = "REPORTING";
    pub const COMPLETED: &str = "COMPLETED";
    pub const FAILED: &str = "FAILED";
    pub const CANCELLED: &str = "CANCELLED";
    pub const ERASED: &str = "ERASED";
    /// Every state, in wire order.
    pub const ALL: &[&str] = &[
        DRAFT, UPLOADED, VALIDATING, VALIDATED, QUEUED, RUNNING, REPORTING, COMPLETED, FAILED,
        CANCELLED, ERASED,
    ];
}

/// Bulk screening report formats; `PDF` takes the language from `lang`,
/// then Turkish.
pub mod sanction_batch_report_format {
    pub const PDF: &str = "pdf";
    pub const PDF_TR: &str = "pdf_tr";
    pub const PDF_EN: &str = "pdf_en";
    pub const XLSX: &str = "xlsx";
    pub const CSV: &str = "csv";
    /// Every format, in wire order.
    pub const ALL: &[&str] = &[PDF, PDF_TR, PDF_EN, XLSX, CSV];
}

const PAGE: &[&str] = &["limit", "cursor"];

/// Every sanction route an API key can reach: method, path, body fields
/// (`required`, `optional`, `any_of`) and query parameters. The routes
/// need `sanction:view_results`.
pub const SANCTION_ROUTES: &[Route] = &[
    // Screening
    Route::new("screenName", "POST", "/api/v1/sanction/screening/name")
        .with_screening()
        .with_body(
            &["name"],
            &[
                "subjectType",
                "country",
                "dateOfBirth",
                "identifiers",
                "riskDomains",
                "mode",
                "threshold",
                "customerReference",
                "nationality",
                "residenceCountry",
                "registrationCountry",
            ],
        ),
    Route::new("screenWallet", "POST", "/api/v1/sanction/screening/wallet")
        .with_screening()
        .with_body(&["walletAddress"], &["chain", "mode", "customerReference"]),
    Route::new(
        "screenWebsite",
        "POST",
        "/api/v1/sanction/screening/website",
    )
    .with_screening()
    .with_body(&["website"], &["customerReference"]),
    Route::new(
        "screenAccount",
        "POST",
        "/api/v1/sanction/screening/account",
    )
    .with_screening()
    .with_body(
        &["accountValue", "accountScheme"],
        &["providerCode", "productChannel", "customerReference"],
    ),
    Route::new(
        "screenTransaction",
        "POST",
        "/api/v1/sanction/screening/transaction",
    )
    .with_screening()
    .with_body(
        &[],
        &[
            "transactionType",
            "direction",
            "amount",
            "currency",
            "channel",
            "occurredAt",
            "parties",
            "accounts",
            "metadataJson",
        ],
    )
    .with_any_of(&["parties", "accounts"]),
    Route::new(
        "screenPublicProcurementBan",
        "POST",
        "/api/v1/sanction/intelligence/public-procurement-ban",
    )
    .with_screening()
    .with_body(
        &[],
        &[
            "entityName",
            "tckn",
            "vkn",
            "entityType",
            "onlyActive",
            "limit",
            "customerReference",
            "productChannel",
        ],
    )
    .with_any_of(&["entityName", "tckn", "vkn"]),
    Route::new(
        "screenAdverseMedia",
        "POST",
        "/api/v1/sanction/intelligence/adverse-media",
    )
    .with_screening()
    .with_body(
        &[],
        &[
            "entityName",
            "entityType",
            "tckn",
            "vkn",
            "countryCode",
            "limit",
            "onlyActive",
            "customerReference",
            "productChannel",
        ],
    ),
    Route::new(
        "evaluateBehavioralAlert",
        "POST",
        "/api/v1/sanction/intelligence/behavioral-alert",
    )
    .with_screening()
    .with_body(
        &[],
        &[
            "subjectReference",
            "customerReference",
            "productChannel",
            "velocityScore",
            "unusualPattern",
            "countryRiskLevel",
            "metadataJson",
        ],
    ),
    Route::new(
        "listScreeningHistory",
        "GET",
        "/api/v1/sanction/screening/history",
    )
    .with_query(PAGE),
    // Ongoing monitoring
    Route::new(
        "registerMonitoring",
        "POST",
        "/api/v1/sanction/monitoring/register",
    )
    .with_body(
        &["externalCustomerId"],
        &["subjectType", "profileJson", "frequency", "riskDomainScope"],
    ),
    Route::new(
        "listMonitoringAlerts",
        "GET",
        "/api/v1/sanction/monitoring/alerts",
    )
    .with_query(&["status", "limit", "cursor", "includeTotal"]),
    Route::new(
        "listMonitoredEntities",
        "GET",
        "/api/v1/sanction/monitoring/entities",
    )
    .with_query(&["activeOnly", "limit", "cursor", "includeTotal"]),
    Route::new(
        "listMonitoringMatches",
        "GET",
        "/api/v1/sanction/monitoring/matches",
    )
    .with_query(&["status", "limit", "cursor"]),
    Route::new(
        "getDatasetFreshness",
        "GET",
        "/api/v1/sanction/monitoring/dataset-freshness",
    ),
    // Entity intelligence
    Route::new(
        "searchEntities",
        "GET",
        "/api/v1/sanction/intelligence/entity-search",
    )
    .with_query(&["q", "limit"]),
    Route::new(
        "getEntityProfile",
        "GET",
        "/api/v1/sanction/intelligence/entity-profiles/:entityId",
    )
    .with_query(&["screeningRequestId"]),
    Route::new(
        "getEntityGraph",
        "GET",
        "/api/v1/sanction/intelligence/entity-graph/:entityId",
    )
    .with_query(&["depth"]),
    Route::new(
        "getIndirectExposure",
        "GET",
        "/api/v1/sanction/intelligence/indirect-exposure/:entityId",
    )
    .with_query(&["maxDepth", "entityIds"]),
    Route::new(
        "getOwnershipAggregation",
        "GET",
        "/api/v1/sanction/intelligence/ownership-aggregation/:entityId",
    )
    .with_query(&["depth", "entityIds"]),
    // Your own deny list (read; adding an entry is not an API-key route)
    Route::new("listBlacklistEntries", "GET", "/api/v1/sanction/blacklist").with_query(PAGE),
    // Bulk screening: writes need sanction:batch_screen and X-Actor-Id
    // (SANCTION_ACTOR_ROUTES), reads sanction:batch_view.
    Route::new("listCatalog", "GET", "/api/v1/sanction/lists").with_query(&["riskDomain"]),
    Route::new("createBatch", "POST", "/api/v1/sanction/batches")
        .with_key()
        .with_body(
            &["name"],
            &[
                "retentionDays",
                "defaultSubjectType",
                "listScope",
                "headlineGroups",
            ],
        ),
    Route::new(
        "createBatchUploadSession",
        "POST",
        "/api/v1/sanction/batches/:batchId/upload-session",
    )
    .with_body(&["fileName", "contentType", "bytes", "sha256"], &[]),
    Route::new(
        "completeBatchUpload",
        "POST",
        "/api/v1/sanction/batches/:batchId/upload-complete",
    )
    .with_body(&["uploadId", "parts"], &[]),
    Route::new(
        "appendBatchRows",
        "POST",
        "/api/v1/sanction/batches/:batchId/rows",
    )
    .with_body(&["chunkNo", "rows"], &[]),
    Route::new(
        "setBatchColumnMapping",
        "POST",
        "/api/v1/sanction/batches/:batchId/column-mapping",
    )
    .with_body(&["mapping"], &["defaultSubjectType"]),
    Route::new(
        "getBatchValidation",
        "GET",
        "/api/v1/sanction/batches/:batchId/validation",
    ),
    Route::new(
        "getBatchEstimate",
        "GET",
        "/api/v1/sanction/batches/:batchId/estimate",
    ),
    Route::new(
        "submitBatch",
        "POST",
        "/api/v1/sanction/batches/:batchId/submit",
    )
    .with_body(&["confirmEstimate", "estimateAmountMinor"], &[]),
    Route::new(
        "cancelBatch",
        "POST",
        "/api/v1/sanction/batches/:batchId/cancel",
    )
    .with_body(&[], &["reason"]),
    Route::new("listBatches", "GET", "/api/v1/sanction/batches")
        .with_query(&["limit", "cursor", "status"]),
    Route::new("getBatch", "GET", "/api/v1/sanction/batches/:batchId"),
    Route::new(
        "listBatchResults",
        "GET",
        "/api/v1/sanction/batches/:batchId/results",
    )
    .with_query(&[
        "limit",
        "cursor",
        "decision",
        "tier",
        "group",
        "listId",
        "basis",
        "customerReference",
        "status",
    ]),
    Route::new(
        "getBatchResultRow",
        "GET",
        "/api/v1/sanction/batches/:batchId/results/:rowNo",
    ),
    Route::new(
        "getBatchReportUrl",
        "GET",
        "/api/v1/sanction/batches/:batchId/reports/:format",
    )
    .with_query(&["lang"]),
    Route::new("eraseBatch", "DELETE", "/api/v1/sanction/batches/:batchId")
        .with_body(&[], &["reason"]),
    Route::new(
        "getBatchErasureCertificate",
        "GET",
        "/api/v1/sanction/batches/:batchId/erasure-certificate",
    ),
];

/// The bulk screening writes: they carry `X-Actor-Id` (the Node table's
/// `actorId: true`), the person in your organization acting; required with
/// an API key.
pub const SANCTION_ACTOR_ROUTES: &[&str] = &[
    "createBatch",
    "createBatchUploadSession",
    "completeBatchUpload",
    "appendBatchRows",
    "setBatchColumnMapping",
    "submitBatch",
    "cancelBatch",
    "eraseBatch",
];

/// Fields of the nested lists, checked element by element:
/// `("route.field", element fields)`.
pub const SANCTION_NESTED_FIELDS: &[(&str, NestedFields)] = &[
    (
        "screenName.identifiers",
        NestedFields::new(&["type", "value"], &[]),
    ),
    (
        "screenTransaction.parties",
        NestedFields::new(
            &["name"],
            &[
                "role",
                "subjectType",
                "countryCode",
                "customerId",
                "dateOfBirth",
                "nationalId",
            ],
        ),
    ),
    (
        "screenTransaction.accounts",
        NestedFields::new(
            &["accountType", "value"],
            &["role", "providerCode", "chain"],
        ),
    ),
    (
        "createBatch.headlineGroups",
        NestedFields::new(&["id", "listIds"], &["labelTr", "labelEn"]),
    ),
    (
        "completeBatchUpload.parts",
        NestedFields::new(&["partNo", "etag"], &[]),
    ),
    (
        "appendBatchRows.rows",
        NestedFields::new(
            &["name"],
            &[
                "subjectType",
                "dateOfBirth",
                "country",
                "identifiers",
                "customerReference",
                "nationality",
                "residenceCountry",
                "registrationCountry",
            ],
        ),
    ),
];

/// Value sets checked before sending (`"route.field"`, allowed values);
/// the sanction service refuses anything else with 400.
pub const SANCTION_VALUE_SETS: &[(&str, &[&str])] = &[
    ("screenName.riskDomains", sanction_risk_domain::ALL),
    ("screenName.mode", sanction_screen_mode::ALL),
    ("screenName.subjectType", sanction_subject_type::ALL),
    ("screenWallet.mode", sanction_wallet_screen_mode::ALL),
    ("registerMonitoring.subjectType", sanction_subject_type::ALL),
    (
        "registerMonitoring.riskDomainScope",
        sanction_risk_domain::ALL,
    ),
    ("createBatch.defaultSubjectType", sanction_subject_type::ALL),
    // A row's subject type; the gateway checks it (listed for the catalog).
    (
        "appendBatchRows.rows.subjectType",
        sanction_subject_type::ALL,
    ),
    (
        "setBatchColumnMapping.defaultSubjectType",
        sanction_subject_type::ALL,
    ),
];

const BLOCKING_DECISIONS: &[&str] = &[
    "block", "blocked", "reject", "rejected", "review", "hit", "escalate",
];

/// Whether a screening answer (the `data` a screening method returned) can
/// be read as "nothing found".
///
/// True only when the answer has no match or hit of any kind
/// (`matches`, `hits`, `publicationHits`), is not sanctioned, blacklisted,
/// matched or case-requiring, carries no blocking `decision` and, when it
/// reports coverage, its `coverageStatus` is `COMPLETE`. A `PARTIAL` or
/// `DEGRADED` screening and a replay without coverage (`null`) are never
/// clear. A failed screening never reaches this function: the call fails.
/// Account and adverse-media screening report no coverage; for them the hits
/// and flags decide.
pub fn is_clear_screening(result: &Value) -> bool {
    let Some(object) = result.as_object() else {
        return false;
    };
    let non_empty_list = |key: &str| {
        object
            .get(key)
            .and_then(Value::as_array)
            .is_some_and(|list| !list.is_empty())
    };
    if ["matches", "hits", "publicationHits"]
        .iter()
        .any(|key| non_empty_list(key))
    {
        return false;
    }
    if ["isSanctioned", "isBlacklisted", "matched", "caseRequired"]
        .iter()
        .any(|key| object.get(*key) == Some(&Value::Bool(true)))
    {
        return false;
    }
    let decision = object
        .get("decision")
        .and_then(Value::as_str)
        .map(str::to_lowercase)
        .unwrap_or_default();
    if BLOCKING_DECISIONS.contains(&decision.as_str()) {
        return false;
    }
    match object.get("coverageStatus") {
        Some(status) => status.as_str() == Some(sanction_coverage_status::COMPLETE),
        None => true,
    }
}
