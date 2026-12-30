#![allow(dead_code)]

use std::path::PathBuf;
use verdict_log::{Cause, CheckRun, Status};

pub fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

pub fn fixture(name: &str) -> String {
    std::fs::read_to_string(fixture_path(name))
        .unwrap_or_else(|e| panic!("read fixture {name}: {e}"))
}

pub fn run(status: Status, cause: Option<Cause>) -> CheckRun {
    CheckRun {
        check: String::from("t"),
        tool: String::from("tool"),
        tool_version: String::from("v1"),
        status,
        cause,
        ..Default::default()
    }
}

pub fn find_check<'a>(runs: &'a [CheckRun], name: &str) -> &'a CheckRun {
    runs.iter()
        .find(|r| r.check == name)
        .unwrap_or_else(|| panic!("missing check {name}"))
}
