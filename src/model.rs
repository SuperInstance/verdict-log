//! Core record types for the `verdict-log/run/v1` schema.

use crate::error::{Error, Result};
use crate::json::{Json, Num};
use crate::ratio::Ratio;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::str::FromStr;

/// The schema identifier carried by documents and JSON Schema `$id`.
pub const SCHEMA: &str = "verdict-log/run/v1";

/// Verdict status of a single verification run.
///
/// The taxonomy deliberately separates *rejection* (the checker examined the
/// artifact and refused it) from every form of *no verdict* (the checker could
/// not reach a verdict). A declined or unfinished run is never a rejection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// The checker accepted the covered part of the artifact.
    Pass,
    /// The checker examined the artifact and rejected it.
    Reject,
    /// The checker declined to give a verdict; a `Cause` is required.
    NoVerdict,
    /// The run is still in progress (for example a kernel still computing).
    Pending,
    /// The check was scheduled but never ran.
    NotRun,
}

impl Status {
    /// Canonical schema string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Status::Pass => "pass",
            Status::Reject => "reject",
            Status::NoVerdict => "no_verdict",
            Status::Pending => "pending",
            Status::NotRun => "not_run",
        }
    }

    /// All statuses in taxonomy order.
    pub const ALL: [Status; 5] = [
        Status::Pass,
        Status::Reject,
        Status::NoVerdict,
        Status::Pending,
        Status::NotRun,
    ];

    /// Parse a canonical schema string (inherent convenience wrapper for
    /// `FromStr`; callers need not import the trait).
    // Kept for API stability: the `FromStr` impl exists, but callers of the
    // original inherent method should not have to import the trait.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Result<Self> {
        <Self as FromStr>::from_str(s)
    }
}

impl FromStr for Status {
    type Err = Error;

    /// Parse a canonical schema string.
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "pass" => Ok(Status::Pass),
            "reject" => Ok(Status::Reject),
            "no_verdict" => Ok(Status::NoVerdict),
            "pending" => Ok(Status::Pending),
            "not_run" => Ok(Status::NotRun),
            other => Err(Error::new(format!(
                "invalid status `{other}` (expected one of pass, reject, no_verdict, pending, not_run)"
            ))),
        }
    }
}

/// Why a run produced no verdict. (Order is the canonical taxonomy order.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cause {
    /// The checker's in-memory arena/model ran out of room (for example
    /// `declined: arena: expr constructor at capacity`).
    Capacity,
    /// A tool/version in the stack could not process the artifact
    /// (for example `declined: in-process model of Hironaka.PrincCert: reflexive member`).
    VersionSkew,
    /// A named construct or feature is not supported by the checker.
    UnsupportedConstruct,
    /// A per-declaration or global resource budget (fuel, time, stack, memory)
    /// was exhausted.
    ResourceLimit,
    /// The input was malformed, truncated, unreadable or otherwise broken.
    /// Orthogonal to `Reject`: a broken input is never a rejected proof.
    BrokenInput,
    /// The check was never started.
    NotRun,
    /// An operator stopped the run before it produced a verdict.
    OperatorAbort,
}

impl Cause {
    /// Canonical schema string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Cause::Capacity => "capacity",
            Cause::VersionSkew => "version_skew",
            Cause::UnsupportedConstruct => "unsupported_construct",
            Cause::ResourceLimit => "resource_limit",
            Cause::BrokenInput => "broken_input",
            Cause::NotRun => "not_run",
            Cause::OperatorAbort => "operator_abort",
        }
    }

    /// All causes in taxonomy order.
    pub const ALL: [Cause; 7] = [
        Cause::Capacity,
        Cause::VersionSkew,
        Cause::UnsupportedConstruct,
        Cause::ResourceLimit,
        Cause::BrokenInput,
        Cause::NotRun,
        Cause::OperatorAbort,
    ];

    pub(crate) const fn index(self) -> usize {
        match self {
            Cause::Capacity => 0,
            Cause::VersionSkew => 1,
            Cause::UnsupportedConstruct => 2,
            Cause::ResourceLimit => 3,
            Cause::BrokenInput => 4,
            Cause::NotRun => 5,
            Cause::OperatorAbort => 6,
        }
    }

    /// Parse a canonical schema string (inherent convenience wrapper for
    /// `FromStr`; callers need not import the trait).
    // Kept for API stability: the `FromStr` impl exists, but callers of the
    // original inherent method should not have to import the trait.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Result<Self> {
        <Self as FromStr>::from_str(s)
    }
}

impl FromStr for Cause {
    type Err = Error;

    /// Parse a canonical schema string.
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "capacity" => Ok(Cause::Capacity),
            "version_skew" => Ok(Cause::VersionSkew),
            "unsupported_construct" => Ok(Cause::UnsupportedConstruct),
            "resource_limit" => Ok(Cause::ResourceLimit),
            "broken_input" => Ok(Cause::BrokenInput),
            "not_run" => Ok(Cause::NotRun),
            "operator_abort" => Ok(Cause::OperatorAbort),
            other => Err(Error::new(format!("invalid cause `{other}`"))),
        }
    }
}

/// Round `1000 * checked / total` to the nearest integer (tenths of a percent).
///
/// Returns `None` when `total == 0` (no coverage is defined).
pub fn ratio_percent_tenths(checked: u64, total: u64) -> Option<u64> {
    // A coverage ratio is only defined for `checked <= total`; anything else
    // would produce a percentage above 100% (and for extreme inputs would not
    // fit in `u64`). Reject rather than wrap.
    if total == 0 || checked > total {
        return None;
    }
    let c = checked as u128;
    let t = total as u128;
    // `checked <= total` guarantees the result is in `0..=1000`.
    u64::try_from((c * 1000 + t / 2) / t).ok()
}

/// Format tenths of a percent as a decimal percentage, e.g. `690 -> "69.0%"`.
pub fn percent_string_from_tenths(tenths: u64) -> String {
    format!("{}.{}%", tenths / 10, tenths % 10)
}

/// Coverage of a verification run: how many units were checked out of the total.
///
/// `checked` counts units for which the tool reached a decision (accepted or
/// rejected) — not merely units it read. `unit` names the unit, e.g.
/// `"declarations"` or `"theorems"`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coverage {
    /// Units checked (accepted or rejected).
    pub checked: u64,
    /// Total units in scope.
    pub total: u64,
    /// Unit name, e.g. "declarations".
    pub unit: String,
}

impl Coverage {
    /// Construct and validate a coverage value.
    pub fn new(checked: u64, total: u64, unit: impl Into<String>) -> Result<Self> {
        let cov = Coverage {
            checked,
            total,
            unit: unit.into(),
        };
        cov.validate()?;
        Ok(cov)
    }

    /// Validate the coverage fields.
    pub fn validate(&self) -> Result<()> {
        // Reject both empty and whitespace-only unit names; a whitespace-only
        // unit would split aggregate rows into meaningless variants.
        if self.unit.trim().is_empty() {
            return Err(Error::new(
                "coverage.unit must not be empty or whitespace-only",
            ));
        }
        if self.checked > self.total {
            return Err(Error::new(format!(
                "coverage.checked ({}) exceeds coverage.total ({})",
                self.checked, self.total
            )));
        }
        Ok(())
    }

    /// Ratio `checked / total`, or `None` when `total == 0`.
    ///
    /// This is the lossy `f64` convenience view; for exact integer arithmetic
    /// prefer [`Coverage::exact_ratio`] and [`Coverage::percent_tenths`].
    pub fn ratio(&self) -> Option<f64> {
        if self.total == 0 {
            None
        } else {
            Some(self.checked as f64 / self.total as f64)
        }
    }

    /// Exact reduced ratio `checked / total`, or `None` when `total == 0`.
    ///
    /// Unlike [`Coverage::ratio`], this never rounds: `(u64::MAX-1)/u64::MAX`
    /// stays distinct from `1/1`.
    pub fn exact_ratio(&self) -> Option<Ratio> {
        if self.total == 0 {
            return None;
        }
        Ratio::new(self.checked, self.total).ok()
    }

    /// Percentage string with `decimals` decimal places (e.g. `69.037%` at 3),
    /// computed with exact integer arithmetic. Returns `None` when `total == 0`,
    /// when `decimals` exceeds [`crate::ratio::MAX_DECIMALS`], or on integer
    /// overflow.
    pub fn percent_fixed(&self, decimals: u8) -> Option<String> {
        self.exact_ratio()?.percent_with_decimals(decimals).ok()
    }

    /// Percentage rounded to tenths of a percent (`690` means `69.0%`).
    pub fn percent_tenths(&self) -> Option<u64> {
        ratio_percent_tenths(self.checked, self.total)
    }

    /// Percentage string such as `"69.0%"`, or `None` when `total == 0`.
    pub fn percent_string(&self) -> Option<String> {
        self.percent_tenths().map(percent_string_from_tenths)
    }

    /// Canonical JSON object: `{"checked":..,"total":..,"unit":".."}`.
    pub fn to_json_value(&self) -> Json {
        Json::obj(vec![
            ("checked", Json::Num(Num::UInt(self.checked))),
            ("total", Json::Num(Num::UInt(self.total))),
            ("unit", Json::Str(self.unit.clone())),
        ])
    }

    /// Parse a coverage object (strict: exactly these three keys).
    pub fn from_json_value(value: &Json) -> Result<Self> {
        let fields = value
            .as_object()
            .map_err(|e| Error::new(format!("coverage: {e}")))?;
        allowed_keys(fields, &["checked", "total", "unit"], "coverage")?;
        let checked = req_u64(value, "coverage", "checked")?;
        let total = req_u64(value, "coverage", "total")?;
        let unit = req_str(value, "coverage", "unit")?;
        Coverage::new(checked, total, unit)
    }
}

/// A timestamped (or untimestamped) event in a run's timeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineEvent {
    /// RFC3339 timestamp if known.
    pub at: Option<String>,
    /// Short event name, e.g. `"accepted_prefix"`, `"declined"`, `"started"`.
    pub event: String,
    /// Optional free-form detail.
    pub detail: Option<String>,
}

impl TimelineEvent {
    /// Construct a minimal timeline event.
    pub fn new(event: impl Into<String>) -> Self {
        TimelineEvent {
            at: None,
            event: event.into(),
            detail: None,
        }
    }

    /// Builder: attach a free-form detail string.
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Builder: attach an RFC3339 timestamp.
    pub fn with_at(mut self, at: impl Into<String>) -> Self {
        self.at = Some(at.into());
        self
    }

    /// Validate the event.
    pub fn validate(&self) -> Result<()> {
        if self.event.is_empty() {
            return Err(Error::new("timeline.event must not be empty"));
        }
        if let Some(at) = &self.at {
            validate_timestamp("timeline.at", at)?;
        }
        Ok(())
    }

    /// Canonical JSON object: `{"at":..,"event":..,"detail":..}`.
    pub fn to_json_value(&self) -> Json {
        Json::obj(vec![
            ("at", opt_json_str(&self.at)),
            ("event", Json::Str(self.event.clone())),
            ("detail", opt_json_str(&self.detail)),
        ])
    }

    /// Parse a timeline event object (strict: at, event, detail).
    pub fn from_json_value(value: &Json) -> Result<Self> {
        let fields = value
            .as_object()
            .map_err(|e| Error::new(format!("timeline event: {e}")))?;
        allowed_keys(fields, &["at", "event", "detail"], "timeline event")?;
        let event = req_str(value, "timeline event", "event")?;
        // The schema requires all three keys to be present (`at` and `detail`
        // may be null but must exist), so a missing key is rejected here.
        let at = req_opt_str(value, "timeline event", "at")?;
        let detail = req_opt_str(value, "timeline event", "detail")?;
        let ev = TimelineEvent { at, event, detail };
        ev.validate()?;
        Ok(ev)
    }
}

/// Record of a single verification run (the cross-checker report layer).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRun {
    /// Check name / label, e.g. `"comparator"` or `"con-ron --compare"`.
    pub check: String,
    /// Tool name, e.g. `"con-ron"`.
    pub tool: String,
    /// Tool version, e.g. `"v4.37.0-rc2"` (or `"unknown"` when not stated).
    pub tool_version: String,
    /// Run start time (RFC3339), if known.
    pub started_at: Option<String>,
    /// Run end time (RFC3339), if known.
    pub ended_at: Option<String>,
    /// Process exit code, if the run exited.
    pub exit_code: Option<i32>,
    /// Verdict status.
    pub status: Status,
    /// Non-verdict cause; required for `NoVerdict`, forbidden for `Pass`/`Reject`/`Pending`.
    pub cause: Option<Cause>,
    /// Coverage over the artifact, if the tool reported it.
    pub coverage: Option<Coverage>,
    /// Peak memory in bytes (decimal bytes; 1 GB = 1,000,000,000 B in adapters).
    pub peak_mem_bytes: Option<u64>,
    /// Free-form diagnostic detail (typically the checker's decline/reject message).
    pub diagnostic: Option<String>,
    /// Artifact name or path, if known.
    pub artifact: Option<String>,
    /// Artifact digest, conventionally `"sha256:<64 hex>"`.
    pub artifact_digest: Option<String>,
    /// Timeline events (may be empty).
    pub timeline: Vec<TimelineEvent>,
    /// Optional tool/gate-specific extension object. Unknown top-level keys
    /// are still rejected; this is the single documented extension slot.
    /// Omitted from emitted JSON when `None` so existing records stay
    /// byte-identical.
    pub extensions: Option<Json>,
}

impl Default for CheckRun {
    fn default() -> Self {
        CheckRun {
            check: String::new(),
            tool: String::new(),
            tool_version: String::new(),
            started_at: None,
            ended_at: None,
            exit_code: None,
            status: Status::NotRun,
            cause: None,
            coverage: None,
            peak_mem_bytes: None,
            diagnostic: None,
            artifact: None,
            artifact_digest: None,
            timeline: Vec::new(),
            extensions: None,
        }
    }
}

impl CheckRun {
    /// Construct a CheckRun with required identity fields and no optional data.
    /// Callers are responsible for setting a `cause` when `status` is
    /// `NoVerdict`; `validate()` / `RunReport::new` enforce that on emit.
    pub fn new(
        check: impl Into<String>,
        tool: impl Into<String>,
        tool_version: impl Into<String>,
        status: Status,
    ) -> Self {
        CheckRun {
            check: check.into(),
            tool: tool.into(),
            tool_version: tool_version.into(),
            status,
            ..CheckRun::default()
        }
    }

    /// Convenience constructor for a `pass` run.
    pub fn pass(
        check: impl Into<String>,
        tool: impl Into<String>,
        tool_version: impl Into<String>,
    ) -> Self {
        CheckRun::new(check, tool, tool_version, Status::Pass)
    }

    /// Convenience constructor for a `reject` run.
    pub fn reject(
        check: impl Into<String>,
        tool: impl Into<String>,
        tool_version: impl Into<String>,
    ) -> Self {
        CheckRun::new(check, tool, tool_version, Status::Reject)
    }

    /// Convenience constructor for a `no_verdict` run with a required cause.
    pub fn no_verdict(
        check: impl Into<String>,
        tool: impl Into<String>,
        tool_version: impl Into<String>,
        cause: Cause,
    ) -> Self {
        let mut run = CheckRun::new(check, tool, tool_version, Status::NoVerdict);
        run.cause = Some(cause);
        run
    }

    /// Validate schema and cross-field invariants.
    pub fn validate(&self) -> Result<()> {
        if self.check.is_empty() {
            return Err(Error::new("field `check` must not be empty"));
        }
        if self.tool.is_empty() {
            return Err(Error::new("field `tool` must not be empty"));
        }
        if self.tool_version.is_empty() {
            return Err(Error::new("field `tool_version` must not be empty"));
        }
        match (self.status, self.cause) {
            (Status::Pass, Some(_)) => {
                return Err(Error::new(format!(
                    "check `{}`: status pass must not carry a non-verdict cause",
                    self.check
                )));
            }
            (Status::Reject, Some(_)) => {
                return Err(Error::new(format!(
                    "check `{}`: status reject must not carry a non-verdict cause",
                    self.check
                )));
            }
            (Status::Pending, Some(_)) => {
                return Err(Error::new(format!(
                    "check `{}`: status pending must not carry a non-verdict cause",
                    self.check
                )));
            }
            (Status::NoVerdict, None) => {
                return Err(Error::new(format!(
                    "check `{}`: status no_verdict requires a cause",
                    self.check
                )));
            }
            (Status::NoVerdict, Some(Cause::NotRun)) => {
                return Err(Error::new(format!(
                    "check `{}`: status no_verdict cannot use cause not_run (use status not_run)",
                    self.check
                )));
            }
            (Status::NotRun, Some(c)) if c != Cause::NotRun && c != Cause::OperatorAbort => {
                return Err(Error::new(format!(
                    "check `{}`: status not_run allows only cause not_run, operator_abort or null",
                    self.check
                )));
            }
            _ => {}
        }
        if let Some(t) = &self.started_at {
            validate_timestamp("started_at", t)?;
        }
        if let Some(t) = &self.ended_at {
            validate_timestamp("ended_at", t)?;
        }
        if let Some(cov) = &self.coverage {
            cov.validate()?;
        }
        for ev in &self.timeline {
            ev.validate()?;
        }
        if let Some(ext) = &self.extensions {
            if !matches!(ext, Json::Object(_)) {
                return Err(Error::new(format!(
                    "check `{}`: field `extensions` must be a JSON object",
                    self.check
                )));
            }
        }
        Ok(())
    }

    /// Canonical JSON object in fixed key order:
    /// `check, tool, tool_version, started_at, ended_at, exit_code, status,
    /// cause, coverage, peak_mem_bytes, diagnostic, artifact, artifact_digest, timeline`
    /// and, only when present, `extensions`.
    pub fn to_json_value(&self) -> Json {
        let mut fields = vec![
            ("check", Json::Str(self.check.clone())),
            ("tool", Json::Str(self.tool.clone())),
            ("tool_version", Json::Str(self.tool_version.clone())),
            ("started_at", opt_json_str(&self.started_at)),
            ("ended_at", opt_json_str(&self.ended_at)),
            (
                "exit_code",
                match self.exit_code {
                    Some(c) => Json::Num(Num::Int(c as i64)),
                    None => Json::Null,
                },
            ),
            ("status", Json::Str(String::from(self.status.as_str()))),
            (
                "cause",
                match self.cause {
                    Some(c) => Json::Str(String::from(c.as_str())),
                    None => Json::Null,
                },
            ),
            (
                "coverage",
                match &self.coverage {
                    Some(c) => c.to_json_value(),
                    None => Json::Null,
                },
            ),
            (
                "peak_mem_bytes",
                match self.peak_mem_bytes {
                    Some(m) => Json::Num(Num::UInt(m)),
                    None => Json::Null,
                },
            ),
            ("diagnostic", opt_json_str(&self.diagnostic)),
            ("artifact", opt_json_str(&self.artifact)),
            ("artifact_digest", opt_json_str(&self.artifact_digest)),
            (
                "timeline",
                Json::Array(self.timeline.iter().map(|e| e.to_json_value()).collect()),
            ),
        ];
        if let Some(ext) = &self.extensions {
            fields.push(("extensions", ext.clone()));
        }
        Json::obj(fields)
    }

    /// Compact canonical JSON string (one JSONL line).
    pub fn to_json(&self) -> String {
        self.to_json_value().to_compact()
    }

    /// Parse a CheckRun from a JSON value (strict: unknown keys are rejected).
    pub fn from_json_value(value: &Json) -> Result<Self> {
        const KEYS: [&str; 15] = [
            "check",
            "tool",
            "tool_version",
            "started_at",
            "ended_at",
            "exit_code",
            "status",
            "cause",
            "coverage",
            "peak_mem_bytes",
            "diagnostic",
            "artifact",
            "artifact_digest",
            "timeline",
            "extensions",
        ];
        let fields = value
            .as_object()
            .map_err(|e| Error::new(format!("check run: {e}")))?;
        allowed_keys(fields, &KEYS, "check run")?;
        // The schema requires all 14 keys. Strings `check`/`tool`/`tool_version`/
        // `status` must be non-null; every other key must be present (nullable).
        let check = req_str(value, "check run", "check")?;
        let tool = req_str(value, "check run", "tool")?;
        let tool_version = req_str(value, "check run", "tool_version")?;
        let started_at = req_opt_str(value, "check run", "started_at")?;
        let ended_at = req_opt_str(value, "check run", "ended_at")?;
        let exit_code = req_opt_i32(value, "check run", "exit_code")?;
        let status = Status::from_str(&req_str(value, "check run", "status")?)?;
        let cause = match value.get("cause") {
            None => {
                return Err(Error::new("check run: missing required field `cause`"));
            }
            Some(Json::Null) => None,
            Some(Json::Str(s)) => Some(Cause::from_str(s)?),
            Some(_) => return Err(Error::new("field `cause`: expected string or null")),
        };
        let coverage = match value.get("coverage") {
            None => {
                return Err(Error::new("check run: missing required field `coverage`"));
            }
            Some(Json::Null) => None,
            Some(v) => Some(Coverage::from_json_value(v)?),
        };
        let peak_mem_bytes = match value.get("peak_mem_bytes") {
            None => {
                return Err(Error::new(
                    "check run: missing required field `peak_mem_bytes`",
                ));
            }
            Some(Json::Null) => None,
            Some(v) => Some(
                v.as_u64()
                    .map_err(|e| Error::new(format!("field `peak_mem_bytes`: {e}")))?,
            ),
        };
        let diagnostic = req_opt_str(value, "check run", "diagnostic")?;
        let artifact = req_opt_str(value, "check run", "artifact")?;
        let artifact_digest = req_opt_str(value, "check run", "artifact_digest")?;
        let timeline = match value.get("timeline") {
            None => {
                return Err(Error::new("check run: missing required field `timeline`"));
            }
            Some(Json::Null) => {
                return Err(Error::new("field `timeline`: expected array, got null"));
            }
            Some(v) => {
                let items = v
                    .as_array()
                    .map_err(|e| Error::new(format!("field `timeline`: {e}")))?;
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(TimelineEvent::from_json_value(item)?);
                }
                out
            }
        };
        let extensions = match value.get("extensions") {
            None => None,
            Some(Json::Object(_)) => value.get("extensions").cloned(),
            Some(Json::Null) => {
                return Err(Error::new(
                    "check run: field `extensions` must be a JSON object, got null",
                ));
            }
            Some(_) => {
                return Err(Error::new(
                    "check run: field `extensions` must be a JSON object",
                ));
            }
        };
        let run = CheckRun {
            check,
            tool,
            tool_version,
            started_at,
            ended_at,
            exit_code,
            status,
            cause,
            coverage,
            peak_mem_bytes,
            diagnostic,
            artifact,
            artifact_digest,
            timeline,
            extensions,
        };
        run.validate()?;
        Ok(run)
    }

    /// Parse a CheckRun from a JSON string.
    pub fn from_json_str(text: &str) -> Result<Self> {
        let value = Json::parse(text)?;
        CheckRun::from_json_value(&value)
    }
}

pub(crate) fn opt_json_str(value: &Option<String>) -> Json {
    match value {
        Some(s) => Json::Str(s.clone()),
        None => Json::Null,
    }
}

pub(crate) fn allowed_keys(fields: &[(String, Json)], allowed: &[&str], what: &str) -> Result<()> {
    for (k, _) in fields {
        if !allowed.contains(&k.as_str()) {
            return Err(Error::new(format!("{what}: unknown field `{k}`")));
        }
    }
    Ok(())
}

pub(crate) fn req_str(value: &Json, what: &str, key: &str) -> Result<String> {
    match value.get(key) {
        Some(Json::Str(s)) => Ok(s.clone()),
        Some(_) => Err(Error::new(format!("{what}: field `{key}` expected string"))),
        None => Err(Error::new(format!(
            "{what}: missing required field `{key}`"
        ))),
    }
}

pub(crate) fn req_u64(value: &Json, what: &str, key: &str) -> Result<u64> {
    match value.get(key) {
        Some(v) => v
            .as_u64()
            .map_err(|e| Error::new(format!("{what}: field `{key}`: {e}"))),
        None => Err(Error::new(format!(
            "{what}: missing required field `{key}`"
        ))),
    }
}

/// Requires the key to be present (the schema lists it as required); only a
/// null value maps to `None`.
pub(crate) fn req_opt_str(value: &Json, what: &str, key: &str) -> Result<Option<String>> {
    match value.get(key) {
        Some(Json::Null) => Ok(None),
        Some(Json::Str(s)) => Ok(Some(s.clone())),
        Some(_) => Err(Error::new(format!(
            "{what}: field `{key}` expected string or null"
        ))),
        None => Err(Error::new(format!(
            "{what}: missing required field `{key}`"
        ))),
    }
}

fn req_opt_i32(value: &Json, what: &str, key: &str) -> Result<Option<i32>> {
    match value.get(key) {
        Some(Json::Null) => Ok(None),
        Some(Json::Num(Num::Int(n))) => i32::try_from(*n)
            .map(Some)
            .map_err(|_| Error::new(format!("{what}: field `{key}`: integer out of i32 range"))),
        Some(Json::Num(Num::UInt(n))) => i32::try_from(*n)
            .map(Some)
            .map_err(|_| Error::new(format!("{what}: field `{key}`: integer out of i32 range"))),
        Some(_) => Err(Error::new(format!(
            "{what}: field `{key}`: expected integer or null"
        ))),
        None => Err(Error::new(format!(
            "{what}: missing required field `{key}`"
        ))),
    }
}

/// Strict RFC3339 timestamp validation (UTC or numeric offset).
///
/// Accepts `YYYY-MM-DD[Tt]HH:MM:SS(.f+)?(Z|z|[+-]HH:MM)` with a calendar-valid
/// date and an in-range time/offset. Rejects invalid calendar dates (e.g. Feb 31),
/// a bare `.` fraction, an out-of-range offset such as `+99:99`, and any
/// trailing garbage.
pub(crate) fn validate_timestamp(field: &str, s: &str) -> Result<()> {
    if !is_valid_rfc3339(s) {
        return Err(Error::new(format!(
            "field `{field}`: invalid RFC3339 timestamp `{s}`"
        )));
    }
    Ok(())
}

fn is_valid_rfc3339(s: &str) -> bool {
    let b = s.as_bytes();
    let n = b.len();
    if n < 20 {
        return false;
    }
    let digits = |start: usize, end: usize| -> bool {
        end <= b.len() && b[start..end].iter().all(|c| c.is_ascii_digit())
    };
    let val = |start: usize, end: usize| -> u32 {
        let mut v = 0u32;
        for &c in &b[start..end] {
            v = v * 10 + (c - b'0') as u32;
        }
        v
    };
    // date + time shape
    if !digits(0, 4)
        || b[4] != b'-'
        || !digits(5, 7)
        || b[7] != b'-'
        || !digits(8, 10)
        || !matches!(b[10], b'T' | b't')
        || !digits(11, 13)
        || b[13] != b':'
        || !digits(14, 16)
        || b[16] != b':'
        || !digits(17, 19)
    {
        return false;
    }
    let year = val(0, 4);
    let month = val(5, 7);
    let day = val(8, 10);
    let hour = val(11, 13);
    let minute = val(14, 16);
    let second = val(17, 19);
    if !(1..=12).contains(&month)
        || day < 1
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return false;
    }
    let mut i = 19;
    // optional fractional seconds: '.' followed by at least one digit
    if i < n && b[i] == b'.' {
        i += 1;
        let frac_start = i;
        while i < n && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == frac_start {
            return false; // bare '.'
        }
    }
    // timezone
    if i >= n {
        return false;
    }
    match b[i] {
        b'Z' | b'z' => {
            i += 1;
        }
        b'+' | b'-' => {
            i += 1;
            if i + 5 > n || b[i + 2] != b':' || !digits(i, i + 2) || !digits(i + 3, i + 5) {
                return false;
            }
            let oh = val(i, i + 2);
            let om = val(i + 3, i + 5);
            if oh > 23 || om > 59 {
                return false;
            }
            i += 5;
        }
        _ => return false,
    }
    i == n
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn is_leap_year(y: u32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}
