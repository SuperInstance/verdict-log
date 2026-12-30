//! `verdict-log` reference CLI: emit / aggregate / validate / lint.
#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::process::ExitCode;

use verdict_log::{
    Aggregate, CheckRun, Error, RunReport, SCHEMA, oxilean, parse_document, sutherland,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "\
verdict-log -- verification-run records (schema verdict-log/run/v1)

USAGE:
    verdict-log emit --from <adapter> [--report] <input>
    verdict-log aggregate [--text] <input>...
    verdict-log validate <input>...
    verdict-log lint <input>
    verdict-log --version | --help

ADAPTERS (emit --from):
    sutherland           8-check audit table (markdown or flattened recheck text)
    sutherland-extended  table + two supplementary v4.36.0 version-skew runs
    oxilean              FileReport / Summary JSON, JSON array, or JSONL
    oxilean-summary      Summary JSON (one CheckRun per files[] entry, or totals)

INPUT: a file path, or \"-\" to read stdin.
- emit      prints CheckRun JSONL (one canonical object per line), or a RunReport with --report
- aggregate reads CheckRun JSON/JSONL or RunReport JSON and prints the manifest report JSON
            (with --text: a short human summary)
- validate  validates each input document (including report aggregate consistency)
- lint      lints one claim string for missing denominator/unit/date/digest/label and precision

SCHEMA: verdict-log/run/v1
";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok((code, out)) => {
            if let Err(e) = write_stdout(&out) {
                eprintln!("error: {e}");
                return ExitCode::from(1);
            }
            code
        }
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::from(1)
        }
    }
}

/// Write stdout through a locked buffer, treating a broken pipe (e.g. piped to
/// `head -c`) as a clean success rather than a panic.
fn write_stdout(data: &str) -> std::result::Result<(), String> {
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    match out.write_all(data.as_bytes()).and_then(|_| out.flush()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(format!("stdout: {e}")),
    }
}

fn run(args: &[String]) -> std::result::Result<(ExitCode, String), String> {
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        return Ok((ExitCode::from(2), USAGE.to_string()));
    };
    match cmd {
        "--help" | "-h" | "help" => Ok((ExitCode::SUCCESS, USAGE.to_string())),
        "--version" | "-V" => Ok((
            ExitCode::SUCCESS,
            format!("verdict-log {VERSION} (schema {SCHEMA})\n"),
        )),
        "emit" => cmd_emit(&args[1..]),
        "aggregate" => cmd_aggregate(&args[1..]),
        "validate" => cmd_validate(&args[1..]),
        "lint" => cmd_lint(&args[1..]),
        other => Err(format!(
            "unknown subcommand `{other}` (expected emit, aggregate, validate or lint; see --help)"
        )),
    }
}

fn read_input(path: &str) -> std::result::Result<String, String> {
    if path == "-" {
        let mut s = String::new();
        io::stdin()
            .read_to_string(&mut s)
            .map_err(|e| format!("stdin: {e}"))?;
        Ok(s)
    } else {
        fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
    }
}

fn cmd_emit(args: &[String]) -> std::result::Result<(ExitCode, String), String> {
    let mut adapter: Option<String> = None;
    let mut report = false;
    let mut input: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--from" {
            i += 1;
            let v = args
                .get(i)
                .ok_or_else(|| "--from requires an adapter name".to_string())?;
            adapter = Some(v.clone());
        } else if let Some(v) = a.strip_prefix("--from=") {
            adapter = Some(v.to_string());
        } else if a == "--report" {
            report = true;
        } else if a.starts_with('-') && a != "-" {
            return Err(format!("unknown option `{a}`"));
        } else if input.is_none() {
            input = Some(a.to_string());
        } else {
            return Err(format!("unexpected extra argument `{a}`"));
        }
        i += 1;
    }
    let adapter = adapter.ok_or_else(|| "emit requires --from <adapter>".to_string())?;
    let input = input.ok_or_else(|| "emit requires an input path (or -)".to_string())?;
    let text = read_input(&input)?;
    let runs: Vec<CheckRun> = match adapter.as_str() {
        "sutherland" => sutherland::parse_table(&text),
        "sutherland-extended" => sutherland::parse_table(&text).and_then(|mut runs| {
            runs.extend(sutherland::parse_version_skew(&text)?);
            Ok(runs)
        }),
        "oxilean" => oxilean::parse(&text),
        "oxilean-summary" => oxilean::from_summary(&text),
        other => Err(Error::new(format!(
            "unknown adapter `{other}` (expected sutherland, sutherland-extended, oxilean or oxilean-summary)"
        ))),
    }
    .map_err(|e| e.to_string())?;
    let mut out = String::new();
    if report {
        let rep = RunReport::new(runs).map_err(|e| e.to_string())?;
        out.push_str(&rep.to_json_pretty());
        out.push('\n');
    } else {
        for run in &runs {
            out.push_str(&run.to_json());
            out.push('\n');
        }
    }
    Ok((ExitCode::SUCCESS, out))
}

fn cmd_aggregate(args: &[String]) -> std::result::Result<(ExitCode, String), String> {
    let mut text_mode = false;
    let mut inputs: Vec<String> = Vec::new();
    for a in args {
        if a == "--text" {
            text_mode = true;
        } else if a.starts_with('-') && a != "-" {
            return Err(format!("unknown option `{a}`"));
        } else {
            inputs.push(a.clone());
        }
    }
    if inputs.is_empty() {
        return Err("aggregate requires at least one input path (or -)".to_string());
    }
    let mut runs: Vec<CheckRun> = Vec::new();
    for path in &inputs {
        let text = read_input(path)?;
        let doc = parse_document(&text).map_err(|e| format!("{path}: {e}"))?;
        runs.extend(doc.checks().iter().cloned());
    }
    let rep = RunReport::new(runs).map_err(|e| e.to_string())?;
    let out = if text_mode {
        format_text_summary(&rep.aggregate(), rep.checks().len())
    } else {
        let mut s = rep.to_json_pretty();
        s.push('\n');
        s
    };
    Ok((ExitCode::SUCCESS, out))
}

fn cmd_validate(args: &[String]) -> std::result::Result<(ExitCode, String), String> {
    if args.is_empty() {
        return Err("validate requires at least one input path (or -)".to_string());
    }
    let mut had_error = false;
    let mut out = String::new();
    for path in args {
        let text = match read_input(path) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("invalid: {e}");
                had_error = true;
                continue;
            }
        };
        match parse_document(&text) {
            Ok(doc) => match doc.aggregate() {
                Ok(agg) => {
                    out.push_str(&format!(
                        "ok: {path}: {} check(s), outcome {}\n",
                        doc.checks().len(),
                        agg.outcome.as_str()
                    ));
                }
                Err(e) => {
                    eprintln!("invalid: {path}: {e}");
                    had_error = true;
                }
            },
            Err(e) => {
                eprintln!("invalid: {path}: {e}");
                had_error = true;
            }
        }
    }
    Ok((
        if had_error {
            ExitCode::from(1)
        } else {
            ExitCode::SUCCESS
        },
        out,
    ))
}

fn cmd_lint(args: &[String]) -> std::result::Result<(ExitCode, String), String> {
    if args.len() != 1 {
        return Err("lint requires exactly one input path (or -)".to_string());
    }
    let text = read_input(&args[0])?;
    let issues = verdict_log::lint::lint_claim(&text);
    let mut out = String::new();
    out.push('[');
    for (i, issue) in issues.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&issue.to_json());
    }
    out.push_str("]\n");
    Ok((ExitCode::SUCCESS, out))
}

fn format_text_summary(agg: &Aggregate, check_count: usize) -> String {
    let c = &agg.counts;
    let mut out = String::new();
    out.push_str(&format!("outcome: {}\n", agg.outcome.as_str()));
    out.push_str(&format!(
        "checks: {} (pass={} reject={} no_verdict={} pending={} not_run={})\n",
        check_count, c.pass, c.reject, c.no_verdict, c.pending, c.not_run
    ));
    if agg.empty {
        out.push_str("empty: true\n");
    }
    if agg.no_verdict_causes.is_empty() {
        out.push_str("no_verdict_causes: none\n");
    } else {
        let parts: Vec<String> = agg
            .no_verdict_causes
            .iter()
            .map(|(cause, count)| format!("{}={}", cause.as_str(), count))
            .collect();
        out.push_str(&format!("no_verdict_causes: {}\n", parts.join(" ")));
    }
    if agg.coverage.is_empty() {
        out.push_str("coverage: none\n");
    } else {
        for cov in &agg.coverage {
            let pct = cov.percent_string().unwrap_or_else(|| String::from("n/a"));
            out.push_str(&format!(
                "coverage[{}]: {}/{} ({}) across {} run(s)\n",
                cov.unit,
                commas(cov.checked),
                commas(cov.total),
                pct,
                cov.runs
            ));
        }
    }
    out
}

fn commas(n: u64) -> String {
    let digits = n.to_string();
    let len = digits.len();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}
