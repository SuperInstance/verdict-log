//! Aggregation rule and coverage accounting.
//!
//! Rule: **Rejected** if any run has status `reject`; else **Incomplete** if
//! any run is `pending`, `no_verdict` or `not_run` (or the run list is
//! empty — the guarded empty case); else **Passed** (every run is `pass`).
//!
//! A declined / no-verdict run never contributes `reject`. `BrokenInput` is a
//! non-verdict cause and is therefore orthogonal to `Reject`: it produces
//! `Incomplete`, never `Rejected`, unless an actual `reject` also exists.

use crate::error::{Error, Result};
use crate::json::{Json, Num};
use crate::model::{
    Cause, CheckRun, Status, allowed_keys, percent_string_from_tenths, ratio_percent_tenths,
    req_str, req_u64,
};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::str::FromStr;

/// Merged outcome of a set of verification runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Every run passed (and there was at least one run).
    Passed,
    /// At least one run rejected the artifact. Dominates everything else.
    Rejected,
    /// No run rejected, but at least one run is incomplete (pending,
    /// no_verdict, not_run) or the run list is empty.
    Incomplete,
}

impl Outcome {
    /// Canonical schema string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Outcome::Passed => "passed",
            Outcome::Rejected => "rejected",
            Outcome::Incomplete => "incomplete",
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

impl FromStr for Outcome {
    type Err = Error;

    /// Parse a canonical schema string.
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "passed" => Ok(Outcome::Passed),
            "rejected" => Ok(Outcome::Rejected),
            "incomplete" => Ok(Outcome::Incomplete),
            other => Err(Error::new(format!("invalid outcome `{other}`"))),
        }
    }
}

/// Per-status run counts.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct StatusCounts {
    /// Runs with status `pass`.
    pub pass: u64,
    /// Runs with status `reject`.
    pub reject: u64,
    /// Runs with status `no_verdict`.
    pub no_verdict: u64,
    /// Runs with status `pending`.
    pub pending: u64,
    /// Runs with status `not_run`.
    pub not_run: u64,
}

impl StatusCounts {
    fn add(&mut self, status: Status) {
        match status {
            Status::Pass => self.pass += 1,
            Status::Reject => self.reject += 1,
            Status::NoVerdict => self.no_verdict += 1,
            Status::Pending => self.pending += 1,
            Status::NotRun => self.not_run += 1,
        }
    }

    /// Count for a specific status.
    pub fn get(&self, status: Status) -> u64 {
        match status {
            Status::Pass => self.pass,
            Status::Reject => self.reject,
            Status::NoVerdict => self.no_verdict,
            Status::Pending => self.pending,
            Status::NotRun => self.not_run,
        }
    }

    /// Total number of runs counted.
    ///
    /// Computed with saturating addition so untrusted counts can never panic
    /// (debug) or wrap (release).
    pub fn total(&self) -> u64 {
        self.pass
            .saturating_add(self.reject)
            .saturating_add(self.no_verdict)
            .saturating_add(self.pending)
            .saturating_add(self.not_run)
    }

    /// Canonical JSON object: pass, reject, no_verdict, pending, not_run.
    pub fn to_json_value(&self) -> Json {
        Json::obj(vec![
            ("pass", Json::Num(Num::UInt(self.pass))),
            ("reject", Json::Num(Num::UInt(self.reject))),
            ("no_verdict", Json::Num(Num::UInt(self.no_verdict))),
            ("pending", Json::Num(Num::UInt(self.pending))),
            ("not_run", Json::Num(Num::UInt(self.not_run))),
        ])
    }

    /// Strict parse.
    pub fn from_json_value(value: &Json) -> Result<Self> {
        let fields = value
            .as_object()
            .map_err(|e| Error::new(format!("aggregate.counts: {e}")))?;
        allowed_keys(
            fields,
            &["pass", "reject", "no_verdict", "pending", "not_run"],
            "aggregate.counts",
        )?;
        let counts = StatusCounts {
            pass: req_u64(value, "aggregate.counts", "pass")?,
            reject: req_u64(value, "aggregate.counts", "reject")?,
            no_verdict: req_u64(value, "aggregate.counts", "no_verdict")?,
            pending: req_u64(value, "aggregate.counts", "pending")?,
            not_run: req_u64(value, "aggregate.counts", "not_run")?,
        };
        if counts
            .pass
            .checked_add(counts.reject)
            .and_then(|x| x.checked_add(counts.no_verdict))
            .and_then(|x| x.checked_add(counts.pending))
            .and_then(|x| x.checked_add(counts.not_run))
            .is_none()
        {
            return Err(Error::new("aggregate.counts: counts sum exceeds u64::MAX"));
        }
        Ok(counts)
    }
}

/// Summed coverage for one unit across runs.
///
/// Caveat: this is a plain sum over runs that reported coverage for the same
/// unit. If two checkers report coverage of the *same* prefix, the sum counts
/// it twice; the ratio is unaffected when the shares are equal, and the
/// `runs` field records how many runs were summed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageTotal {
    /// Unit name, e.g. `"declarations"`.
    pub unit: String,
    /// Sum of `checked` over runs that reported coverage for this unit.
    pub checked: u64,
    /// Sum of `total` over those runs.
    pub total: u64,
    /// Number of runs summed.
    pub runs: u64,
}

impl CoverageTotal {
    /// Percentage rounded to tenths of a percent.
    pub fn percent_tenths(&self) -> Option<u64> {
        ratio_percent_tenths(self.checked, self.total)
    }

    /// Percentage string such as `"69.0%"`.
    pub fn percent_string(&self) -> Option<String> {
        self.percent_tenths().map(percent_string_from_tenths)
    }

    /// Canonical JSON object.
    pub fn to_json_value(&self) -> Json {
        let tenths = self.percent_tenths();
        let percent = tenths.map(percent_string_from_tenths);
        Json::obj(vec![
            ("unit", Json::Str(self.unit.clone())),
            ("checked", Json::Num(Num::UInt(self.checked))),
            ("total", Json::Num(Num::UInt(self.total))),
            ("runs", Json::Num(Num::UInt(self.runs))),
            (
                "percent_tenths",
                match tenths {
                    Some(t) => Json::Num(Num::UInt(t)),
                    None => Json::Null,
                },
            ),
            (
                "percent",
                match percent {
                    Some(p) => Json::Str(p),
                    None => Json::Null,
                },
            ),
        ])
    }

    /// Validate the coverage-total fields.
    pub fn validate(&self) -> Result<()> {
        if self.unit.trim().is_empty() {
            return Err(Error::new(
                "aggregate.coverage: unit must not be empty or whitespace-only",
            ));
        }
        if self.runs == 0 {
            return Err(Error::new(format!(
                "aggregate.coverage: runs must be >= 1 for unit `{}`",
                self.unit
            )));
        }
        if self.checked > self.total {
            return Err(Error::new(format!(
                "aggregate.coverage: checked ({}) exceeds total ({}) for unit `{}`",
                self.checked, self.total, self.unit
            )));
        }
        Ok(())
    }

    /// Strict parse.
    pub fn from_json_value(value: &Json) -> Result<Self> {
        let fields = value
            .as_object()
            .map_err(|e| Error::new(format!("aggregate.coverage entry: {e}")))?;
        allowed_keys(
            fields,
            &[
                "unit",
                "checked",
                "total",
                "runs",
                "percent_tenths",
                "percent",
            ],
            "aggregate.coverage entry",
        )?;
        let unit = req_str(value, "aggregate.coverage entry", "unit")?;
        let checked = req_u64(value, "aggregate.coverage entry", "checked")?;
        let total = req_u64(value, "aggregate.coverage entry", "total")?;
        let runs = req_u64(value, "aggregate.coverage entry", "runs")?;
        let tenths = match value.get("percent_tenths") {
            Some(Json::Null) => None,
            Some(v) => Some(
                v.as_u64()
                    .map_err(|e| Error::new(format!("aggregate.coverage: percent_tenths: {e}")))?,
            ),
            None => {
                return Err(Error::new(
                    "aggregate.coverage entry: missing required field `percent_tenths`",
                ));
            }
        };
        let percent = match value.get("percent") {
            Some(Json::Null) => None,
            Some(Json::Str(s)) => Some(s.clone()),
            Some(_) => {
                return Err(Error::new(
                    "aggregate.coverage: field `percent` expected string or null",
                ));
            }
            None => {
                return Err(Error::new(
                    "aggregate.coverage entry: missing required field `percent`",
                ));
            }
        };
        let parsed = CoverageTotal {
            unit,
            checked,
            total,
            runs,
        };
        parsed.validate()?;
        let expected_tenths = parsed.percent_tenths();
        let expected_percent = expected_tenths.map(percent_string_from_tenths);
        if tenths != expected_tenths || percent != expected_percent {
            return Err(Error::new(format!(
                "aggregate.coverage: derived percent fields inconsistent for unit `{}`",
                parsed.unit
            )));
        }
        Ok(parsed)
    }
}

/// Merged summary of a list of runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aggregate {
    /// Merged outcome.
    pub outcome: Outcome,
    /// Per-status counts.
    pub counts: StatusCounts,
    /// Non-verdict cause counts (for runs carrying a cause), in taxonomy order.
    pub no_verdict_causes: Vec<(Cause, u64)>,
    /// `true` iff at least one run has status `reject`.
    pub rejected: bool,
    /// `true` iff the input run list was empty.
    pub empty: bool,
    /// Summed coverage per unit, sorted by unit name.
    pub coverage: Vec<CoverageTotal>,
}

impl Aggregate {
    /// Canonical JSON object:
    /// `outcome, counts, no_verdict_causes, rejected, empty, coverage`.
    pub fn to_json_value(&self) -> Json {
        Json::obj(vec![
            ("outcome", Json::Str(String::from(self.outcome.as_str()))),
            ("counts", self.counts.to_json_value()),
            (
                "no_verdict_causes",
                Json::Array(
                    self.no_verdict_causes
                        .iter()
                        .map(|(cause, count)| {
                            Json::obj(vec![
                                ("cause", Json::Str(String::from(cause.as_str()))),
                                ("count", Json::Num(Num::UInt(*count))),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("rejected", Json::Bool(self.rejected)),
            ("empty", Json::Bool(self.empty)),
            (
                "coverage",
                Json::Array(self.coverage.iter().map(|c| c.to_json_value()).collect()),
            ),
        ])
    }

    /// Strict parse (used to verify report aggregate blocks against checks).
    pub fn from_json_value(value: &Json) -> Result<Self> {
        let fields = value
            .as_object()
            .map_err(|e| Error::new(format!("aggregate: {e}")))?;
        allowed_keys(
            fields,
            &[
                "outcome",
                "counts",
                "no_verdict_causes",
                "rejected",
                "empty",
                "coverage",
            ],
            "aggregate",
        )?;
        let outcome = Outcome::from_str(&req_str(value, "aggregate", "outcome")?)?;
        let counts = StatusCounts::from_json_value(
            value
                .get("counts")
                .ok_or_else(|| Error::new("aggregate: missing field `counts`"))?,
        )?;
        let causes_value = value
            .get("no_verdict_causes")
            .ok_or_else(|| Error::new("aggregate: missing field `no_verdict_causes`"))?
            .as_array()
            .map_err(|e| Error::new(format!("aggregate.no_verdict_causes: {e}")))?;
        let mut no_verdict_causes = Vec::with_capacity(causes_value.len());
        for item in causes_value {
            let item_fields = item
                .as_object()
                .map_err(|e| Error::new(format!("aggregate.no_verdict_causes entry: {e}")))?;
            allowed_keys(
                item_fields,
                &["cause", "count"],
                "aggregate.no_verdict_causes entry",
            )?;
            let cause = Cause::from_str(&req_str(
                item,
                "aggregate.no_verdict_causes entry",
                "cause",
            )?)?;
            let count = req_u64(item, "aggregate.no_verdict_causes entry", "count")?;
            no_verdict_causes.push((cause, count));
        }
        let rejected = req_bool(value, "aggregate", "rejected")?;
        let empty = req_bool(value, "aggregate", "empty")?;
        let coverage_value = value
            .get("coverage")
            .ok_or_else(|| Error::new("aggregate: missing field `coverage`"))?
            .as_array()
            .map_err(|e| Error::new(format!("aggregate.coverage: {e}")))?;
        let mut coverage = Vec::with_capacity(coverage_value.len());
        for item in coverage_value {
            coverage.push(CoverageTotal::from_json_value(item)?);
        }
        let parsed = Aggregate {
            outcome,
            counts,
            no_verdict_causes,
            rejected,
            empty,
            coverage,
        };
        parsed.validate()?;
        Ok(parsed)
    }

    /// Cross-field consistency of a parsed aggregate block.
    ///
    /// Mirrors the invariants produced by [`aggregate`] so a hand-written or
    /// tampered aggregate (outcome/counts/rejected/empty mismatches, unsorted or
    /// duplicated causes, unsorted or duplicated coverage rows) is rejected.
    pub fn validate(&self) -> Result<()> {
        let rejected = self.counts.reject > 0;
        if self.rejected != rejected {
            return Err(Error::new(format!(
                "aggregate: rejected flag ({}) does not match reject count ({})",
                self.rejected, self.counts.reject
            )));
        }
        let expected_outcome = if rejected {
            Outcome::Rejected
        } else if self.counts.pending > 0
            || self.counts.no_verdict > 0
            || self.counts.not_run > 0
            || self.empty
        {
            Outcome::Incomplete
        } else {
            Outcome::Passed
        };
        if self.outcome != expected_outcome {
            return Err(Error::new(format!(
                "aggregate: outcome `{}` inconsistent with counts/empty (expected `{}`)",
                self.outcome.as_str(),
                expected_outcome.as_str()
            )));
        }
        if self.outcome == Outcome::Passed && self.counts.pass == 0 {
            return Err(Error::new(
                "aggregate: outcome `passed` requires at least one pass run",
            ));
        }
        let mut prev: Option<usize> = None;
        for (cause, count) in &self.no_verdict_causes {
            if *count == 0 {
                return Err(Error::new(
                    "aggregate.no_verdict_causes: count must be >= 1",
                ));
            }
            if let Some(p) = prev {
                if cause.index() <= p {
                    return Err(Error::new(
                        "aggregate.no_verdict_causes: causes must be unique and in taxonomy order",
                    ));
                }
            }
            prev = Some(cause.index());
        }
        let mut prev_unit: Option<&str> = None;
        for cov in &self.coverage {
            cov.validate()?;
            if let Some(p) = prev_unit {
                if cov.unit.as_str() <= p {
                    return Err(Error::new(
                        "aggregate.coverage: rows must be sorted by unit and have unique units",
                    ));
                }
            }
            prev_unit = Some(cov.unit.as_str());
        }
        Ok(())
    }
}

fn req_bool(value: &Json, what: &str, key: &str) -> Result<bool> {
    match value.get(key) {
        Some(v) => v
            .as_bool()
            .map_err(|e| Error::new(format!("{what}: field `{key}`: {e}"))),
        None => Err(Error::new(format!(
            "{what}: missing required field `{key}`"
        ))),
    }
}

/// Aggregate a slice of validated check runs.
///
/// Rule:
/// 1. if any run is `reject` -> `Outcome::Rejected` (dominates everything);
/// 2. else if any run is `pending`, `no_verdict` or `not_run` -> `Outcome::Incomplete`;
/// 3. else if the list is empty -> `Outcome::Incomplete` (`empty: true`; a vacuous
///    `Passed` is never reported for zero checks);
/// 4. else -> `Outcome::Passed`.
///
/// Coverage sums are accumulated in `u128`; if a unit's summed `checked` or
/// `total` would exceed `u64::MAX` (unrepresentable in the wire schema) this
/// returns an error rather than silently saturating the ratio (F7).
pub fn aggregate(runs: &[CheckRun]) -> Result<Aggregate> {
    aggregate_impl(runs)
}

fn aggregate_impl(runs: &[CheckRun]) -> Result<Aggregate> {
    let mut counts = StatusCounts::default();
    let mut cause_counts = [0u64; 7];
    let mut coverage_map: BTreeMap<String, (u128, u128, u64)> = BTreeMap::new();
    for run in runs {
        counts.add(run.status);
        if let Some(cause) = run.cause {
            cause_counts[cause.index()] += 1;
        }
        if let Some(cov) = &run.coverage {
            let entry = coverage_map.entry(cov.unit.clone()).or_insert((0, 0, 0));
            entry.0 += cov.checked as u128;
            entry.1 += cov.total as u128;
            entry.2 += 1;
        }
    }
    let no_verdict_causes: Vec<(Cause, u64)> = Cause::ALL
        .iter()
        .enumerate()
        .filter(|(i, _)| cause_counts[*i] > 0)
        .map(|(i, cause)| (*cause, cause_counts[i]))
        .collect();
    let rejected = counts.reject > 0;
    let empty = runs.is_empty();
    let outcome = if rejected {
        Outcome::Rejected
    } else if counts.pending > 0 || counts.no_verdict > 0 || counts.not_run > 0 || empty {
        Outcome::Incomplete
    } else {
        Outcome::Passed
    };
    let mut coverage = Vec::with_capacity(coverage_map.len());
    for (unit, (checked, total, runs)) in coverage_map {
        let checked = u64::try_from(checked).map_err(|_| {
            Error::new(format!(
                "aggregate: coverage checked sum exceeds u64::MAX for unit `{unit}`"
            ))
        })?;
        let total = u64::try_from(total).map_err(|_| {
            Error::new(format!(
                "aggregate: coverage total sum exceeds u64::MAX for unit `{unit}`"
            ))
        })?;
        coverage.push(CoverageTotal {
            unit,
            checked,
            total,
            runs,
        });
    }
    Ok(Aggregate {
        outcome,
        counts,
        no_verdict_causes,
        rejected,
        empty,
        coverage,
    })
}
