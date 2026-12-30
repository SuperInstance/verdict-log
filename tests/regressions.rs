//! Regression tests for the Stage-3 verdict-log fix batch (F1–F14, VL-1..VL-5,
//! broken-pipe, and the coverage-unit fold-in). Each test encodes the
//! before/after behavior of a confirmed review finding.

use verdict_log::{
    Aggregate, CheckRun, Coverage, CoverageTotal, Json, Ratio, StatusCounts, lint_claim, oxilean,
    ratio_percent_tenths,
};

// ---------------------------------------------------------------------------
// VL-1: StatusCounts::total() overflow / unbounded u64 counts
// ---------------------------------------------------------------------------

#[test]
fn status_counts_total_saturates_and_parse_rejects_overflow() {
    let c = StatusCounts {
        pass: u64::MAX,
        reject: 1,
        no_verdict: 0,
        pending: 0,
        not_run: 0,
    };
    // Saturating, never panics or wraps.
    assert_eq!(c.total(), u64::MAX);

    let j = Json::parse(
        r#"{"pass":18446744073709551615,"reject":1,"no_verdict":0,"pending":0,"not_run":0}"#,
    )
    .unwrap();
    assert!(StatusCounts::from_json_value(&j).is_err());
}

// ---------------------------------------------------------------------------
// VL-2: ratio_percent_tenths overflow / CoverageTotal validation
// ---------------------------------------------------------------------------

#[test]
fn ratio_percent_tenths_rejects_checked_gt_total() {
    assert_eq!(ratio_percent_tenths(u64::MAX, 1), None);
    assert_eq!(ratio_percent_tenths(2, 1), None);
    assert_eq!(ratio_percent_tenths(0, 0), None);
    assert_eq!(ratio_percent_tenths(1_598_150, 2_314_919), Some(690));
    assert_eq!(ratio_percent_tenths(3, 3), Some(1000));
}

#[test]
fn coverage_total_rejects_checked_gt_total_and_zero_runs() {
    let j = Json::parse(
        r#"{"unit":"u","checked":2,"total":1,"runs":1,"percent_tenths":2000,"percent":"200.0%"}"#,
    )
    .unwrap();
    assert!(CoverageTotal::from_json_value(&j).is_err());

    let j = Json::parse(
        r#"{"unit":"u","checked":0,"total":1,"runs":0,"percent_tenths":0,"percent":"0.0%"}"#,
    )
    .unwrap();
    assert!(CoverageTotal::from_json_value(&j).is_err());
}

// ---------------------------------------------------------------------------
// VL-3: Aggregate::from_json_value consistency
// ---------------------------------------------------------------------------

#[test]
fn aggregate_rejects_inconsistent_blocks() {
    let j = Json::parse(
        r#"{"outcome":"passed","counts":{"pass":0,"reject":1,"no_verdict":0,"pending":0,"not_run":0},"no_verdict_causes":[],"rejected":false,"empty":false,"coverage":[]}"#,
    )
    .unwrap();
    assert!(Aggregate::from_json_value(&j).is_err());

    // Duplicate / unsorted causes.
    let j = Json::parse(
        r#"{"outcome":"incomplete","counts":{"pass":0,"reject":0,"no_verdict":2,"pending":0,"not_run":0},"no_verdict_causes":[{"cause":"capacity","count":2},{"cause":"capacity","count":1}],"rejected":false,"empty":false,"coverage":[]}"#,
    )
    .unwrap();
    assert!(Aggregate::from_json_value(&j).is_err());
}

// ---------------------------------------------------------------------------
// VL-4 / F5: strict RFC3339 timestamp validation
// ---------------------------------------------------------------------------

fn run_with_started_at(ts: &str) -> CheckRun {
    CheckRun::from_json_str(&format!(
        r#"{{"check":"c","tool":"t","tool_version":"v1","started_at":"{ts}","ended_at":null,"exit_code":0,"status":"pass","cause":null,"coverage":null,"peak_mem_bytes":null,"diagnostic":null,"artifact":null,"artifact_digest":null,"timeline":[]}}"#
    ))
    .unwrap()
}

#[test]
fn timestamp_validator_rejects_malformed() {
    for bad in [
        "2026-02-31T23:59:59+99:99garbage",
        "2026-01-01T00:00:00.",
        "2026-02-31T19:29:00Z",
        "2026-02-29T19:29:00Z", // 2026 is not a leap year
        "2026-12-29T19:29:00Zgarbage",
        "2026-12-29T19:29:00.bogus",
        "2026-12-29T19:29:00+99:99",
        "2026-12-29T19:29:60Z",
        "2026-12-29T24:00:00Z",
    ] {
        let s = format!(
            r#"{{"check":"c","tool":"t","tool_version":"v1","started_at":"{bad}","ended_at":null,"exit_code":0,"status":"pass","cause":null,"coverage":null,"peak_mem_bytes":null,"diagnostic":null,"artifact":null,"artifact_digest":null,"timeline":[]}}"#
        );
        assert!(
            CheckRun::from_json_str(&s).is_err(),
            "timestamp should be rejected: {bad}"
        );
    }
}

#[test]
fn timestamp_validator_accepts_valid() {
    for good in [
        "2026-12-28T19:22:00Z",
        "2024-02-29T00:00:00Z", // 2024 is a leap year
        "2026-12-28T19:22:00.123456789Z",
        "2026-12-28T19:22:00+01:30",
        "2026-12-28t19:22:00z",
    ] {
        assert!(run_with_started_at(good).validate().is_ok(), "ts: {good}");
    }
}

// ---------------------------------------------------------------------------
// VL-5 / F6: required keys alignment
// ---------------------------------------------------------------------------

#[test]
fn check_run_requires_all_14_keys_and_rejects_null_timeline() {
    let full = r#"{"check":"x","tool":"t","tool_version":"1","started_at":null,"ended_at":null,"exit_code":null,"status":"pass","cause":null,"coverage":null,"peak_mem_bytes":null,"diagnostic":null,"artifact":null,"artifact_digest":null,"timeline":[]}"#;
    assert!(CheckRun::from_json_str(full).is_ok());
    assert!(CheckRun::from_json_str(&full.replacen("\"ended_at\":null,", "", 1)).is_err());
    assert!(
        CheckRun::from_json_str(&full.replacen("\"timeline\":[]", "\"timeline\":null", 1)).is_err()
    );
}

// ---------------------------------------------------------------------------
// F1: OxiLean empty/malformed summary must not become a pass
// ---------------------------------------------------------------------------

#[test]
fn oxilean_empty_and_malformed_summaries_error() {
    assert!(oxilean::from_summary("{}").is_err());
    assert!(oxilean::from_summary(r#"{"totals":"oops"}"#).is_err());
    assert!(oxilean::from_summary(r#"{"files":[],"totals":{}}"#).is_err());
    assert!(oxilean::parse(r#"{"summary":{}}"#).is_err());
}

// ---------------------------------------------------------------------------
// F2: summary totals / top-level error with files[]
// ---------------------------------------------------------------------------

#[test]
fn oxilean_summary_files_totals_and_error_are_enforced() {
    let mismatch = r#"{"files":[{"input":"a.ndjson","total":1,"verified":1,"unsupported":0,"rejected":0}],"totals":{"total":2,"verified":2,"unsupported":0,"rejected":0}}"#;
    assert!(oxilean::from_summary(mismatch).is_err());

    let error = r#"{"files":[{"input":"a.ndjson","total":1,"verified":1,"unsupported":0,"rejected":0}],"error":"boom"}"#;
    assert!(oxilean::from_summary(error).is_err());
}

// ---------------------------------------------------------------------------
// F3: summary counts vs declarations[]
// ---------------------------------------------------------------------------

#[test]
fn oxilean_summary_contradicting_declarations_errors() {
    let j = r#"{"summary":{"total":2,"verified":2,"unsupported":0,"rejected":0},"declarations":[{"name":"T.a","status":"verified"},{"name":"T.bad","status":"rejected"}]}"#;
    assert!(oxilean::from_file_report(j).is_err());
}

// ---------------------------------------------------------------------------
// F12: unsupported_reasons reconciliation
// ---------------------------------------------------------------------------

#[test]
fn oxilean_unsupported_reasons_reconcile() {
    let zero = r#"{"summary":{"total":1,"verified":0,"unsupported":1,"rejected":0,"unsupported_reasons":{"fuel":0}}}"#;
    assert!(oxilean::from_file_report(zero).is_err());

    let mismatch = r#"{"summary":{"total":2,"verified":0,"unsupported":2,"rejected":0,"unsupported_reasons":{"fuel":1}}}"#;
    assert!(oxilean::from_file_report(mismatch).is_err());
}

// ---------------------------------------------------------------------------
// F13: oxilean::parse("[]") rejects empty input
// ---------------------------------------------------------------------------

#[test]
fn oxilean_parse_empty_array_errors() {
    assert!(oxilean::parse("[]").is_err());
}

// ---------------------------------------------------------------------------
// R2: top-level counts must also cross-check declarations[]
// ---------------------------------------------------------------------------

#[test]
fn oxilean_top_level_counts_contradict_declarations_errors() {
    let j = r#"{"total":2,"verified":2,"unsupported":0,"rejected":0,"declarations":[{"name":"T.a","status":"verified"},{"name":"T.bad","status":"rejected"}]}"#;
    assert!(oxilean::from_file_report(j).is_err());

    // Consistent top-level counts + declarations still parse (as a Reject run).
    let ok = r#"{"total":2,"verified":1,"unsupported":0,"rejected":1,"declarations":[{"name":"T.a","status":"verified"},{"name":"T.bad","status":"rejected"}]}"#;
    let run = oxilean::from_file_report(ok).unwrap();
    assert_eq!(run.status, verdict_log::Status::Reject);
}

// ---------------------------------------------------------------------------
// F10: whitespace-only unit rejected
// ---------------------------------------------------------------------------

#[test]
fn whitespace_only_unit_rejected() {
    assert!(Coverage::new(1, 2, "   ").is_err());
    assert!(Coverage::new(1, 2, "").is_err());
    assert!(Coverage::new(1, 2, "\t").is_err());
}

// ---------------------------------------------------------------------------
// F11 / fold-in: exact Ratio arithmetic, no lossy rounding
// ---------------------------------------------------------------------------

#[test]
fn exact_ratio_distinguishes_near_one() {
    let cov = Coverage::new(u64::MAX - 1, u64::MAX, "declarations").unwrap();
    let exact = cov.exact_ratio().unwrap();
    assert_ne!(exact, Ratio::new(1, 1).unwrap());
    assert_eq!(cov.percent_fixed(3).as_deref(), Some("100.000%"));

    let r = Ratio::new(1_598_150, 2_314_919).unwrap();
    assert_eq!(r.percent().unwrap(), "69.037%");
    assert_eq!(r.percent_tenths().unwrap(), 690);
    assert_eq!(r.fraction(), (1_598_150, 2_314_919));
}

// ---------------------------------------------------------------------------
// lint_claim smoke
// ---------------------------------------------------------------------------

#[test]
fn lint_claim_flags_missing_metadata() {
    let issues = lint_claim("69% of 2,314,919 declarations checked");
    assert!(!issues.is_empty());
    assert!(issues.iter().any(|i| i.kind.as_str() == "missing_label"));
}

// ---------------------------------------------------------------------------
// F7: aggregate coverage sum must not silently saturate
// ---------------------------------------------------------------------------

#[test]
fn aggregate_rejects_unrepresentable_coverage_sum() {
    use verdict_log::{Status, aggregate};
    let run = |checked: u64, total: u64| CheckRun {
        check: String::from("c"),
        tool: String::from("t"),
        tool_version: String::from("v1"),
        status: Status::Pass,
        coverage: Some(Coverage::new(checked, total, "declarations").unwrap()),
        ..Default::default()
    };
    // checked sums to u64::MAX (fits) but total sums to 2*u64::MAX (does not).
    // The true ratio is 50.0%, which cannot be represented in the u64 wire
    // fields, so aggregation must error rather than report 100.0%.
    let runs = vec![run(u64::MAX, u64::MAX), run(0, u64::MAX)];
    assert!(aggregate(&runs).is_err());
}

// ---------------------------------------------------------------------------
// R1: no reachable silent saturation through Document / RunReport
// ---------------------------------------------------------------------------

#[test]
fn document_and_report_reject_unrepresentable_runs() {
    use verdict_log::{Document, RunReport, Status, aggregate, parse_document};
    let run = |checked: u64, total: u64| CheckRun {
        check: String::from("c"),
        tool: String::from("t"),
        tool_version: String::from("v1"),
        status: Status::Pass,
        coverage: Some(Coverage::new(checked, total, "declarations").unwrap()),
        ..Default::default()
    };
    let runs = vec![run(u64::MAX, u64::MAX), run(0, u64::MAX)];

    // Direct aggregate + report construction already reject.
    assert!(aggregate(&runs).is_err());
    assert!(RunReport::new(runs.clone()).is_err());

    // A directly-constructed Document::Runs must not silently saturate.
    let doc = Document::Runs(runs.clone());
    assert!(doc.aggregate().is_err());

    // parse_document rejects unrepresentable JSONL at parse time, so
    // `validate` exits non-zero instead of printing "ok".
    let jsonl = format!(
        "{}\n{}\n",
        run(u64::MAX, u64::MAX).to_json(),
        run(0, u64::MAX).to_json()
    );
    assert!(parse_document(&jsonl).is_err());
}

// ---------------------------------------------------------------------------
// R3: schema timestamp pattern tightened (structural contract check)
// ---------------------------------------------------------------------------

#[test]
fn schema_timestamp_pattern_tightens_ranges() {
    let schema_text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/schema/verdict-log.run.v1.schema.json"
    ))
    .unwrap();
    let schema = Json::parse(&schema_text).unwrap();
    let defs = schema.get("$defs").unwrap();
    let ts = defs.get("timestamp").unwrap();
    let pattern = ts.get("pattern").unwrap().as_str().unwrap();
    // Field ranges are tightened (parser and schema now agree on out-of-range
    // month/day/hour/minute/second/offset).
    assert!(pattern.contains("0[1-9]|1[0-2]"), "month range: {pattern}");
    assert!(
        pattern.contains("0[1-9]|[12][0-9]|3[01]"),
        "day range: {pattern}"
    );
    assert!(pattern.contains("2[0-3]"), "hour range: {pattern}");
    assert!(
        pattern.contains("[0-5][0-9]"),
        "minute/second range: {pattern}"
    );
    assert!(
        pattern.contains("([01][0-9]|2[0-3]):[0-5][0-9]"),
        "offset range: {pattern}"
    );
}
