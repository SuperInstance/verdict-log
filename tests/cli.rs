use std::io::Write;
use std::process::{Command, Stdio};
use verdict_log::{Cause, CheckRun, Outcome, RunReport, Status};

fn run_cli(args: &[&str], stdin: Option<&str>) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_verdict-log"));
    cmd.args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn verdict-log");
    if let Some(s) = stdin {
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(s.as_bytes())
            .unwrap();
    }
    child.wait_with_output().expect("wait verdict-log")
}

fn stdout(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn stderr(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).to_string()
}

#[test]
fn validate_accepts_golden_fixtures() {
    let out = run_cli(
        &[
            "validate",
            "fixtures/verdict-log.sutherland-8check.jsonl",
            "fixtures/verdict-log.sutherland-8check.report.json",
        ],
        None,
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains(
        "ok: fixtures/verdict-log.sutherland-8check.jsonl: 8 check(s), outcome incomplete"
    ));
    assert!(text.contains(
        "ok: fixtures/verdict-log.sutherland-8check.report.json: 8 check(s), outcome incomplete"
    ));
}

#[test]
fn aggregate_golden_jsonl_and_text() {
    let out = run_cli(
        &["aggregate", "fixtures/verdict-log.sutherland-8check.jsonl"],
        None,
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let report = RunReport::from_json_str(&stdout(&out)).unwrap();
    assert_eq!(report.checks().len(), 8);
    let agg = report.aggregate();
    assert_eq!(agg.outcome, Outcome::Incomplete);
    assert_eq!(agg.counts.pass, 5);
    assert_eq!(agg.counts.pending, 1);
    assert_eq!(agg.counts.no_verdict, 2);
    assert_eq!(agg.coverage[0].percent_string().as_deref(), Some("69.0%"));

    let text = run_cli(
        &[
            "aggregate",
            "--text",
            "fixtures/verdict-log.sutherland-8check.jsonl",
        ],
        None,
    );
    assert_eq!(text.status.code(), Some(0));
    let s = stdout(&text);
    assert!(s.contains("outcome: incomplete"), "got: {s}");
    assert!(s.contains("no_verdict=2"), "got: {s}");
    assert!(s.contains("capacity=2"), "got: {s}");
    assert!(s.contains("69.0%"), "got: {s}");
    assert!(!s.contains("1,598,150")); // summed across both con-ron rows
    assert!(s.contains("3,196,300/4,629,838"), "got: {s}");
}

#[test]
fn emit_matches_golden_and_adapters() {
    let out = run_cli(
        &[
            "emit",
            "--from",
            "sutherland",
            "fixtures/sutherland-audit.md",
        ],
        None,
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let golden = std::fs::read_to_string("fixtures/verdict-log.sutherland-8check.jsonl").unwrap();
    assert_eq!(stdout(&out), golden);

    let report_out = run_cli(
        &[
            "emit",
            "--from",
            "sutherland",
            "--report",
            "fixtures/sutherland-audit.md",
        ],
        None,
    );
    assert_eq!(report_out.status.code(), Some(0));
    let rep = RunReport::from_json_str(&stdout(&report_out)).unwrap();
    assert_eq!(rep.checks().len(), 8);

    let ext = run_cli(
        &[
            "emit",
            "--from",
            "sutherland-extended",
            "fixtures/sutherland-audit.md",
        ],
        None,
    );
    assert_eq!(ext.status.code(), Some(0));
    let ext_text = stdout(&ext);
    let lines: Vec<&str> = ext_text
        .lines()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(lines.len(), 10);

    let oxi = run_cli(
        &[
            "emit",
            "--from",
            "oxilean",
            "fixtures/oxilean-filereport-mathlib-slice.json",
        ],
        None,
    );
    assert_eq!(oxi.status.code(), Some(0), "stderr: {}", stderr(&oxi));
    let run = CheckRun::from_json_str(stdout(&oxi).trim()).unwrap();
    assert_eq!(run.status, Status::NoVerdict);
    assert_eq!(run.cause, Some(Cause::UnsupportedConstruct));

    let summary_out = run_cli(
        &[
            "emit",
            "--from",
            "oxilean-summary",
            "fixtures/oxilean-summary.json",
        ],
        None,
    );
    assert_eq!(summary_out.status.code(), Some(0));
    let summary_text = stdout(&summary_out);
    let summary_lines: Vec<&str> = summary_text
        .lines()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(summary_lines.len(), 2);
}

#[test]
fn stdin_pipeline_and_invalid_inputs() {
    let golden_report =
        std::fs::read_to_string("fixtures/verdict-log.sutherland-8check.report.json").unwrap();
    let agg = run_cli(&["aggregate", "-"], Some(&golden_report));
    assert_eq!(agg.status.code(), Some(0), "stderr: {}", stderr(&agg));
    let rep = RunReport::from_json_str(&stdout(&agg)).unwrap();
    assert_eq!(rep.checks().len(), 8);

    let bad = run_cli(&["validate", "-"], Some("{not json"));
    assert_eq!(bad.status.code(), Some(1));
    assert!(
        stderr(&bad).contains("invalid:"),
        "stderr: {}",
        stderr(&bad)
    );

    // A tamper that keeps the aggregate block internally consistent but
    // changes a count is caught by the recompute-and-compare check.
    let tampered = golden_report.replacen("\"pass\": 5", "\"pass\": 4", 1);
    let bad_report = run_cli(&["validate", "-"], Some(&tampered));
    assert_eq!(bad_report.status.code(), Some(1));
    assert!(
        stderr(&bad_report).contains("does not match checks"),
        "stderr: {}",
        stderr(&bad_report)
    );
    // An internally inconsistent aggregate (outcome vs counts) is rejected by
    // aggregate validation before the recompute comparison.
    let inconsistent =
        golden_report.replacen("\"outcome\": \"incomplete\"", "\"outcome\": \"passed\"", 1);
    let bad2 = run_cli(&["validate", "-"], Some(&inconsistent));
    assert_eq!(bad2.status.code(), Some(1));
    assert!(
        stderr(&bad2).contains("inconsistent"),
        "stderr: {}",
        stderr(&bad2)
    );

    let one_line = std::fs::read_to_string("fixtures/verdict-log.sutherland-8check.jsonl").unwrap();
    let first = one_line.lines().next().unwrap().to_string();
    let ok = run_cli(&["validate", "-"], Some(&first));
    assert_eq!(ok.status.code(), Some(0), "stderr: {}", stderr(&ok));
    assert!(stdout(&ok).contains("1 check(s), outcome passed"));
}

#[test]
fn help_and_version() {
    let help = run_cli(&["--help"], None);
    assert_eq!(help.status.code(), Some(0));
    assert!(stdout(&help).contains("verdict-log/run/v1"));
    assert!(stdout(&help).contains("aggregate"));
    let version = run_cli(&["--version"], None);
    assert_eq!(version.status.code(), Some(0));
    assert!(stdout(&version).contains("schema verdict-log/run/v1"));
    let unknown = run_cli(&["frobnicate"], None);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(stderr(&unknown).contains("unknown subcommand"));
}
