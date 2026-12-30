//! Regression tests for outside-builder findings F9 (ergonomics) and F11
//! (extension slot + digest helper).

use verdict_log::{
    Cause, CheckRun, Json, RunReport, Status, TimelineEvent, artifact_digest_sha256, sha256_hex,
};

#[test]
fn f9_timeline_builders_and_checkrun_constructors() {
    let ev = TimelineEvent::new("scanned")
        .with_detail("sample.lean")
        .with_at("2026-12-28T19:22:00Z");
    assert_eq!(ev.event, "scanned");
    assert_eq!(ev.detail.as_deref(), Some("sample.lean"));
    assert_eq!(ev.at.as_deref(), Some("2026-12-28T19:22:00Z"));
    ev.validate().unwrap();

    let pass = CheckRun::new("compare", "con-ron", "v4.37.0-rc2", Status::Pass);
    assert_eq!(pass.status, Status::Pass);
    pass.validate().unwrap();

    CheckRun::pass("compare", "con-ron", "v1")
        .validate()
        .unwrap();
    CheckRun::reject("compare", "con-ron", "v1")
        .validate()
        .unwrap();
    CheckRun::no_verdict("compare", "con-ron", "v1", Cause::Capacity)
        .validate()
        .unwrap();
    // no_verdict without a cause is still rejected by validate().
    assert!(
        CheckRun::new("c", "t", "1", Status::NoVerdict)
            .validate()
            .is_err()
    );
}

#[test]
fn f11_extensions_slot_roundtrips_at_check_and_report_level() {
    let gate_ext = Json::obj(vec![(
        "gate_rules",
        Json::obj(vec![("sorry", Json::Num(verdict_log::Num::UInt(0)))]),
    )]);

    let mut run = CheckRun::pass("scan", "lean-trust-scan", "0.1.2");
    run.extensions = Some(gate_ext.clone());
    run.validate().unwrap();
    let json = run.to_json();
    assert!(json.contains("\"extensions\":{\"gate_rules\":{\"sorry\":0}}"));
    let parsed = CheckRun::from_json_str(&json).unwrap();
    assert_eq!(parsed, run);
    assert_eq!(parsed.to_json(), json);
    assert_eq!(parsed.extensions, Some(gate_ext.clone()));

    // Records without extensions stay byte-identical (no extensions key).
    let plain = CheckRun::pass("scan", "lean-trust-scan", "0.1.2");
    assert!(!plain.to_json().contains("extensions"));

    // Non-object extensions are rejected, as are still-unknown top-level keys.
    let mut bad = plain.clone();
    bad.extensions = Some(Json::Str(String::from("nope")));
    assert!(bad.validate().is_err());
    let bad_json = json.replace(
        "\"extensions\":{\"gate_rules\":{\"sorry\":0}}",
        "\"extensions\":\"nope\"",
    );
    assert!(CheckRun::from_json_str(&bad_json).is_err());
    let unknown = r#"{"check":"x","tool":"t","tool_version":"1","started_at":null,"ended_at":null,"exit_code":null,"status":"pass","cause":null,"coverage":null,"peak_mem_bytes":null,"diagnostic":null,"artifact":null,"artifact_digest":null,"timeline":[],"gate_rules":{}}"#;
    assert!(CheckRun::from_json_str(unknown).is_err());

    // Report-level extension slot.
    let report = RunReport::new(vec![run])
        .unwrap()
        .with_extensions(gate_ext.clone())
        .unwrap();
    let rj = report.to_json_compact();
    assert!(rj.contains("\"extensions\":{\"gate_rules\":{\"sorry\":0}}"));
    let rparsed = RunReport::from_json_str(&rj).unwrap();
    assert_eq!(rparsed, report);
    assert_eq!(rparsed.extensions(), Some(&gate_ext));
    // Golden-shaped report without extensions omits the key.
    let no_ext = RunReport::new(vec![CheckRun::pass("a", "t", "1")]).unwrap();
    assert!(!no_ext.to_json_compact().contains("extensions"));
    assert!(
        no_ext
            .with_extensions(Json::Str(String::from("nope")))
            .is_err()
    );
}

#[test]
fn f11_sha256_artifact_digest_helper() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let digest = artifact_digest_sha256(b"abc");
    assert_eq!(
        digest,
        "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let mut run = CheckRun::pass("scan", "t", "1");
    run.artifact_digest = Some(digest);
    run.validate().unwrap();
}
