//! Schema document codec: single CheckRun, JSON/JSONL of CheckRuns, and the
//! manifest-friendly RunReport document.
//!
//! Canonical serialization:
//! - a CheckRun is one JSON object with a fixed key order (see
//!   [`crate::model::CheckRun::to_json_value`]);
//! - a RunReport is `{"$schema":"verdict-log/run/v1","aggregate":{...},"checks":[...]}`
//!   with the aggregate block recomputed from `checks` and verified on parse.

use crate::aggregate::{Aggregate, aggregate};
use crate::error::{Error, Result};
use crate::json::Json;
use crate::model::{CheckRun, SCHEMA, allowed_keys};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// Manifest-friendly verification run report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunReport {
    /// The individual check runs in report order (private: construct via
    /// `RunReport::new` / `from_json_*`, which validate representability).
    checks: Vec<CheckRun>,
    /// Optional tool/gate-specific extension object (single documented slot;
    /// unknown top-level keys are still rejected). Omitted when `None`.
    extensions: Option<Json>,
}

impl RunReport {
    /// Construct a validated report.
    pub fn new(checks: Vec<CheckRun>) -> Result<Self> {
        for run in &checks {
            run.validate()?;
        }
        // Ensure the aggregate coverage sums are representable in u64, so the
        // infallible serialization path can never saturate.
        aggregate(&checks)?;
        Ok(RunReport {
            checks,
            extensions: None,
        })
    }

    /// The individual check runs in report order.
    pub fn checks(&self) -> &[CheckRun] {
        &self.checks
    }

    /// Optional report-level extension object, if set.
    pub fn extensions(&self) -> Option<&Json> {
        self.extensions.as_ref()
    }

    /// Attach a report-level extension object (must be a JSON object).
    pub fn with_extensions(mut self, extensions: Json) -> Result<Self> {
        if !matches!(extensions, Json::Object(_)) {
            return Err(Error::new(
                "report: field `extensions` must be a JSON object",
            ));
        }
        self.extensions = Some(extensions);
        Ok(self)
    }

    /// Recomputed aggregate summary.
    ///
    /// Infallible: `checks` is private and every constructor (`new`,
    /// `from_json_str`) verifies the aggregate is representable, so the
    /// recomputation can never overflow.
    pub fn aggregate(&self) -> Aggregate {
        aggregate(&self.checks)
            .expect("RunReport construction validates aggregate representability")
    }

    /// Canonical JSON object: `$schema`, `aggregate`, `checks`, and
    /// `extensions` only when present.
    pub fn to_json_value(&self) -> Json {
        let mut fields = vec![
            ("$schema", Json::Str(String::from(SCHEMA))),
            ("aggregate", self.aggregate().to_json_value()),
            (
                "checks",
                Json::Array(self.checks.iter().map(|c| c.to_json_value()).collect()),
            ),
        ];
        if let Some(ext) = &self.extensions {
            fields.push(("extensions", ext.clone()));
        }
        Json::obj(fields)
    }

    /// Compact JSON string.
    pub fn to_json_compact(&self) -> String {
        self.to_json_value().to_compact()
    }

    /// Pretty-printed JSON string (2-space indent).
    pub fn to_json_pretty(&self) -> String {
        self.to_json_value().to_pretty()
    }

    /// Parse a RunReport from a JSON string.
    pub fn from_json_str(text: &str) -> Result<Self> {
        let value = Json::parse(text)?;
        RunReport::from_json_value(&value)
    }

    /// Parse a RunReport from a JSON value; verifies `$schema` and that the
    /// declared `aggregate` block matches the recomputed one.
    pub fn from_json_value(value: &Json) -> Result<Self> {
        let fields = value
            .as_object()
            .map_err(|e| Error::new(format!("report: {e}")))?;
        allowed_keys(
            fields,
            &["$schema", "aggregate", "checks", "extensions"],
            "report",
        )?;
        let schema = match value.get("$schema") {
            Some(Json::Str(s)) => s.clone(),
            Some(_) => return Err(Error::new("report: `$schema` must be a string")),
            None => return Err(Error::new("report: missing required field `$schema`")),
        };
        if schema != SCHEMA {
            return Err(Error::new(format!(
                "report: unsupported schema `{schema}` (expected `{SCHEMA}`)"
            )));
        }
        let checks_value = value
            .get("checks")
            .ok_or_else(|| Error::new("report: missing required field `checks`"))?
            .as_array()
            .map_err(|e| Error::new(format!("report.checks: {e}")))?;
        let mut checks = Vec::with_capacity(checks_value.len());
        for item in checks_value {
            checks.push(CheckRun::from_json_value(item)?);
        }
        let agg_value = value
            .get("aggregate")
            .ok_or_else(|| Error::new("report: missing required field `aggregate`"))?;
        let declared = Aggregate::from_json_value(agg_value)?;
        let computed = aggregate(&checks)?;
        if declared != computed {
            return Err(Error::new(
                "report: aggregate block does not match checks (stale or tampered report)",
            ));
        }
        let extensions = match value.get("extensions") {
            None => None,
            Some(Json::Object(_)) => value.get("extensions").cloned(),
            Some(Json::Null) => {
                return Err(Error::new(
                    "report: field `extensions` must be a JSON object, got null",
                ));
            }
            Some(_) => {
                return Err(Error::new(
                    "report: field `extensions` must be a JSON object",
                ));
            }
        };
        Ok(RunReport { checks, extensions })
    }
}

/// A parsed verdict-log document: either a full RunReport or a bare list of
/// CheckRuns (single object, JSON array, or JSONL lines).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Document {
    /// A RunReport document.
    Report(RunReport),
    /// A list of CheckRuns (not yet aggregated).
    Runs(Vec<CheckRun>),
}

impl Document {
    /// The check runs in the document.
    pub fn checks(&self) -> &[CheckRun] {
        match self {
            Document::Report(r) => r.checks(),
            Document::Runs(runs) => runs,
        }
    }

    /// Aggregate the runs in the document.
    ///
    /// Fallible: a `Document::Runs` can carry runs whose summed coverage would
    /// exceed `u64::MAX`, which the wire schema cannot represent. Callers that
    /// emit a report must surface this error rather than saturate.
    pub fn aggregate(&self) -> Result<Aggregate> {
        aggregate(self.checks())
    }
}

/// Parse a verdict-log document: RunReport object, JSON array of CheckRuns,
/// single CheckRun object, or JSONL lines of CheckRun objects.
pub fn parse_document(text: &str) -> Result<Document> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(Error::new("empty document"));
    }
    if trimmed.starts_with('[') {
        let value = Json::parse(trimmed)?;
        let items = value
            .as_array()
            .map_err(|e| Error::new(format!("document: {e}")))?;
        let mut runs = Vec::with_capacity(items.len());
        for item in items {
            runs.push(CheckRun::from_json_value(item)?);
        }
        aggregate(&runs)?;
        return Ok(Document::Runs(runs));
    }
    if trimmed.starts_with('{') {
        if let Ok(value) = Json::parse(trimmed) {
            let is_report = value.get("$schema").is_some() || value.get("checks").is_some();
            if is_report {
                return Ok(Document::Report(RunReport::from_json_value(&value)?));
            }
            let run = CheckRun::from_json_value(&value)?;
            aggregate(core::slice::from_ref(&run))?;
            return Ok(Document::Runs(vec![run]));
        }
        // Fall through to JSONL (multiple single-line objects).
    }
    let mut runs = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value = Json::parse(line).map_err(|e| Error::new(format!("line {}: {e}", idx + 1)))?;
        let run = CheckRun::from_json_value(&value)
            .map_err(|e| Error::new(format!("line {}: {e}", idx + 1)))?;
        runs.push(run);
    }
    if runs.is_empty() {
        return Err(Error::new("no check runs found"));
    }
    aggregate(&runs)?;
    Ok(Document::Runs(runs))
}

/// Parse a document and return only its check runs.
pub fn parse_runs(text: &str) -> Result<Vec<CheckRun>> {
    match parse_document(text)? {
        Document::Report(r) => Ok(r.checks().to_vec()),
        Document::Runs(runs) => Ok(runs),
    }
}
