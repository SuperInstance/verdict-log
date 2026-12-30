mod common;
use common::{fixture, run};
use verdict_log::{
    Cause, CheckRun, Coverage, Document, Json, RunReport, SCHEMA, Status, TimelineEvent,
    parse_document, parse_runs,
};

fn reorder(v: &Json) -> Json {
    match v {
        Json::Object(fields) => Json::Object(
            fields
                .iter()
                .rev()
                .map(|(k, val)| (k.clone(), reorder(val)))
                .collect(),
        ),
        Json::Array(items) => Json::Array(items.iter().map(reorder).collect()),
        other => other.clone(),
    }
}

fn rich_run() -> CheckRun {
    CheckRun {
        check: String::from("con-ron"),
        tool: String::from("con-ron"),
        tool_version: String::from("v4.37.0-rc2"),
        started_at: Some(String::from("2026-12-28T19:22:00Z")),
        ended_at: Some(String::from("2026-12-28T19:29:00Z")),
        exit_code: Some(2),
        status: Status::NoVerdict,
        cause: Some(Cause::Capacity),
        coverage: Some(Coverage::new(1598150, 2314919, "declarations").unwrap()),
        peak_mem_bytes: Some(105_000_000_000),
        diagnostic: Some(String::from(
            "declined: arena: expr constructor at capacity",
        )),
        artifact: Some(String::from("Results-solution.ndjson")),
        artifact_digest: Some(String::from(
            "sha256:c3072ccce91fe4e6e9cd4019a5508ec39d721cca6058f24f0f20f2fb586dc5c7",
        )),
        timeline: vec![
            TimelineEvent {
                at: None,
                event: String::from("accepted_prefix"),
                detail: Some(String::from(
                    "accepted prefix: 1,071,000,000 lines (61.3 GB)",
                )),
            },
            TimelineEvent {
                at: Some(String::from("2026-12-28T19:29:00Z")),
                event: String::from("declined"),
                detail: None,
            },
        ],
        extensions: None,
    }
}

#[test]
fn check_run_roundtrip_and_key_order_stability() {
    let original = rich_run();
    original.validate().unwrap();
    let json = original.to_json();
    let parsed = CheckRun::from_json_str(&json).unwrap();
    assert_eq!(parsed, original);
    assert_eq!(parsed.to_json(), json);

    // Reverse every object's key order: parsing must still work and
    // re-serialization must produce the identical canonical bytes.
    let value = Json::parse(&json).unwrap();
    let reordered_text = reorder(&value).to_compact();
    assert_ne!(
        reordered_text, json,
        "reordered text should differ byte-wise"
    );
    let parsed2 = CheckRun::from_json_str(&reordered_text).unwrap();
    assert_eq!(parsed2, original);
    assert_eq!(parsed2.to_json(), json);
}

#[test]
fn report_roundtrip_and_key_order_stability() {
    let runs = verdict_log::sutherland::parse_table(&fixture("sutherland-audit.md")).unwrap();
    let report = RunReport::new(runs).unwrap();
    let compact = report.to_json_compact();
    let pretty = report.to_json_pretty();
    let parsed = RunReport::from_json_str(&compact).unwrap();
    assert_eq!(parsed, report);
    assert_eq!(parsed.to_json_compact(), compact);
    assert_eq!(RunReport::from_json_str(&pretty).unwrap(), report);

    let reordered = reorder(&Json::parse(&pretty).unwrap()).to_compact();
    let parsed_reordered = RunReport::from_json_str(&reordered).unwrap();
    assert_eq!(parsed_reordered, report);
    assert_eq!(parsed_reordered.to_json_compact(), compact);

    // Canonical key order starts with $schema.
    assert!(compact.starts_with(r#"{"$schema":"verdict-log/run/v1","aggregate":"#));
}

#[test]
fn strict_validation_errors() {
    // A minimal valid `pass` CheckRun carrying every schema-required key; the
    // parser now requires all 14 keys (aligning with the JSON Schema), so the
    // field-specific cases below start from this complete shape.
    let full_pass = r#"{"check":"x","tool":"t","tool_version":"1","started_at":null,"ended_at":null,"exit_code":null,"status":"pass","cause":null,"coverage":null,"peak_mem_bytes":null,"diagnostic":null,"artifact":null,"artifact_digest":null,"timeline":[]}"#;
    assert!(CheckRun::from_json_str(full_pass).is_ok());

    let err = CheckRun::from_json_str(&full_pass.replacen("\"pass\"", "\"bogus\"", 1))
        .unwrap_err()
        .message()
        .to_string();
    assert!(err.contains("invalid status"), "got: {err}");

    let err = CheckRun::from_json_str(&full_pass.replacen("\"pass\"", "\"no_verdict\"", 1))
        .unwrap_err()
        .message()
        .to_string();
    assert!(err.contains("requires a cause"), "got: {err}");

    let err =
        CheckRun::from_json_str(&full_pass.replacen("\"cause\":null", "\"cause\":\"capacity\"", 1))
            .unwrap_err()
            .message()
            .to_string();
    assert!(err.contains("must not carry"), "got: {err}");

    let err = CheckRun::from_json_str(&full_pass.replacen(
        "\"coverage\":null",
        "\"coverage\":{\"checked\":5,\"total\":3,\"unit\":\"declarations\"}",
        1,
    ))
    .unwrap_err()
    .message()
    .to_string();
    assert!(err.contains("exceeds"), "got: {err}");

    let err = CheckRun::from_json_str(
        r#"{"check":"x","tool":"t","tool_version":"1","status":"pass","extra":null}"#,
    )
    .unwrap_err()
    .message()
    .to_string();
    assert!(err.contains("unknown field"), "got: {err}");

    let err = CheckRun::from_json_str(r#"{"check":"x","tool":"t"}"#)
        .unwrap_err()
        .message()
        .to_string();
    assert!(err.contains("missing required field"), "got: {err}");

    // A schema-required nullable key that is missing is rejected (parser is
    // aligned with the schema's required list).
    let err = CheckRun::from_json_str(&full_pass.replacen("\"started_at\":null,", "", 1))
        .unwrap_err()
        .message()
        .to_string();
    assert!(
        err.contains("missing required field `started_at`"),
        "got: {err}"
    );

    // A `timeline: null` is rejected (schema requires an array).
    let err =
        CheckRun::from_json_str(&full_pass.replacen("\"timeline\":[]", "\"timeline\":null", 1))
            .unwrap_err()
            .message()
            .to_string();
    assert!(err.contains("timeline"), "got: {err}");

    let err = CheckRun::from_json_str(&full_pass.replacen(
        "\"peak_mem_bytes\":null",
        "\"peak_mem_bytes\":1.5",
        1,
    ))
    .unwrap_err()
    .message()
    .to_string();
    assert!(err.contains("floating-point"), "got: {err}");

    let err = CheckRun::from_json_str(r#"{"check":"a","check":"b","tool":"t","tool_version":"1"}"#)
        .unwrap_err()
        .message()
        .to_string();
    assert!(err.contains("duplicate"), "got: {err}");

    let err =
        RunReport::from_json_str(r#"{"$schema":"verdict-log/run/v2","aggregate":{},"checks":[]}"#)
            .unwrap_err()
            .message()
            .to_string();
    assert!(err.contains("unsupported schema"), "got: {err}");
}

#[test]
fn tampered_report_aggregate_is_rejected() {
    let report = fixture("verdict-log.sutherland-8check.report.json");
    assert!(RunReport::from_json_str(&report).is_ok());

    // A tamper that makes the aggregate block internally inconsistent is
    // rejected by Aggregate::validate.
    let inconsistent = report.replacen("\"outcome\": \"incomplete\"", "\"outcome\": \"passed\"", 1);
    assert_ne!(inconsistent, report);
    let err = RunReport::from_json_str(&inconsistent)
        .unwrap_err()
        .message()
        .to_string();
    assert!(err.contains("inconsistent"), "got: {err}");

    // A tamper that keeps the block consistent but changes a count is caught by
    // the recompute-and-compare check.
    let stale = report.replacen("\"pass\": 5", "\"pass\": 4", 1);
    assert_ne!(stale, report);
    let err = RunReport::from_json_str(&stale)
        .unwrap_err()
        .message()
        .to_string();
    assert!(
        err.contains("aggregate block does not match checks"),
        "got: {err}"
    );
}

#[test]
fn document_parse_variants() {
    let golden_report = fixture("verdict-log.sutherland-8check.report.json");
    let golden_jsonl = fixture("verdict-log.sutherland-8check.jsonl");
    assert!(matches!(
        parse_document(&golden_report).unwrap(),
        Document::Report(_)
    ));
    assert!(matches!(
        parse_document(&golden_jsonl).unwrap(),
        Document::Runs(_)
    ));
    assert_eq!(parse_runs(&golden_report).unwrap().len(), 8);
    assert_eq!(parse_runs(&golden_jsonl).unwrap().len(), 8);

    // Single CheckRun object.
    let single = rich_run().to_json();
    assert_eq!(parse_runs(&single).unwrap(), vec![rich_run()]);
    // Pretty-printed single CheckRun object.
    let single_pretty = rich_run().to_json_value().to_pretty();
    assert_eq!(parse_runs(&single_pretty).unwrap(), vec![rich_run()]);
    // JSON array of CheckRuns.
    let array = format!(
        "[{},{}]",
        rich_run().to_json(),
        run(Status::Pass, None).to_json()
    );
    let runs = parse_runs(&array).unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1].status, Status::Pass);
}

#[test]
fn coverage_edges_and_schema_file() {
    let zero = Coverage::new(0, 0, "declarations").unwrap();
    assert_eq!(zero.ratio(), None);
    assert_eq!(zero.percent_tenths(), None);
    assert_eq!(zero.percent_string(), None);
    assert!(Coverage::new(5, 3, "declarations").is_err());
    assert!(Coverage::new(0, 3, "").is_err());

    let full = Coverage::new(3, 3, "theorems").unwrap();
    assert_eq!(full.percent_tenths(), Some(1000));
    assert_eq!(full.percent_string().as_deref(), Some("100.0%"));

    let schema_text = fixture("../schema/verdict-log.run.v1.schema.json");
    let schema = Json::parse(&schema_text).unwrap();
    assert_eq!(schema.get("$id").unwrap().as_str().unwrap(), SCHEMA);
    assert_eq!(SCHEMA, "verdict-log/run/v1");
}
