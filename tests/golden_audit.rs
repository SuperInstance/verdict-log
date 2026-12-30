mod common;
use common::{find_check, fixture};
use verdict_log::{Cause, Coverage, Outcome, RunReport, Status, aggregate, sutherland};

const CAPACITY_MSG: &str = "declined: arena: expr constructor at capacity";
const VERSION_SKEW_MSG: &str = "declined: in-process model of Hironaka.PrincCert: reflexive member";
const SOLUTION_SHA: &str = "c3072ccce91fe4e6e9cd4019a5508ec39d721cca6058f24f0f20f2fb586dc5c7";
const CHALLENGE_SHA: &str = "8877c7ea795aab5af1b892d4075718b2ac6d5c36be3914a2c45814faa4363803";

#[test]
fn eight_check_table_from_markdown_and_flattened_text() {
    let md = sutherland::parse_table(&fixture("sutherland-audit.md")).unwrap();
    let txt = sutherland::parse_table(&fixture("sutherland-recheck.txt")).unwrap();
    assert_eq!(md.len(), 8);
    assert_eq!(
        md, txt,
        "markdown and flattened recheck text must yield identical runs"
    );
}

#[test]
fn golden_eight_check_counts_and_outcome() {
    let runs = sutherland::parse_table(&fixture("sutherland-audit.md")).unwrap();
    let agg = aggregate(&runs).unwrap();
    assert_eq!(agg.outcome, Outcome::Incomplete);
    assert_eq!(agg.counts.pass, 5);
    assert_eq!(agg.counts.pending, 1);
    assert_eq!(agg.counts.no_verdict, 2);
    assert_eq!(agg.counts.reject, 0);
    assert_eq!(agg.counts.not_run, 0);
    assert!(!agg.rejected);
    assert!(!agg.empty);
    assert_eq!(agg.no_verdict_causes, vec![(Cause::Capacity, 2)]);
}

#[test]
fn golden_two_no_verdicts_carry_capacity_and_coverage() {
    let runs = sutherland::parse_table(&fixture("sutherland-audit.md")).unwrap();
    for name in ["con-ron", "con-ron --compare"] {
        let r = find_check(&runs, name);
        assert_eq!(r.status, Status::NoVerdict);
        assert_eq!(r.cause, Some(Cause::Capacity));
        assert_eq!(r.exit_code, Some(2));
        assert_eq!(r.tool_version, "v4.37.0-rc2");
        assert_eq!(r.diagnostic.as_deref(), Some(CAPACITY_MSG));
        let cov = r.coverage.as_ref().unwrap();
        assert_eq!(
            cov,
            &Coverage::new(1598150, 2314919, "declarations").unwrap()
        );
        assert_eq!(cov.percent_tenths(), Some(690));
        assert_eq!(cov.percent_string().as_deref(), Some("69.0%"));
        let details: Vec<String> = r.timeline.iter().filter_map(|e| e.detail.clone()).collect();
        assert!(
            details
                .iter()
                .any(|d| d.contains("1,071,000,000") && d.contains("61.3 GB"))
        );
        assert!(details.iter().any(|d| d.contains("1,285,000,000")));
        assert_eq!(r.ended_at.as_deref(), Some("2026-12-28T19:29:00Z"));
    }
    // No run is rejected: declined never becomes reject.
    assert!(runs.iter().all(|r| r.status != Status::Reject));
}

#[test]
fn golden_aggregate_coverage_sum_and_ratio() {
    let runs = sutherland::parse_table(&fixture("sutherland-audit.md")).unwrap();
    let agg = aggregate(&runs).unwrap();
    // Both con-ron rows report the same prefix coverage; the sum doubles both
    // sides and the ratio stays 69.0% (documented summation caveat).
    assert_eq!(agg.coverage.len(), 1);
    let cov = &agg.coverage[0];
    assert_eq!(cov.unit, "declarations");
    assert_eq!(cov.runs, 2);
    assert_eq!(cov.checked, 3_196_300);
    assert_eq!(cov.total, 4_629_838);
    assert_eq!(cov.percent_tenths(), Some(690));
    assert_eq!(cov.percent_string().as_deref(), Some("69.0%"));
}

#[test]
fn golden_pending_comparator_and_memory() {
    let runs = sutherland::parse_table(&fixture("sutherland-audit.md")).unwrap();
    let comparator = find_check(&runs, "comparator");
    assert_eq!(comparator.status, Status::Pending);
    assert_eq!(comparator.tool, "Lean comparator");
    assert_eq!(comparator.tool_version, "v4.36.0");
    assert_eq!(comparator.exit_code, None);
    assert_eq!(comparator.ended_at, None);
    assert_eq!(
        comparator.started_at.as_deref(),
        Some("2026-12-28T19:22:00Z")
    );
    assert_eq!(comparator.peak_mem_bytes, Some(105_000_000_000));
    assert_eq!(
        comparator.artifact_digest.as_deref(),
        Some(format!("sha256:{SOLUTION_SHA}").as_str())
    );

    let paranoid = find_check(&runs, "Lean paranoid");
    assert_eq!(paranoid.status, Status::Pass);
    assert_eq!(paranoid.started_at.as_deref(), Some("2026-12-28T19:22:00Z"));
    assert_eq!(paranoid.ended_at.as_deref(), Some("2026-12-29T15:27:00Z"));
    assert_eq!(paranoid.peak_mem_bytes, Some(132_000_000_000));
    assert_eq!(paranoid.tool_version, "v4.36.0");
}

#[test]
fn golden_pass_rows_versions_timestamps_and_digests() {
    let runs = sutherland::parse_table(&fixture("sutherland-audit.md")).unwrap();
    let challenge = find_check(&runs, "challenge export");
    assert_eq!(challenge.status, Status::Pass);
    assert_eq!(challenge.exit_code, Some(0));
    assert_eq!(challenge.ended_at.as_deref(), Some("2026-12-28T19:19:00Z"));
    assert_eq!(challenge.tool, "lean4export");
    assert_eq!(challenge.tool_version, "v4.34.0");
    assert_eq!(
        challenge.artifact_digest.as_deref(),
        Some(format!("sha256:{CHALLENGE_SHA}").as_str())
    );
    let nanoda = find_check(&runs, "nanoda");
    assert_eq!(nanoda.ended_at.as_deref(), Some("2026-12-28T21:01:00Z"));
    assert_eq!(nanoda.tool_version, "v4.36.0");
    for name in ["con-leche --compare", "con-leche"] {
        let r = find_check(&runs, name);
        assert_eq!(r.status, Status::Pass);
        assert_eq!(r.tool_version, "v4.37.0-rc2");
        assert_eq!(r.ended_at.as_deref(), Some("2026-12-28T19:29:00Z"));
    }
    for r in &runs {
        if r.check != "challenge export" {
            assert_eq!(
                r.artifact_digest.as_deref(),
                Some(format!("sha256:{SOLUTION_SHA}").as_str())
            );
        }
    }
}

#[test]
fn golden_version_skew_supplementary_runs() {
    for source in ["sutherland-audit.md", "sutherland-recheck.txt"] {
        let extra = sutherland::parse_version_skew(&fixture(source)).unwrap();
        assert_eq!(extra.len(), 2);
        for r in &extra {
            assert_eq!(r.status, Status::NoVerdict);
            assert_eq!(r.cause, Some(Cause::VersionSkew));
            assert_eq!(r.exit_code, Some(2));
            assert_eq!(r.tool_version, "v4.36.0");
            assert_eq!(r.diagnostic.as_deref(), Some(VERSION_SKEW_MSG));
        }
    }
    let mut runs = sutherland::parse_table(&fixture("sutherland-audit.md")).unwrap();
    runs.extend(sutherland::parse_version_skew(&fixture("sutherland-audit.md")).unwrap());
    assert_eq!(runs.len(), 10);
    let agg = aggregate(&runs).unwrap();
    assert_eq!(agg.outcome, Outcome::Incomplete);
    assert_eq!(agg.counts.pass, 5);
    assert_eq!(agg.counts.pending, 1);
    assert_eq!(agg.counts.no_verdict, 4);
    assert_eq!(agg.counts.reject, 0);
    assert_eq!(
        agg.no_verdict_causes,
        vec![(Cause::Capacity, 2), (Cause::VersionSkew, 2)]
    );
}

#[test]
fn golden_emitted_fixtures_are_byte_identical() {
    let runs = sutherland::parse_table(&fixture("sutherland-audit.md")).unwrap();
    let jsonl: String = runs.iter().map(|r| format!("{}\n", r.to_json())).collect();
    assert_eq!(jsonl, fixture("verdict-log.sutherland-8check.jsonl"));

    let report = RunReport::new(runs.clone()).unwrap();
    assert_eq!(
        format!("{}\n", report.to_json_pretty()),
        fixture("verdict-log.sutherland-8check.report.json")
    );
    let parsed =
        RunReport::from_json_str(&fixture("verdict-log.sutherland-8check.report.json")).unwrap();
    assert_eq!(parsed.checks(), runs);

    let mut extended = runs;
    extended.extend(sutherland::parse_version_skew(&fixture("sutherland-audit.md")).unwrap());
    let extended_jsonl: String = extended
        .iter()
        .map(|r| format!("{}\n", r.to_json()))
        .collect();
    assert_eq!(
        extended_jsonl,
        fixture("verdict-log.sutherland-extended.jsonl")
    );
}
