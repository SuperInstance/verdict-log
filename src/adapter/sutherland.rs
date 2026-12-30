//! Adapter for Sutherland-style audit pages / flattened recheck text.
//!
//! It parses the 8-check markdown (or flattened) audit table into CheckRuns and
//! pulls the documented prose facts (checker versions, peak memory, start time,
//! con-ron accepted-prefix coverage, decline messages, artifact digests) from
//! the surrounding text. It also synthesises the two supplementary
//! version-skew runs described in the prose (Lean v4.36.0 bundles).
//!
//! This adapter is deliberately specific to the published audit layout; it is
//! not a general HTML or prose parser. It never invents a cause: a no-verdict
//! cell whose reason cannot be classified returns an error.

use crate::error::{Error, Result};
use crate::model::{Cause, CheckRun, Coverage, Status, TimelineEvent};
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

/// The audit page is dated December 2026; table timestamps omit the year.
const AUDIT_YEAR: &str = "2026";

struct ParsedCell {
    status: Status,
    exit_code: Option<i32>,
    ended_at: Option<String>,
    reason: Option<String>,
}

struct CoverageProse {
    checked: u64,
    total: u64,
    accepted_lines: u64,
    accepted_gb: String,
    declined_lines: u64,
}

struct Context {
    comparator_version: String,
    con_leche_version: String,
    con_ron_version: String,
    paranoid_version: String,
    nanoda_version: String,
    lean4export_version: String,
    capacity_message: Option<String>,
    version_skew_message: Option<String>,
    coverage: Option<CoverageProse>,
    comparator_mem_bytes: Option<u64>,
    paranoid_mem_bytes: Option<u64>,
    started_at: Option<String>,
    solution_digest: Option<String>,
    challenge_digest: Option<String>,
}

/// Parse the audit check table (markdown pipe table or flattened recheck text)
/// into the 8 CheckRuns of the published table.
pub fn parse_table(text: &str) -> Result<Vec<CheckRun>> {
    let ctx = Context::from_text(text);
    let (headers, statuses) = extract_cells(text)?;
    if headers.len() != statuses.len() {
        return Err(Error::new(format!(
            "sutherland: header/status column mismatch ({} vs {})",
            headers.len(),
            statuses.len()
        )));
    }
    let mut runs = Vec::with_capacity(headers.len());
    for (label, cell) in headers.iter().zip(statuses.iter()) {
        runs.push(build_run(label.trim(), cell.trim(), &ctx)?);
    }
    Ok(runs)
}

/// Synthesise the two supplementary version-skew runs described in the audit
/// prose (the Lean v4.36.0 bundled con-leche and con-ron, both declined with
/// `declined: in-process model of Hironaka.PrincCert: reflexive member`).
/// Returns an empty list if the prose does not contain that decline.
pub fn parse_version_skew(text: &str) -> Result<Vec<CheckRun>> {
    let ctx = Context::from_text(text);
    let message = match &ctx.version_skew_message {
        Some(m) => m.clone(),
        None => return Ok(Vec::new()),
    };
    let mut runs = Vec::new();
    for tool in ["con-leche", "con-ron"] {
        let run = CheckRun {
            check: format!("{tool} (v4.36.0)"),
            tool: String::from(tool),
            tool_version: String::from("v4.36.0"),
            started_at: None,
            ended_at: None,
            exit_code: Some(2),
            status: Status::NoVerdict,
            cause: Some(Cause::VersionSkew),
            coverage: None,
            peak_mem_bytes: None,
            diagnostic: Some(message.clone()),
            artifact: Some(String::from("Results-solution.ndjson")),
            artifact_digest: ctx.solution_digest.as_ref().map(|h| format!("sha256:{h}")),
            timeline: Vec::new(),
            extensions: None,
        };
        run.validate()?;
        runs.push(run);
    }
    Ok(runs)
}

fn build_run(label: &str, cell_text: &str, ctx: &Context) -> Result<CheckRun> {
    let trimmed = cell_text.trim();
    let (cell, consumed) = parse_status_cell(trimmed)?;
    let tail = trimmed[consumed..].trim();
    if !tail.is_empty() {
        return Err(Error::new(format!(
            "sutherland: trailing text in status cell: `{cell_text}`"
        )));
    }
    let (tool, version, is_challenge_export) = match label {
        "challenge export" => ("lean4export", ctx.lean4export_version.clone(), true),
        "comparator" => ("Lean comparator", ctx.comparator_version.clone(), false),
        "con-leche --compare" => ("con-leche", ctx.con_leche_version.clone(), false),
        "con-ron --compare" => ("con-ron", ctx.con_ron_version.clone(), false),
        "Lean paranoid" => ("Lean paranoid kernel", ctx.paranoid_version.clone(), false),
        "nanoda" => ("nanoda", ctx.nanoda_version.clone(), false),
        "con-leche" => ("con-leche", ctx.con_leche_version.clone(), false),
        "con-ron" => ("con-ron", ctx.con_ron_version.clone(), false),
        other => (other, String::from("unknown"), false),
    };
    let mut run = CheckRun {
        check: String::from(label),
        tool: String::from(tool),
        tool_version: version,
        started_at: None,
        ended_at: cell.ended_at.clone(),
        exit_code: cell.exit_code,
        status: cell.status,
        cause: None,
        coverage: None,
        peak_mem_bytes: None,
        diagnostic: None,
        artifact: None,
        artifact_digest: None,
        timeline: Vec::new(),
        extensions: None,
    };
    if is_challenge_export {
        run.artifact = Some(String::from("Results-challenge.ndjson"));
        run.artifact_digest = ctx.challenge_digest.as_ref().map(|h| format!("sha256:{h}"));
    } else {
        run.artifact = Some(String::from("Results-solution.ndjson"));
        run.artifact_digest = ctx.solution_digest.as_ref().map(|h| format!("sha256:{h}"));
    }
    match label {
        "comparator" => {
            run.started_at = ctx.started_at.clone();
            run.peak_mem_bytes = ctx.comparator_mem_bytes;
        }
        "Lean paranoid" => {
            run.started_at = ctx.started_at.clone();
            run.peak_mem_bytes = ctx.paranoid_mem_bytes;
        }
        _ => {}
    }
    if run.status == Status::NoVerdict {
        let reason = cell.reason.clone().unwrap_or_default();
        let cause = classify_no_verdict(&reason)?;
        run.cause = Some(cause);
        match cause {
            Cause::Capacity => {
                run.diagnostic = ctx.capacity_message.clone().or_else(|| {
                    Some(String::from(
                        "no verdict: the export is too large for con-ron",
                    ))
                });
                if label.starts_with("con-ron") {
                    if let Some(cov) = &ctx.coverage {
                        run.coverage = Some(Coverage::new(cov.checked, cov.total, "declarations")?);
                        let mut accepted = TimelineEvent::new("accepted_prefix");
                        accepted.detail = Some(format!(
                            "accepted prefix: {} lines ({}), {} of {} declarations",
                            commas_u64(cov.accepted_lines),
                            cov.accepted_gb,
                            commas_u64(cov.checked),
                            commas_u64(cov.total)
                        ));
                        run.timeline.push(accepted);
                        let mut declined = TimelineEvent::new("declined");
                        declined.at = run.ended_at.clone();
                        declined.detail = Some(format!(
                            "declined at {} lines: {}",
                            commas_u64(cov.declined_lines),
                            run.diagnostic.clone().unwrap_or_default()
                        ));
                        run.timeline.push(declined);
                    }
                }
            }
            Cause::VersionSkew => {
                run.diagnostic = ctx
                    .version_skew_message
                    .clone()
                    .or_else(|| Some(reason.clone()));
            }
            _ => {
                run.diagnostic = Some(reason);
            }
        }
    }
    run.validate()?;
    Ok(run)
}

fn classify_no_verdict(reason: &str) -> Result<Cause> {
    let r = reason.to_ascii_lowercase();
    if r.contains("too large") || r.contains("capacity") {
        Ok(Cause::Capacity)
    } else if r.contains("reflexive member")
        || r.contains("in-process model")
        || r.contains("version")
    {
        Ok(Cause::VersionSkew)
    } else if r.contains("unsupported") || r.contains("not supported") {
        Ok(Cause::UnsupportedConstruct)
    } else if r.contains("resource")
        || r.contains("fuel")
        || r.contains("timeout")
        || r.contains("memory limit")
    {
        Ok(Cause::ResourceLimit)
    } else if r.contains("broken")
        || r.contains("malformed")
        || r.contains("truncated")
        || r.contains("premature")
    {
        Ok(Cause::BrokenInput)
    } else {
        Err(Error::new(format!(
            "sutherland: cannot classify no-verdict reason `{reason}`"
        )))
    }
}

fn clean_label(s: &str) -> String {
    s.trim()
        .trim_matches(|c| c == '*' || c == '`')
        .trim()
        .to_string()
}

fn split_pipe_row(line: &str) -> Vec<String> {
    let mut cells: Vec<String> = line.split('|').map(|c| c.trim().to_string()).collect();
    if cells.first().map(|s| s.is_empty()).unwrap_or(false) {
        cells.remove(0);
    }
    if cells.last().map(|s| s.is_empty()).unwrap_or(false) {
        cells.pop();
    }
    cells
}

fn extract_cells(text: &str) -> Result<(Vec<String>, Vec<String>)> {
    let lines: Vec<&str> = text.lines().collect();
    // 1) Markdown pipe table.
    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            continue;
        }
        let cells = split_pipe_row(trimmed);
        if cells.len() < 2 {
            continue;
        }
        let first = clean_label(&cells[0]);
        if !first.eq_ignore_ascii_case("Challenge") {
            continue;
        }
        let headers: Vec<String> = cells[1..].iter().map(|c| clean_label(c)).collect();
        if !headers.iter().any(|h| h == "challenge export") {
            continue;
        }
        let mut j = i + 1;
        while j < lines.len() {
            let t = lines[j].trim();
            if !t.starts_with('|') {
                break;
            }
            let row = split_pipe_row(t);
            let is_sep = !row.is_empty()
                && row.iter().all(|c| {
                    !c.is_empty()
                        && c.chars()
                            .all(|ch| ch == '-' || ch == ':' || ch.is_whitespace())
                });
            if is_sep {
                j += 1;
                continue;
            }
            let data_start = if row.len() == cells.len() {
                1
            } else if row.len() == headers.len() {
                0
            } else {
                return Err(Error::new(format!(
                    "sutherland: markdown table row has {} cells (expected {})",
                    row.len(),
                    cells.len()
                )));
            };
            if row.len() - data_start != headers.len() {
                return Err(Error::new(
                    "sutherland: markdown table column count mismatch",
                ));
            }
            let statuses: Vec<String> = row[data_start..].iter().map(|c| clean_label(c)).collect();
            return Ok((headers, statuses));
        }
        return Err(Error::new("sutherland: markdown table has no data row"));
    }
    // 2) Flattened audit text (e.g. Sutherland recheck text dump).
    for line in &lines {
        if line.contains("challenge export")
            && line.contains("comparator")
            && line.contains("Lean paranoid")
            && line.contains("nanoda")
            && line.contains("3,858 theorems")
            && line.contains("pass exit 0")
        {
            return parse_flattened_table_line(line);
        }
    }
    Err(Error::new("sutherland: no audit check table found"))
}

fn parse_flattened_table_line(line: &str) -> Result<(Vec<String>, Vec<String>)> {
    let marker = "Challenge.lean 3,858 theorems";
    let marker_pos = line
        .find(marker)
        .ok_or_else(|| Error::new("sutherland: flattened table missing data start"))?;
    let data_start = marker_pos + marker.len();
    let header_part = &line[..data_start];
    let labels = [
        "challenge export",
        "comparator",
        "con-leche --compare",
        "con-ron --compare",
        "Lean paranoid",
        "nanoda",
        "con-leche",
        "con-ron",
    ];
    let mut headers = Vec::new();
    let mut cursor = 0usize;
    for label in labels {
        let rel = header_part[cursor..].find(label).ok_or_else(|| {
            Error::new(format!(
                "sutherland: flattened table missing header `{label}`"
            ))
        })?;
        let pos = cursor + rel;
        headers.push(String::from(label));
        cursor = pos + label.len();
    }
    let mut rest = &line[data_start..];
    let mut statuses = Vec::new();
    for _ in 0..8 {
        let trimmed = rest.trim_start();
        if trimmed.is_empty() {
            return Err(Error::new(
                "sutherland: flattened table ended before 8 status cells",
            ));
        }
        let (_, consumed) = parse_status_cell(trimmed)?;
        statuses.push(String::from(trimmed[..consumed].trim()));
        rest = &trimmed[consumed..];
    }
    Ok((headers, statuses))
}

fn parse_status_cell(s: &str) -> Result<(ParsedCell, usize)> {
    if let Some(rest) = s.strip_prefix("running") {
        let kw = s.len() - rest.len();
        if rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace()) {
            return Ok((
                ParsedCell {
                    status: Status::Pending,
                    exit_code: None,
                    ended_at: None,
                    reason: None,
                },
                kw,
            ));
        }
    }
    if let Some(rest) = s.strip_prefix("pass") {
        return parse_exit_cell(Status::Pass, rest, s.len() - rest.len());
    }
    if let Some(rest) = s.strip_prefix("reject") {
        return parse_exit_cell(Status::Reject, rest, s.len() - rest.len());
    }
    if let Some(rest) = s.strip_prefix("no verdict") {
        let kw_len = s.len() - rest.len();
        let after = rest.strip_prefix(':').unwrap_or(rest);
        let base = kw_len + (rest.len() - after.len());
        let mut search_from = 0usize;
        while let Some(rel) = after[search_from..].find(" exit ") {
            let pos = search_from + rel;
            let candidate = &after[pos + " exit ".len()..];
            if let Ok((code, ts, consumed)) = parse_exit_and_ts(candidate) {
                let end = base + pos + " exit ".len() + consumed;
                let tail_ok =
                    s[end..].is_empty() || s[end..].starts_with(|c: char| c.is_whitespace());
                if tail_ok {
                    let reason_raw = after[..pos].trim();
                    let reason_clean = reason_raw
                        .strip_suffix("(see below)")
                        .unwrap_or(reason_raw)
                        .trim();
                    let reason = if reason_clean.is_empty() {
                        None
                    } else {
                        Some(String::from(reason_clean))
                    };
                    return Ok((
                        ParsedCell {
                            status: Status::NoVerdict,
                            exit_code: Some(code),
                            ended_at: Some(ts),
                            reason,
                        },
                        end,
                    ));
                }
            }
            search_from = pos + 1;
        }
        return Err(Error::new(format!(
            "sutherland: cannot parse no-verdict cell `{s}`"
        )));
    }
    if let Some(rest) = s.strip_prefix("not run") {
        let kw = s.len() - rest.len();
        if rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace()) {
            return Ok((
                ParsedCell {
                    status: Status::NotRun,
                    exit_code: None,
                    ended_at: None,
                    reason: None,
                },
                kw,
            ));
        }
    }
    Err(Error::new(format!(
        "sutherland: unrecognized status cell `{s}`"
    )))
}

fn parse_exit_cell(status: Status, rest: &str, kw_len: usize) -> Result<(ParsedCell, usize)> {
    let after = rest.strip_prefix(" exit ").ok_or_else(|| {
        Error::new(format!(
            "sutherland: expected ' exit ' after status keyword, got `{rest}`"
        ))
    })?;
    let offset = kw_len + (rest.len() - after.len());
    let (code, ts, consumed) = parse_exit_and_ts(after)?;
    let tail = &after[consumed..];
    if !tail.is_empty() && !tail.starts_with(|c: char| c.is_whitespace()) {
        return Err(Error::new(format!(
            "sutherland: unexpected text after timestamp: `{tail}`"
        )));
    }
    Ok((
        ParsedCell {
            status,
            exit_code: Some(code),
            ended_at: Some(ts),
            reason: None,
        },
        offset + consumed,
    ))
}

fn parse_exit_and_ts(s: &str) -> Result<(i32, String, usize)> {
    let b = s.as_bytes();
    let mut i = 0usize;
    if i < b.len() && b[i] == b'-' {
        i += 1;
    }
    let d0 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == d0 {
        return Err(Error::new(format!(
            "sutherland: expected exit code in `{s}`"
        )));
    }
    let code: i32 = s[..i]
        .parse()
        .map_err(|_| Error::new(format!("sutherland: bad exit code in `{s}`")))?;
    if i + 2 > b.len() || &b[i..i + 2] != b", " {
        return Err(Error::new(format!(
            "sutherland: expected ', ' after exit code in `{s}`"
        )));
    }
    i += 2;
    let (ts, consumed) = parse_utc_timestamp(s, i)
        .ok_or_else(|| Error::new(format!("sutherland: expected UTC timestamp in `{s}`")))?;
    Ok((code, ts, i + consumed))
}

fn parse_utc_timestamp(s: &str, start: usize) -> Option<(String, usize)> {
    // Operate on bytes throughout so a non-ASCII or malformed cell can never
    // trigger a &str byte-slice panic at a non-char boundary (F4).
    let b = s.as_bytes();
    let mut i = start;
    let d0 = i;
    while i < b.len() && b[i].is_ascii_digit() && i - d0 < 2 {
        i += 1;
    }
    if i == d0 {
        return None;
    }
    let mut day_n: u32 = 0;
    for &c in &b[d0..i] {
        day_n = day_n * 10 + (c - b'0') as u32;
    }
    if i >= b.len() || b[i] != b' ' {
        return None;
    }
    i += 1;
    if i + 3 > b.len() {
        return None;
    }
    let month = match &b[i..i + 3] {
        b"Jan" => "01",
        b"Feb" => "02",
        b"Mar" => "03",
        b"Apr" => "04",
        b"May" => "05",
        b"Jun" => "06",
        b"Jul" => "07",
        b"Aug" => "08",
        b"Sep" => "09",
        b"Oct" => "10",
        b"Nov" => "11",
        b"Dec" => "12",
        _ => return None,
    };
    i += 3;
    if i >= b.len() || b[i] != b' ' {
        return None;
    }
    i += 1;
    if i + 5 > b.len()
        || b[i + 2] != b':'
        || !b[i].is_ascii_digit()
        || !b[i + 1].is_ascii_digit()
        || !b[i + 3].is_ascii_digit()
        || !b[i + 4].is_ascii_digit()
    {
        return None;
    }
    let h_n: u32 = (b[i] - b'0') as u32 * 10 + (b[i + 1] - b'0') as u32;
    let m_n: u32 = (b[i + 3] - b'0') as u32 * 10 + (b[i + 4] - b'0') as u32;
    if h_n > 23 || m_n > 59 {
        return None;
    }
    i += 5;
    if i + 4 > b.len() || &b[i..i + 4] != b" UTC" {
        return None;
    }
    i += 4;
    let normalized = format!(
        "{}-{}-{:02}T{:02}:{:02}:00Z",
        AUDIT_YEAR, month, day_n, h_n, m_n
    );
    Some((normalized, i - start))
}

fn clean_stars(text: &str) -> String {
    text.chars().filter(|c| *c != '*' && *c != '\r').collect()
}

/// Clamp a byte index down to the nearest `&str` char boundary at or below it,
/// so arbitrary prose windows can never be sliced mid-character (F4).
fn floor_char_boundary(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn extract_version(clean: &str, anchor: &str) -> Option<String> {
    let mut search_from = 0usize;
    while let Some(rel) = clean[search_from..].find(anchor) {
        let anchor_start = search_from + rel;
        let anchor_end = anchor_start + anchor.len();
        let window_end = floor_char_boundary(clean, core::cmp::min(clean.len(), anchor_end + 120));
        if anchor_end <= window_end {
            if let Some(rel_lean) = clean[anchor_end..window_end].find("(Lean v") {
                let v_start = anchor_end + rel_lean + "(Lean v".len();
                let tail = &clean[v_start..];
                let token: String = tail
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
                    .collect();
                if !token.is_empty() {
                    return Some(format!("v{token}"));
                }
            }
        }
        search_from = anchor_end;
    }
    None
}

fn extract_lean4export_version(clean: &str) -> Option<String> {
    let mut search_from = 0usize;
    while let Some(rel) = clean[search_from..].find("lean4export") {
        let start = search_from + rel;
        let end = start + "lean4export".len();
        let window_end = floor_char_boundary(clean, core::cmp::min(clean.len(), end + 300));
        if end <= window_end {
            if let Some(rel_tag) = clean[end..window_end].find("tag v") {
                let v_start = end + rel_tag + "tag v".len();
                let tail = &clean[v_start..];
                let token: String = tail
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
                    .collect();
                if !token.is_empty() {
                    return Some(format!("v{token}"));
                }
            }
        }
        search_from = end;
    }
    None
}

fn extract_gb_after(text: &str, anchor: &str) -> Option<u64> {
    let pos = text.find(anchor)? + anchor.len();
    let rest = text[pos..].trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let after = &rest[digits.len()..];
    if !after.starts_with(" GB") {
        return None;
    }
    let n: u64 = digits.parse().ok()?;
    n.checked_mul(1_000_000_000)
}

fn find_declined_message(text: &str, needle: &str) -> Option<String> {
    let idx = text.find(needle)?;
    let before = &text[..idx];
    let start = before.rfind("declined:").unwrap_or(idx);
    let tail = &text[start..];
    let mut end = tail.len();
    for pat in ["\n", "`", " :"] {
        if let Some(p) = tail.find(pat) {
            if p < end {
                end = p;
            }
        }
    }
    Some(tail[..end].trim().to_string())
}

fn parse_commas_u64(s: &str) -> Option<(u64, usize)> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut digits = String::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_digit() {
            digits.push(b as char);
            i += 1;
        } else if b == b',' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            i += 1;
        } else {
            break;
        }
    }
    if digits.is_empty() {
        return None;
    }
    let n: u64 = digits.parse().ok()?;
    Some((n, i))
}

fn extract_coverage_prose(text: &str) -> Option<CoverageProse> {
    let marker = "accepted the first ";
    let start = text.find(marker)? + marker.len();
    let tail = &text[start..];
    let (accepted_lines, consumed) = parse_commas_u64(tail)?;
    let tail = tail[consumed..].trim_start();
    let tail = tail.strip_prefix("lines")?.trim_start();
    let gb_tail = tail.strip_prefix('(')?;
    let gb_end = gb_tail.find([',', ')'])?;
    let gb_str = gb_tail[..gb_end].trim();
    let gb_digits: String = gb_str
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let after_gb = &gb_str[gb_digits.len()..];
    if !after_gb.trim_start().starts_with("GB") {
        return None;
    }
    let after_gb_comma = gb_tail[gb_end..].strip_prefix(',')?.trim_start();
    let (checked, c2) = parse_commas_u64(after_gb_comma)?;
    let after_checked = after_gb_comma[c2..].trim_start();
    let after_of = after_checked.strip_prefix("of the ")?.trim_start();
    let (total, c3) = parse_commas_u64(after_of)?;
    let after_total = after_of[c3..].trim_start();
    if !after_total.starts_with("declarations") {
        return None;
    }
    let declined_marker = "declined at ";
    let dpos = text.find(declined_marker)? + declined_marker.len();
    let (declined_lines, _) = parse_commas_u64(&text[dpos..])?;
    Some(CoverageProse {
        checked,
        total,
        accepted_lines,
        accepted_gb: String::from(gb_str),
        declined_lines,
    })
}

fn extract_uncompressed_digests(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut search_from = 0usize;
    while let Some(rel) = text[search_from..].find("uncompressed") {
        let pos = search_from + rel + "uncompressed".len();
        let rest = &text[pos..];
        let bytes = rest.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() && !bytes[i].is_ascii_alphanumeric() {
            i += 1;
        }
        let candidate = &rest[i..];
        if let Some(hex) = candidate.get(..64) {
            if hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                let next_ok =
                    candidate.len() == 64 || !candidate.as_bytes()[64].is_ascii_hexdigit();
                if next_ok {
                    let lower = hex.to_ascii_lowercase();
                    if !out.iter().any(|h| h == &lower) {
                        out.push(lower);
                    }
                }
            }
        }
        search_from = pos;
    }
    out
}

fn commas_u64(n: u64) -> String {
    let digits = format!("{n}");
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

impl Context {
    fn from_text(text: &str) -> Self {
        let clean = clean_stars(text);
        let digests = extract_uncompressed_digests(text);
        let coverage = extract_coverage_prose(text);
        let capacity_message = find_declined_message(text, "at capacity");
        let version_skew_message = find_declined_message(text, "reflexive member");
        let started_at = clean.find("they started at ").and_then(|pos| {
            parse_utc_timestamp(&clean, pos + "they started at ".len()).map(|(ts, _)| ts)
        });
        Context {
            comparator_version: extract_version(&clean, "comparator")
                .unwrap_or_else(|| String::from("unknown")),
            con_leche_version: extract_version(&clean, "con-leche")
                .unwrap_or_else(|| String::from("unknown")),
            con_ron_version: extract_version(&clean, "con-ron")
                .unwrap_or_else(|| String::from("unknown")),
            paranoid_version: extract_version(&clean, "Lean paranoid")
                .unwrap_or_else(|| String::from("unknown")),
            nanoda_version: extract_version(&clean, "nanoda")
                .unwrap_or_else(|| String::from("unknown")),
            lean4export_version: extract_lean4export_version(&clean)
                .unwrap_or_else(|| String::from("unknown")),
            capacity_message,
            version_skew_message,
            coverage,
            comparator_mem_bytes: extract_gb_after(&clean, " was using "),
            paranoid_mem_bytes: extract_gb_after(&clean, "paranoid kernel "),
            started_at,
            solution_digest: digests.first().cloned(),
            challenge_digest: digests.get(1).cloned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_ascii_timestamp_cells_do_not_panic() {
        // F4: byte slicing at non-char boundaries must not panic; these inputs
        // simply fail to parse.
        assert_eq!(parse_utc_timestamp("31 Déç 23:59 UTC", 0), None);
        assert_eq!(parse_utc_timestamp("1 éab 23:59 UTC", 0), None);
        assert_eq!(parse_utc_timestamp("31 Dec 2é:59 UTC", 0), None);
    }

    #[test]
    fn prose_window_slicing_is_char_boundary_safe() {
        // F4: a multibyte char spanning the 120-byte prose window must not
        // panic; extract_version simply returns None when no "(Lean v" token is
        // found within the (clamped) window.
        let clean: String = "comparator ".to_string() + &"é".repeat(200);
        let _ = extract_version(&clean, "comparator");
        let _ = extract_lean4export_version(&clean);
    }

    #[test]
    fn gb_multiplication_overflow_is_none() {
        // F8: 18446744074 GB * 1e9 overflows u64 and must not wrap.
        assert_eq!(
            extract_gb_after("x was using 18446744074 GB", " was using "),
            None
        );
        assert_eq!(
            extract_gb_after("x was using 105 GB", " was using "),
            Some(105_000_000_000)
        );
    }
}
