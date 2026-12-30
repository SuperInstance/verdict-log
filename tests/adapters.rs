mod common;
use common::fixture;
use verdict_log::{Cause, Json, Outcome, Status, aggregate, oxilean};

#[test]
fn oxilean_pass_file_report() {
    let run = oxilean::from_file_report(&fixture("oxilean-filereport-rh.json")).unwrap();
    assert_eq!(run.check, "compact-solution.ndjson");
    assert_eq!(run.tool, "oxilean-verify");
    assert_eq!(run.tool_version, "0.1.7");
    assert_eq!(run.status, Status::Pass);
    assert_eq!(run.exit_code, Some(0));
    assert_eq!(run.cause, None);
    assert_eq!(run.peak_mem_bytes, Some(14173392077));
    let cov = run.coverage.as_ref().unwrap();
    assert_eq!(
        (cov.checked, cov.total, cov.unit.as_str()),
        (204583, 204583, "declarations")
    );
    assert_eq!(cov.percent_string().as_deref(), Some("100.0%"));
}

#[test]
fn oxilean_unsupported_maps_to_construct_cause() {
    let run = oxilean::from_file_report(&fixture("oxilean-filereport-mathlib-slice.json")).unwrap();
    assert_eq!(run.status, Status::NoVerdict);
    assert_eq!(run.cause, Some(Cause::UnsupportedConstruct));
    assert_eq!(run.exit_code, Some(0));
    let cov = run.coverage.as_ref().unwrap();
    assert_eq!((cov.checked, cov.total), (27523, 28832));
    assert_eq!(cov.percent_string().as_deref(), Some("95.5%"));
    let diag = run.diagnostic.unwrap();
    assert!(diag.contains("nested inductives: 4"), "got: {diag}");
    assert!(diag.contains("depends on unsupported: 1305"), "got: {diag}");
}

#[test]
fn oxilean_resource_limit_bucket_distinguished() {
    let run = oxilean::from_file_report(&fixture("oxilean-filereport-fuel-limit.json")).unwrap();
    assert_eq!(run.status, Status::NoVerdict);
    assert_eq!(run.cause, Some(Cause::ResourceLimit));
    let cov = run.coverage.as_ref().unwrap();
    assert_eq!((cov.checked, cov.total), (992, 1000));
    assert!(run.diagnostic.unwrap().contains("resource limit: 8"));
}

#[test]
fn oxilean_rejected_is_the_alarm() {
    let run = oxilean::from_file_report(&fixture("oxilean-filereport-rejected.json")).unwrap();
    assert_eq!(run.status, Status::Reject);
    assert_eq!(run.cause, None);
    assert_eq!(run.exit_code, Some(1));
    assert!(run.diagnostic.unwrap().contains("T.bad"));
    let cov = run.coverage.as_ref().unwrap();
    assert_eq!((cov.checked, cov.total), (3, 3));
}

#[test]
fn oxilean_broken_input_is_not_reject() {
    let run = oxilean::from_file_report(&fixture("oxilean-filereport-broken.json")).unwrap();
    assert_eq!(run.status, Status::NoVerdict);
    assert_eq!(run.cause, Some(Cause::BrokenInput));
    assert_ne!(run.status, Status::Reject);
    assert_eq!(run.exit_code, Some(2));
    assert_eq!(run.coverage, None);
    assert!(run.diagnostic.unwrap().contains("premature end"));
}

#[test]
fn oxilean_summary_expands_files() {
    let runs = oxilean::from_summary(&fixture("oxilean-summary.json")).unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].check, "slice-a.ndjson");
    assert_eq!(runs[0].status, Status::Pass);
    assert_eq!(runs[0].started_at.as_deref(), Some("2026-12-29T12:00:00Z"));
    assert_eq!(runs[1].check, "slice-b.ndjson");
    assert_eq!(runs[1].status, Status::NoVerdict);
    assert_eq!(runs[1].cause, Some(Cause::UnsupportedConstruct));
    assert_eq!(runs[1].peak_mem_bytes, Some(2_000_000_000));
    let agg = aggregate(&runs).unwrap();
    assert_eq!(agg.outcome, Outcome::Incomplete);
    assert_eq!(agg.counts.pass, 1);
    assert_eq!(agg.counts.no_verdict, 1);
    assert_eq!(agg.coverage.len(), 1);
    assert_eq!(agg.coverage[0].checked, 2990);
    assert_eq!(agg.coverage[0].total, 3000);
    assert_eq!(agg.coverage[0].percent_string().as_deref(), Some("99.7%"));
}

#[test]
fn oxilean_auto_parse_jsonl_and_array() {
    let rh = Json::parse(&fixture("oxilean-filereport-rh.json"))
        .unwrap()
        .to_compact();
    let slice = Json::parse(&fixture("oxilean-filereport-mathlib-slice.json"))
        .unwrap()
        .to_compact();
    let jsonl = format!("{rh}\n{slice}\n");
    let runs = oxilean::parse(&jsonl).unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].status, Status::Pass);
    assert_eq!(runs[1].status, Status::NoVerdict);

    let array = format!(
        "[{},{}]",
        fixture("oxilean-filereport-rh.json").trim(),
        fixture("oxilean-filereport-rejected.json").trim()
    );
    let runs = oxilean::parse(&array).unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1].status, Status::Reject);
}

#[test]
fn oxilean_inline_digest_declarations_and_errors() {
    let text = r#"{"input":"x.ndjson","input_sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","exit_code":0,"summary":{"total":2,"verified":2,"unsupported":0,"rejected":0,"unsupported_reasons":{}}}"#;
    let run = oxilean::from_file_report(text).unwrap();
    assert_eq!(
        run.artifact_digest.as_deref(),
        Some(format!("sha256:{}", "a".repeat(64)).as_str())
    );
    assert_eq!(run.tool, "oxilean-verify");

    let derived = r#"{"input":"d.ndjson","declarations":[{"name":"A","status":"verified"},{"name":"B","status":"unsupported","reason":"resource limit"},{"name":"C","status":"unsupported","reason":"resource limit"}]}"#;
    let run = oxilean::from_file_report(derived).unwrap();
    assert_eq!(run.status, Status::NoVerdict);
    assert_eq!(run.cause, Some(Cause::ResourceLimit));
    let cov = run.coverage.as_ref().unwrap();
    assert_eq!((cov.checked, cov.total), (1, 3));

    let err = oxilean::from_file_report(
        r#"{"summary":{"total":5,"verified":1,"unsupported":0,"rejected":0}}"#,
    )
    .unwrap_err()
    .message()
    .to_string();
    assert!(err.contains("inconsistent counts"), "got: {err}");

    let err = oxilean::from_file_report(r#"{"declarations":[{"name":"A","status":"maybe"}]}"#)
        .unwrap_err()
        .message()
        .to_string();
    assert!(err.contains("unknown declaration status"), "got: {err}");

    let broken = oxilean::from_file_report(r#"{"error":"boom"}"#).unwrap();
    assert_eq!(broken.status, Status::NoVerdict);
    assert_eq!(broken.cause, Some(Cause::BrokenInput));
    assert_eq!(broken.exit_code, Some(2));
    assert_eq!(broken.diagnostic.as_deref(), Some("boom"));

    // Single summary without files[].
    let summary = r#"{"kind":"summary","tool":"oxilean-verify","tool_version":"0.1.7","totals":{"total":10,"verified":9,"unsupported":1,"rejected":0,"unsupported_reasons":{"nested inductives":1}}}"#;
    let runs = oxilean::from_summary(summary).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, Status::NoVerdict);
    assert_eq!(runs[0].cause, Some(Cause::UnsupportedConstruct));
    assert_eq!(runs[0].check, "oxilean-verify");
}
