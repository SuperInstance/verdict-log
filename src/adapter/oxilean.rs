//! Adapter for an OxiLean-style FileReport / Summary JSON fixture.
//!
//! The field names here are a *realistic synthetic* model built from OxiLean's
//! documented semantics (three-bucket verdicts `verified` / `unsupported
//! (named)` / `rejected`, exit code 0 / 1 / 2, per-declaration fuel/timeout
//! limits reported as `unsupported`, and a `--json` report), not a byte-exact
//! copy of OxiLean's internal JSON schema (which was not available offline).
//!
//! Mapping to the five-cause taxonomy:
//! - broken input (`error` field, exit 2) -> NoVerdict + Cause::BrokenInput;
//! - any rejected declaration -> Reject (the alarm; never conflated with decline);
//! - unsupported declarations -> NoVerdict with cause chosen from the dominant
//!   named bucket: resource-limit buckets (fuel / timeout / resource limit /
//!   budget) map to Cause::ResourceLimit, every other named bucket maps to
//!   Cause::UnsupportedConstruct. This is the conflation the schema makes
//!   explicit: OxiLean reports both buckets as `unsupported`.

use crate::error::{Error, Result};
use crate::json::Json;
use crate::model::{Cause, CheckRun, Coverage, Status};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// Default tool name when the report omits one.
pub const DEFAULT_TOOL: &str = "oxilean-verify";

#[derive(Clone, Default)]
struct Defaults {
    tool: Option<String>,
    tool_version: Option<String>,
    started_at: Option<String>,
    ended_at: Option<String>,
    exit_code: Option<i32>,
    peak_mem_bytes: Option<u64>,
}

struct Counts {
    total: u64,
    verified: u64,
    unsupported: u64,
    rejected: u64,
    reasons: Vec<(String, u64)>,
    rejected_names: Vec<String>,
}

/// Parse a single OxiLean-style FileReport JSON object into one CheckRun.
pub fn from_file_report(text: &str) -> Result<CheckRun> {
    let value = Json::parse(text)?;
    file_report_to_run(&value, &Defaults::default())
}

/// Parse an OxiLean-style Summary JSON object into CheckRuns: one per entry in
/// `files` when present, otherwise a single run from `totals`.
pub fn from_summary(text: &str) -> Result<Vec<CheckRun>> {
    let value = Json::parse(text)?;
    summary_to_runs(&value, &Defaults::default())
}

/// Parse JSONL where each line is a FileReport or Summary object.
pub fn from_jsonl(text: &str) -> Result<Vec<CheckRun>> {
    let mut out = Vec::new();
    let defaults = Defaults::default();
    for (idx, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value =
            Json::parse(line).map_err(|e| Error::new(format!("oxilean line {}: {e}", idx + 1)))?;
        out.extend(
            value_to_runs(&value, &defaults)
                .map_err(|e| Error::new(format!("oxilean line {}: {e}", idx + 1)))?,
        );
    }
    if out.is_empty() {
        return Err(Error::new("oxilean: no reports found"));
    }
    Ok(out)
}

/// Auto-detect a single JSON value / JSON array / JSONL of FileReport or
/// Summary objects.
pub fn parse(text: &str) -> Result<Vec<CheckRun>> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(Error::new("oxilean: empty input"));
    }
    let defaults = Defaults::default();
    if trimmed.starts_with('[') {
        let value = Json::parse(trimmed)?;
        let items = value
            .as_array()
            .map_err(|e| Error::new(format!("oxilean: {e}")))?;
        let mut out = Vec::new();
        for item in items {
            out.extend(value_to_runs(item, &defaults)?);
        }
        if out.is_empty() {
            return Err(Error::new("oxilean: no reports found"));
        }
        return Ok(out);
    }
    if trimmed.starts_with('{') {
        if let Ok(value) = Json::parse(trimmed) {
            return value_to_runs(&value, &defaults);
        }
    }
    from_jsonl(text)
}

fn value_to_runs(value: &Json, defaults: &Defaults) -> Result<Vec<CheckRun>> {
    if value.get("files").is_some() || value.get("totals").is_some() {
        summary_to_runs(value, defaults)
    } else {
        Ok(vec![file_report_to_run(value, defaults)?])
    }
}

fn summary_to_runs(value: &Json, defaults: &Defaults) -> Result<Vec<CheckRun>> {
    value
        .as_object()
        .map_err(|e| Error::new(format!("oxilean summary: {e}")))?;
    let mut inherited = defaults.clone();
    if let Some(s) = opt_str_field(value, "tool")? {
        inherited.tool = Some(s);
    }
    match opt_str_field(value, "tool_version")? {
        Some(s) => inherited.tool_version = Some(s),
        None => {
            if let Some(s) = opt_str_field(value, "version")? {
                inherited.tool_version = Some(s);
            }
        }
    }
    if let Some(s) = opt_str_field(value, "started_at")? {
        inherited.started_at = Some(s);
    }
    if let Some(s) = opt_str_field(value, "ended_at")? {
        inherited.ended_at = Some(s);
    }
    if let Some(c) = opt_i32_field(value, "exit_code")? {
        inherited.exit_code = Some(c);
    }
    if let Some(m) = opt_u64_field(value, "peak_memory_bytes")? {
        inherited.peak_mem_bytes = Some(m);
    }
    if let Some(files_val) = value.get("files") {
        let arr = files_val
            .as_array()
            .map_err(|e| Error::new(format!("oxilean summary: files: {e}")))?;
        if !arr.is_empty() {
            // A summary-level error must not be silently discarded when there
            // are per-file runs (F2).
            if let Some(err) = opt_str_field(value, "error")? {
                return Err(Error::new(format!(
                    "oxilean summary: top-level error `{err}` cannot be combined with files[]"
                )));
            }
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                out.push(file_report_to_run(item, &inherited)?);
            }
            // If a `totals` block is present it must agree with the sum of the
            // per-file counts; otherwise the summary is internally inconsistent.
            if let Some(totals_val) = value.get("totals") {
                if !matches!(totals_val, Json::Null) {
                    let totals = counts_from_container(totals_val)?;
                    let (mut sum_v, mut sum_u, mut sum_r, mut sum_t) = (0u64, 0u64, 0u64, 0u64);
                    for item in arr {
                        if let Some(c) = parse_counts(item)? {
                            sum_v = sum_v.checked_add(c.verified).ok_or_else(|| {
                                Error::new("oxilean summary: count overflow summing files")
                            })?;
                            sum_u = sum_u.checked_add(c.unsupported).ok_or_else(|| {
                                Error::new("oxilean summary: count overflow summing files")
                            })?;
                            sum_r = sum_r.checked_add(c.rejected).ok_or_else(|| {
                                Error::new("oxilean summary: count overflow summing files")
                            })?;
                            sum_t = sum_t.checked_add(c.total).ok_or_else(|| {
                                Error::new("oxilean summary: count overflow summing files")
                            })?;
                        }
                    }
                    if totals.total != sum_t
                        || totals.verified != sum_v
                        || totals.unsupported != sum_u
                        || totals.rejected != sum_r
                    {
                        return Err(Error::new(
                            "oxilean summary: totals do not match the sum of files[]",
                        ));
                    }
                }
            }
            return Ok(out);
        }
    }
    let totals = value.get("totals").unwrap_or(value);
    let counts = counts_from_container(totals)?;
    let error = opt_str_field(value, "error")?;
    let run = assemble_run(value, &inherited, Some(counts), error)?;
    Ok(vec![run])
}

fn file_report_to_run(value: &Json, defaults: &Defaults) -> Result<CheckRun> {
    value
        .as_object()
        .map_err(|e| Error::new(format!("oxilean file report: {e}")))?;
    let error = match value.get("error") {
        Some(Json::Null) | None => None,
        Some(Json::Str(s)) => Some(s.clone()),
        Some(_) => return Err(Error::new("oxilean: field `error` expected string or null")),
    };
    let counts = parse_counts(value)?;
    assemble_run(value, defaults, counts, error)
}

fn assemble_run(
    value: &Json,
    defaults: &Defaults,
    counts: Option<Counts>,
    error: Option<String>,
) -> Result<CheckRun> {
    let tool = opt_str_field(value, "tool")?
        .or_else(|| defaults.tool.clone())
        .unwrap_or_else(|| String::from(DEFAULT_TOOL));
    let tool_version = match opt_str_field(value, "tool_version")? {
        Some(s) => s,
        None => match opt_str_field(value, "version")? {
            Some(s) => s,
            None => defaults
                .tool_version
                .clone()
                .unwrap_or_else(|| String::from("unknown")),
        },
    };
    let input = match opt_str_field(value, "input")? {
        Some(s) => Some(s),
        None => match opt_str_field(value, "file")? {
            Some(s) => Some(s),
            None => opt_str_field(value, "path")?,
        },
    };
    let check_name = input.clone().unwrap_or_else(|| tool.clone());
    let started_at = opt_str_field(value, "started_at")?.or_else(|| defaults.started_at.clone());
    let ended_at = opt_str_field(value, "ended_at")?.or_else(|| defaults.ended_at.clone());
    let peak_mem_bytes = opt_u64_field(value, "peak_memory_bytes")?.or(defaults.peak_mem_bytes);
    let exit_code_explicit = opt_i32_field(value, "exit_code")?.or(defaults.exit_code);
    let artifact_digest = opt_str_field(value, "input_sha256")?
        .or(opt_str_field(value, "artifact_digest")?)
        .map(|s| normalize_digest(&s));
    let mut run = CheckRun {
        check: check_name,
        tool,
        tool_version,
        started_at,
        ended_at,
        exit_code: None,
        status: Status::NotRun,
        cause: None,
        coverage: None,
        peak_mem_bytes,
        diagnostic: None,
        artifact: input,
        artifact_digest,
        timeline: Vec::new(),
        extensions: None,
    };
    if let Some(err) = error {
        run.status = Status::NoVerdict;
        run.cause = Some(Cause::BrokenInput);
        run.exit_code = Some(exit_code_explicit.unwrap_or(2));
        run.diagnostic = Some(err);
        run.validate()?;
        return Ok(run);
    }
    let counts = counts.ok_or_else(|| {
        Error::new("oxilean: report has no summary, counts, declarations or error")
    })?;
    if counts.rejected > 0 {
        run.status = Status::Reject;
        run.exit_code = Some(exit_code_explicit.unwrap_or(1));
        let mut diag = format!(
            "rejected: {} declaration(s) failed kernel recheck",
            counts.rejected
        );
        if !counts.rejected_names.is_empty() {
            diag.push_str(" (");
            for (i, name) in counts.rejected_names.iter().take(3).enumerate() {
                if i > 0 {
                    diag.push_str(", ");
                }
                diag.push_str(name);
            }
            if counts.rejected_names.len() > 3 {
                diag.push_str(", ...");
            }
            diag.push(')');
        }
        run.diagnostic = Some(diag);
    } else if counts.unsupported > 0 {
        run.status = Status::NoVerdict;
        run.cause = Some(classify_unsupported(&counts.reasons));
        run.exit_code = Some(exit_code_explicit.unwrap_or(0));
        run.diagnostic = Some(format_unsupported(&counts));
    } else {
        run.status = Status::Pass;
        run.exit_code = Some(exit_code_explicit.unwrap_or(0));
    }
    let checked = counts
        .verified
        .checked_add(counts.rejected)
        .ok_or_else(|| Error::new("oxilean: count overflow in verified+rejected"))?;
    run.coverage = Some(Coverage::new(checked, counts.total, "declarations")?);
    run.validate()?;
    Ok(run)
}

fn parse_counts(value: &Json) -> Result<Option<Counts>> {
    if let Some(summary) = value.get("summary") {
        if !matches!(summary, Json::Null) {
            let mut counts = counts_from_container(summary)?;
            cross_check_declarations(&counts, value)?;
            counts.rejected_names = collect_rejected_names(value)?;
            return Ok(Some(counts));
        }
    }
    if value.get("total").is_some()
        || value.get("verified").is_some()
        || value.get("unsupported").is_some()
        || value.get("rejected").is_some()
    {
        let mut counts = counts_from_container(value)?;
        // Top-level counts must also agree with a `declarations[]` list, or a
        // rejected declaration would be masked by the summary numbers (F3/R2).
        cross_check_declarations(&counts, value)?;
        counts.rejected_names = collect_rejected_names(value)?;
        return Ok(Some(counts));
    }
    if let Some(decls_val) = value.get("declarations") {
        let arr = decls_val
            .as_array()
            .map_err(|e| Error::new(format!("oxilean: declarations: {e}")))?;
        let mut verified = 0u64;
        let mut unsupported = 0u64;
        let mut rejected = 0u64;
        let mut reasons: Vec<(String, u64)> = Vec::new();
        let mut rejected_names: Vec<String> = Vec::new();
        for item in arr {
            let status = item
                .get("status")
                .and_then(|v| v.as_str().ok())
                .ok_or_else(|| Error::new("oxilean: declaration missing string status"))?;
            match status {
                "verified" => verified += 1,
                "unsupported" => {
                    unsupported += 1;
                    let reason = item
                        .get("reason")
                        .and_then(|v| v.as_str().ok())
                        .unwrap_or("unsupported");
                    bump_reason(&mut reasons, reason);
                }
                "rejected" => {
                    rejected += 1;
                    if let Some(name) = item.get("name").and_then(|v| v.as_str().ok()) {
                        rejected_names.push(String::from(name));
                    }
                }
                other => {
                    return Err(Error::new(format!(
                        "oxilean: unknown declaration status `{other}`"
                    )));
                }
            }
        }
        let total = verified
            .checked_add(unsupported)
            .and_then(|x| x.checked_add(rejected))
            .ok_or_else(|| Error::new("oxilean: count overflow in declarations"))?;
        return Ok(Some(Counts {
            total,
            verified,
            unsupported,
            rejected,
            reasons,
            rejected_names,
        }));
    }
    Ok(None)
}

fn counts_from_container(container: &Json) -> Result<Counts> {
    let fields = container
        .as_object()
        .map_err(|e| Error::new(format!("oxilean: counts must be an object: {e}")))?;
    // A checker summary can never be inferred from absent fields (F1): require
    // an object carrying at least one count key, not an empty `{}` / `{"totals":
    // "oops"}` that would silently become an all-zero pass.
    let has_any = fields
        .iter()
        .any(|(k, _)| k == "total" || k == "verified" || k == "unsupported" || k == "rejected");
    if !has_any {
        return Err(Error::new(
            "oxilean: report has no summary, counts, declarations or error",
        ));
    }
    let verified = opt_u64_field(container, "verified")?.unwrap_or(0);
    let unsupported = opt_u64_field(container, "unsupported")?.unwrap_or(0);
    let rejected = opt_u64_field(container, "rejected")?.unwrap_or(0);
    let computed = verified
        .checked_add(unsupported)
        .and_then(|x| x.checked_add(rejected))
        .ok_or_else(|| Error::new("oxilean: count overflow in verified+unsupported+rejected"))?;
    let total = match opt_u64_field(container, "total")? {
        Some(t) => {
            if t != computed {
                return Err(Error::new(format!(
                    "oxilean: inconsistent counts (total {t} != verified+unsupported+rejected {computed})"
                )));
            }
            t
        }
        None => computed,
    };
    let reasons = parse_reasons(container.get("unsupported_reasons"))?;
    // unsupported_reasons must reconcile with the unsupported count (F12).
    let reasons_sum: u64 = reasons
        .iter()
        .try_fold(0u64, |acc, (_, c)| acc.checked_add(*c))
        .ok_or_else(|| Error::new("oxilean: unsupported_reasons count overflow"))?;
    if unsupported > 0 && !reasons.is_empty() && reasons_sum != unsupported {
        return Err(Error::new(format!(
            "oxilean: unsupported_reasons sum ({reasons_sum}) != unsupported ({unsupported})"
        )));
    }
    if unsupported == 0 && !reasons.is_empty() {
        return Err(Error::new(
            "oxilean: unsupported_reasons present but unsupported is 0",
        ));
    }
    Ok(Counts {
        total,
        verified,
        unsupported,
        rejected,
        reasons,
        rejected_names: Vec::new(),
    })
}

/// When a `declarations[]` list is present alongside summary or top-level
/// counts, recount the statuses and require agreement, so a rejected
/// declaration can never be masked by a stale/contradictory count block (F3/R2).
fn cross_check_declarations(counts: &Counts, value: &Json) -> Result<()> {
    if value.get("declarations").is_some() {
        let (dv, du, dr) = count_declarations(value)?;
        if counts.verified != dv || counts.unsupported != du || counts.rejected != dr {
            return Err(Error::new("oxilean: counts contradict declarations[]"));
        }
    }
    Ok(())
}

/// Recount verified/unsupported/rejected statuses from a `declarations[]` array.
fn count_declarations(value: &Json) -> Result<(u64, u64, u64)> {
    let decls_val = value
        .get("declarations")
        .ok_or_else(|| Error::new("oxilean: declarations missing"))?;
    let arr = decls_val
        .as_array()
        .map_err(|e| Error::new(format!("oxilean: declarations: {e}")))?;
    let mut verified = 0u64;
    let mut unsupported = 0u64;
    let mut rejected = 0u64;
    for item in arr {
        let status = item
            .get("status")
            .and_then(|v| v.as_str().ok())
            .ok_or_else(|| Error::new("oxilean: declaration missing string status"))?;
        match status {
            "verified" => {
                verified = verified
                    .checked_add(1)
                    .ok_or_else(|| Error::new("oxilean: declaration count overflow"))?
            }
            "unsupported" => {
                unsupported = unsupported
                    .checked_add(1)
                    .ok_or_else(|| Error::new("oxilean: declaration count overflow"))?
            }
            "rejected" => {
                rejected = rejected
                    .checked_add(1)
                    .ok_or_else(|| Error::new("oxilean: declaration count overflow"))?
            }
            other => {
                return Err(Error::new(format!(
                    "oxilean: unknown declaration status `{other}`"
                )));
            }
        }
    }
    Ok((verified, unsupported, rejected))
}

fn collect_rejected_names(value: &Json) -> Result<Vec<String>> {
    let mut names = Vec::new();
    if let Some(decls_val) = value.get("declarations") {
        let arr = decls_val
            .as_array()
            .map_err(|e| Error::new(format!("oxilean: declarations: {e}")))?;
        for item in arr {
            let status = item.get("status").and_then(|v| v.as_str().ok());
            if status == Some("rejected") {
                if let Some(name) = item.get("name").and_then(|v| v.as_str().ok()) {
                    names.push(String::from(name));
                }
            }
        }
    }
    Ok(names)
}

fn parse_reasons(value: Option<&Json>) -> Result<Vec<(String, u64)>> {
    let mut out = Vec::new();
    match value {
        None | Some(Json::Null) => {}
        Some(Json::Object(fields)) => {
            for (reason, count_val) in fields {
                let count = count_val.as_u64().map_err(|e| {
                    Error::new(format!("oxilean: unsupported_reasons[{reason}]: {e}"))
                })?;
                if count == 0 {
                    return Err(Error::new(format!(
                        "oxilean: unsupported_reasons[{reason}] count must be >= 1"
                    )));
                }
                out.push((reason.clone(), count));
            }
        }
        Some(_) => {
            return Err(Error::new(
                "oxilean: field `unsupported_reasons` expected object or null",
            ));
        }
    }
    Ok(out)
}

fn bump_reason(reasons: &mut Vec<(String, u64)>, reason: &str) {
    if let Some(entry) = reasons.iter_mut().find(|(r, _)| r == reason) {
        entry.1 += 1;
    } else {
        reasons.push((String::from(reason), 1));
    }
}

fn classify_reason(reason: &str) -> Cause {
    let r = reason.to_ascii_lowercase();
    if r.contains("resource limit")
        || r.contains("fuel")
        || r.contains("timeout")
        || r.contains("deadline")
        || r.contains("budget")
        || r.contains("memory limit")
    {
        Cause::ResourceLimit
    } else {
        Cause::UnsupportedConstruct
    }
}

fn classify_unsupported(reasons: &[(String, u64)]) -> Cause {
    let mut best: Option<(&str, u64)> = None;
    for (reason, count) in reasons {
        match best {
            None => best = Some((reason.as_str(), *count)),
            Some((br, bc)) => {
                if *count > bc || (*count == bc && reason.as_str() < br) {
                    best = Some((reason.as_str(), *count));
                }
            }
        }
    }
    match best {
        Some((reason, _)) => classify_reason(reason),
        None => Cause::UnsupportedConstruct,
    }
}

fn format_unsupported(counts: &Counts) -> String {
    let mut out = format!(
        "unsupported: {} declaration(s) declined",
        counts.unsupported
    );
    if !counts.reasons.is_empty() {
        out.push_str(" (");
        for (i, (reason, count)) in counts.reasons.iter().enumerate() {
            if i > 0 {
                out.push_str("; ");
            }
            out.push_str(&format!("{reason}: {count}"));
        }
        out.push(')');
    }
    out
}

fn normalize_digest(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("sha256:") {
        lower
    } else if lower.len() == 64 && lower.bytes().all(|b| b.is_ascii_hexdigit()) {
        format!("sha256:{lower}")
    } else {
        String::from(s)
    }
}

fn opt_str_field(value: &Json, key: &str) -> Result<Option<String>> {
    match value.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Str(s)) => Ok(Some(s.clone())),
        Some(_) => Err(Error::new(format!(
            "oxilean: field `{key}` expected string or null"
        ))),
    }
}

fn opt_u64_field(value: &Json, key: &str) -> Result<Option<u64>> {
    match value.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .map_err(|e| Error::new(format!("oxilean: field `{key}`: {e}"))),
    }
}

fn opt_i32_field(value: &Json, key: &str) -> Result<Option<i32>> {
    match value.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(v) => {
            let n = v
                .as_i64()
                .map_err(|e| Error::new(format!("oxilean: field `{key}`: {e}")))?;
            i32::try_from(n)
                .map(Some)
                .map_err(|_| Error::new(format!("oxilean: field `{key}` out of i32 range")))
        }
    }
}
