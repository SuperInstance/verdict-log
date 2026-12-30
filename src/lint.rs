//! Numeric-claim linting (folded from the Stage-4 `coverage-unit` prototype).
//!
//! `lint_claim` inspects one claim string and reports structural problems that
//! make a numeric claim unsafe to compare: a percentage without a denominator, a
//! claim with no unit, missing date/digest/evidence label, a ratio whose
//! numerator and denominator units conflict, or precision that integer
//! arithmetic cannot support.
//!
//! It is deliberately conservative and lexical: it does not judge whether a
//! number is true, only whether the claim carries the metadata and typed
//! denominator needed to be checkable. Text with no numeric token yields no
//! issues.
//!
//! The unit vocabulary here is *internal to the linter* and deliberately wider
//! than the strict typed `Unit` enum (e.g. `MiB`, `seconds`, `theorems`) so
//! ordinary claim prose is not flagged for lacking a unit. It is never used to
//! change the free-string `unit` field of the `verdict-log/run/v1` schema.

use crate::json::Json;
use crate::ratio::Ratio;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

/// The kind of problem found in a numeric claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IssueKind {
    /// A percentage (`%`) has no explicit denominator (`a / b` or `a of b`).
    MissingDenominator,
    /// The claim has numeric tokens but no recognized unit (e.g. `69% checked`).
    MissingUnit,
    /// No `YYYY-MM-DD` (or ISO timestamp) date is present.
    MissingDate,
    /// No full `sha256:<64 hex>` digest is present.
    MissingDigest,
    /// No evidence label such as `[measured]` / `[unverified]` is present.
    MissingLabel,
    /// A ratio numerator and denominator carry different units.
    ConflictingUnit,
    /// Precision is unsupported: >3 percent decimals, >6 plain decimals, a
    /// fractional discrete count, or a percentage that disagrees with its
    /// fraction at the stated precision.
    UnsupportedPrecision,
}

impl IssueKind {
    /// All issue kinds in canonical reporting order.
    pub const ALL: [IssueKind; 7] = [
        IssueKind::MissingDenominator,
        IssueKind::MissingUnit,
        IssueKind::MissingDate,
        IssueKind::MissingDigest,
        IssueKind::MissingLabel,
        IssueKind::ConflictingUnit,
        IssueKind::UnsupportedPrecision,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            IssueKind::MissingDenominator => "missing_denominator",
            IssueKind::MissingUnit => "missing_unit",
            IssueKind::MissingDate => "missing_date",
            IssueKind::MissingDigest => "missing_digest",
            IssueKind::MissingLabel => "missing_label",
            IssueKind::ConflictingUnit => "conflicting_unit",
            IssueKind::UnsupportedPrecision => "unsupported_precision",
        }
    }
}

impl fmt::Display for IssueKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One finding from `lint_claim`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimIssue {
    pub kind: IssueKind,
    pub detail: String,
}

impl ClaimIssue {
    pub fn new(kind: IssueKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    pub fn kind(&self) -> IssueKind {
        self.kind
    }

    pub fn detail(&self) -> &str {
        &self.detail
    }

    /// Canonical compact JSON object: `{"kind":"..","detail":".."}`.
    pub fn to_json(&self) -> String {
        Json::obj(vec![
            ("kind", Json::Str(String::from(self.kind.as_str()))),
            ("detail", Json::Str(self.detail.clone())),
        ])
        .to_compact()
    }
}

const MAX_PERCENT_DECIMALS: usize = 3;
const MAX_PLAIN_DECIMALS: usize = 6;

/// Internal-only unit vocabulary for the linter (never exported, never used to
/// alter the free-string `unit` wire field).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum LintUnit {
    Decl,
    Line,
    Byte,
    Clause,
    PropDef,
    Atom,
    Obligation,
    Window,
    Arena,
    Entry,
    Other,
}

impl fmt::Display for LintUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            LintUnit::Decl => "declarations",
            LintUnit::Line => "lines",
            LintUnit::Byte => "bytes",
            LintUnit::Clause => "clauses",
            LintUnit::PropDef => "prop_defs",
            LintUnit::Atom => "atoms",
            LintUnit::Obligation => "obligations",
            LintUnit::Window => "windows",
            LintUnit::Arena => "arenas",
            LintUnit::Entry => "entries",
            LintUnit::Other => "other",
        })
    }
}

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

fn is_digit(b: u8) -> bool {
    b.is_ascii_digit()
}

fn is_hex(b: u8) -> bool {
    b.is_ascii_hexdigit()
}

/// Lowercase an ASCII word byte-slice into a `String`.
fn ascii_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len());
    for &b in bytes {
        s.push((b as char).to_ascii_lowercase());
    }
    s
}

struct Prep {
    sanitized: Vec<u8>,
    has_date: bool,
    has_digest: bool,
    has_label: bool,
}

fn prepare(text: &str) -> Prep {
    let bytes = text.as_bytes();
    let mut san = bytes.to_vec();
    let mut has_date = false;
    let mut has_digest = false;

    // Blank date / ISO timestamp spans so their digits are not claim numbers.
    let mut i = 0;
    while i + 10 <= bytes.len() {
        let date_shape = bytes[i..i + 4].iter().all(|&b| is_digit(b))
            && bytes[i + 4] == b'-'
            && bytes[i + 5..i + 7].iter().all(|&b| is_digit(b))
            && bytes[i + 7] == b'-'
            && bytes[i + 8..i + 10].iter().all(|&b| is_digit(b));
        if date_shape {
            let month = (bytes[i + 5] - b'0') * 10 + (bytes[i + 6] - b'0');
            let day = (bytes[i + 8] - b'0') * 10 + (bytes[i + 9] - b'0');
            let boundary = (i == 0 || !is_digit(bytes[i - 1]))
                && (i + 10 >= bytes.len() || !is_digit(bytes[i + 10]));
            if boundary && (1..=12).contains(&month) && (1..=31).contains(&day) {
                has_date = true;
                let mut j = i + 10;
                if j < bytes.len() && (bytes[j] == b'T' || bytes[j] == b't') {
                    j += 1;
                    while j < bytes.len()
                        && (is_digit(bytes[j]) || bytes[j] == b':' || bytes[j] == b'.')
                    {
                        j += 1;
                    }
                    if j < bytes.len() && (bytes[j] == b'Z' || bytes[j] == b'z') {
                        j += 1;
                    } else if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
                        let save = j;
                        j += 1;
                        let mut digits = 0usize;
                        while j < bytes.len() && (is_digit(bytes[j]) || bytes[j] == b':') {
                            if is_digit(bytes[j]) {
                                digits += 1;
                            }
                            j += 1;
                        }
                        if digits == 0 {
                            j = save;
                        }
                    }
                }
                for b in &mut san[i..j] {
                    *b = b' ';
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }

    // Blank full sha256 digests.
    let mut i = 0;
    while i + 7 + 64 <= bytes.len() {
        if bytes[i..i + 7].eq_ignore_ascii_case(b"sha256:")
            && bytes[i + 7..i + 71].iter().all(|&b| is_hex(b))
        {
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphabetic();
            if prev_ok {
                has_digest = true;
                for b in &mut san[i..i + 71] {
                    *b = b' ';
                }
                i += 71;
                continue;
            }
        }
        i += 1;
    }

    // Recognize evidence labels inside [...] anywhere in the original text.
    let mut has_label = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(rel) = bytes[i + 1..].iter().position(|&b| b == b']') {
                let end = i + 1 + rel;
                let inner = &text[i + 1..end];
                let found = inner.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| {
                    matches!(
                        w.to_ascii_lowercase().as_str(),
                        "proved"
                            | "measured"
                            | "design"
                            | "inferred"
                            | "unverified"
                            | "speculation"
                    )
                });
                if found {
                    has_label = true;
                    break;
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }

    Prep {
        sanitized: san,
        has_date,
        has_digest,
        has_label,
    }
}

fn lint_unit(word: &str) -> Option<LintUnit> {
    match word {
        "decl" | "decls" | "declaration" | "declarations" => Some(LintUnit::Decl),
        "line" | "lines" => Some(LintUnit::Line),
        "byte" | "bytes" | "kb" | "kib" | "mb" | "mib" | "gb" | "gib" | "tb" | "tib" => {
            Some(LintUnit::Byte)
        }
        "clause" | "clauses" => Some(LintUnit::Clause),
        "prop" | "props" | "propdef" | "propdefs" | "prop_def" | "prop_defs" | "prop-valued"
        | "prop_valued" => Some(LintUnit::PropDef),
        "atom" | "atoms" => Some(LintUnit::Atom),
        "obligation" | "obligations" => Some(LintUnit::Obligation),
        "window" | "windows" => Some(LintUnit::Window),
        "arena" | "arenas" => Some(LintUnit::Arena),
        "entry" | "entries" | "record" | "records" | "file" | "files" | "item" | "items" => {
            Some(LintUnit::Entry)
        }
        "other" | "unknown" | "untyped" | "theorem" | "theorems" | "lemma" | "lemmas"
        | "definition" | "definitions" | "defs" | "goal" | "goals" | "second" | "seconds"
        | "sec" | "secs" | "ms" | "millisecond" | "milliseconds" | "nanosecond" | "nanoseconds"
        | "ns" => Some(LintUnit::Other),
        _ => None,
    }
}

/// Read a word at `pos` (skipping whitespace first). A word is one or more ASCII
/// alphanumeric/underscore/hyphen bytes. Returns the lowercase word and end offset.
fn word_at(bytes: &[u8], pos: usize) -> Option<(String, usize)> {
    let mut p = pos;
    while p < bytes.len() && is_space(bytes[p]) {
        p += 1;
    }
    let start = p;
    while p < bytes.len()
        && (bytes[p].is_ascii_alphanumeric() || bytes[p] == b'_' || bytes[p] == b'-')
    {
        p += 1;
    }
    if p == start {
        return None;
    }
    let word = ascii_lower(&bytes[start..p]);
    Some((word, p))
}

fn peek_unit(bytes: &[u8], pos: usize) -> Option<(LintUnit, usize)> {
    let (word, end) = word_at(bytes, pos)?;
    if let Some(unit) = lint_unit(&word) {
        return Some((unit, end));
    }
    if word == "proof" {
        if let Some((second, second_end)) = word_at(bytes, end) {
            if let Some(unit) = lint_unit(&second) {
                if unit == LintUnit::Obligation {
                    return Some((unit, second_end));
                }
            }
        }
    }
    None
}

fn any_unit_word(bytes: &[u8]) -> bool {
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
            {
                i += 1;
            }
            let word = ascii_lower(&bytes[start..i]);
            if lint_unit(&word).is_some() {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

#[derive(Clone, Debug)]
struct NumTok {
    start: usize,
    end: usize,
    int_value: Option<u64>,
    frac_digits: usize,
    is_percent: bool,
    percent_scaled: Option<u64>,
    attached_unit: Option<LintUnit>,
    is_density: bool,
}

fn parse_tokens(bytes: &[u8]) -> Vec<NumTok> {
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let prev_ident = i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if !is_digit(bytes[i]) || prev_ident || (i > 0 && bytes[i - 1] == b'.') {
            i += 1;
            continue;
        }
        let start = i;
        let mut j = i;
        let mut int_digits = String::new();
        while j < bytes.len() {
            if is_digit(bytes[j]) {
                int_digits.push(bytes[j] as char);
                j += 1;
            } else if bytes[j] == b',' && j + 1 < bytes.len() && is_digit(bytes[j + 1]) {
                j += 1;
            } else {
                break;
            }
        }
        let mut frac_digits = 0usize;
        let mut frac_part: u128 = 0;
        if j + 1 < bytes.len() && bytes[j] == b'.' && is_digit(bytes[j + 1]) {
            j += 1;
            while j < bytes.len() && is_digit(bytes[j]) {
                if frac_digits < MAX_PERCENT_DECIMALS {
                    frac_part = frac_part * 10 + (bytes[j] - b'0') as u128;
                }
                frac_digits += 1;
                j += 1;
            }
        }
        let int_u128 = int_digits.parse::<u128>().ok();
        let int_value = if frac_digits == 0 {
            int_u128.and_then(|v| u64::try_from(v).ok())
        } else {
            None
        };

        let mut tok = NumTok {
            start,
            end: j,
            int_value,
            frac_digits,
            is_percent: false,
            percent_scaled: None,
            attached_unit: None,
            is_density: false,
        };

        let mut p = j;
        while p < bytes.len() && is_space(bytes[p]) {
            p += 1;
        }
        if p < bytes.len() && bytes[p] == b'%' {
            tok.is_percent = true;
            if frac_digits <= MAX_PERCENT_DECIMALS {
                if let Some(iv) = int_u128 {
                    let scale = 10u128.pow(frac_digits as u32);
                    let scaled = iv.saturating_mul(scale).saturating_add(frac_part);
                    if let Ok(v) = u64::try_from(scaled) {
                        tok.percent_scaled = Some(v);
                    }
                }
            }
            j = p + 1;
            tokens.push(tok);
            i = j;
            continue;
        }

        if let Some((u1, after1)) = peek_unit(bytes, j) {
            let mut q = after1;
            while q < bytes.len() && is_space(bytes[q]) {
                q += 1;
            }
            let density = if q < bytes.len() && bytes[q] == b'/' {
                peek_unit(bytes, q + 1).is_some()
            } else if let Some((w, wend)) = word_at(bytes, q) {
                w == "per" && peek_unit(bytes, wend).is_some()
            } else {
                false
            };
            tok.attached_unit = Some(u1);
            tok.is_density = density;
        }
        tokens.push(tok);
        i = j;
    }
    tokens
}

fn trim_space(mut s: &[u8]) -> &[u8] {
    while let Some((&b, rest)) = s.split_first() {
        if is_space(b) {
            s = rest;
        } else {
            break;
        }
    }
    while let Some((&b, rest)) = s.split_last() {
        if is_space(b) {
            s = rest;
        } else {
            break;
        }
    }
    s
}

fn is_single_unit_word(left: &[u8]) -> bool {
    if left.is_empty() {
        return true;
    }
    if !left
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return false;
    }
    let word = ascii_lower(left);
    lint_unit(&word).is_some()
}

fn words_with_spans(s: &[u8]) -> Vec<(String, usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        if s[i].is_ascii_alphabetic() || s[i] == b'_' {
            let start = i;
            i += 1;
            while i < s.len() && (s[i].is_ascii_alphanumeric() || s[i] == b'_' || s[i] == b'-') {
                i += 1;
            }
            let word = ascii_lower(&s[start..i]);
            out.push((word, start, i));
        } else {
            i += 1;
        }
    }
    out
}

fn is_fraction_separator(between: &[u8]) -> bool {
    if let Some(pos) = between.iter().position(|&b| b == b'/') {
        let left = trim_space(&between[..pos]);
        let right = trim_space(&between[pos + 1..]);
        if right.is_empty() && is_single_unit_word(left) {
            return true;
        }
        return false;
    }
    let words = words_with_spans(between);
    if let Some((last, _, last_end)) = words.last() {
        if last == "of" && trim_space(&between[*last_end..]).is_empty() {
            let left = &words[..words.len() - 1];
            let non_filler: Vec<&str> = left
                .iter()
                .map(|(w, _, _)| w.as_str())
                .filter(|w| *w != "out")
                .collect();
            return match non_filler.len() {
                0 => true,
                1 => lint_unit(non_filler[0]).is_some(),
                _ => false,
            };
        }
    }
    false
}

/// Lint one numeric claim string. Returns issues in canonical order:
/// missing denominator, missing unit, missing date, missing digest, missing label,
/// conflicted ratios, unsupported precision. Returns an empty vector when the text
/// contains no numeric claim (or when a claim is complete).
pub fn lint_claim(text: &str) -> Vec<ClaimIssue> {
    let prep = prepare(text);
    let bytes = &prep.sanitized;
    let tokens = parse_tokens(bytes);
    if tokens.is_empty() {
        return Vec::new();
    }

    let mut has_denominator = false;
    let mut fraction_parts = vec![false; tokens.len()];
    let mut fraction_for_match: Option<(u64, u64)> = None;
    let mut conflicts: Vec<ClaimIssue> = Vec::new();

    for idx in 0..tokens.len() {
        if idx + 1 >= tokens.len() {
            break;
        }
        let a = &tokens[idx];
        let b = &tokens[idx + 1];
        if !is_fraction_separator(&bytes[a.end..b.start]) {
            continue;
        }
        has_denominator = true;
        fraction_parts[idx] = true;
        fraction_parts[idx + 1] = true;
        if let (Some(ua), Some(ub)) = (a.attached_unit, b.attached_unit) {
            if ua != ub {
                conflicts.push(ClaimIssue::new(
                    IssueKind::ConflictingUnit,
                    format!("ratio numerator is in {ua} but denominator is in {ub}"),
                ));
            }
        }
        if fraction_for_match.is_none() && !a.is_percent && !b.is_percent {
            if let (Some(av), Some(bv)) = (a.int_value, b.int_value) {
                if bv != 0 {
                    fraction_for_match = Some((av, bv));
                }
            }
        }
    }

    let mut precision: Vec<ClaimIssue> = Vec::new();
    let first_percent = tokens.iter().find(|t| t.is_percent);
    for (i, t) in tokens.iter().enumerate() {
        if t.is_percent {
            if t.frac_digits > MAX_PERCENT_DECIMALS {
                precision.push(ClaimIssue::new(
                    IssueKind::UnsupportedPrecision,
                    format!(
                        "percentage has {} decimal places; max supported is {}",
                        t.frac_digits, MAX_PERCENT_DECIMALS
                    ),
                ));
            }
        } else if t.frac_digits > 0 {
            if t.is_density {
                if t.frac_digits > MAX_PLAIN_DECIMALS {
                    precision.push(ClaimIssue::new(
                        IssueKind::UnsupportedPrecision,
                        format!(
                            "density has {} decimal places; max supported is {}",
                            t.frac_digits, MAX_PLAIN_DECIMALS
                        ),
                    ));
                }
            } else if fraction_parts.get(i).copied().unwrap_or(false) || t.attached_unit.is_some() {
                precision.push(ClaimIssue::new(
                    IssueKind::UnsupportedPrecision,
                    format!(
                        "discrete count {} has a fractional value",
                        &text[t.start..t.end]
                    ),
                ));
            } else if t.frac_digits > MAX_PLAIN_DECIMALS {
                precision.push(ClaimIssue::new(
                    IssueKind::UnsupportedPrecision,
                    format!(
                        "number has {} decimal places; max supported is {}",
                        t.frac_digits, MAX_PLAIN_DECIMALS
                    ),
                ));
            }
        }
    }

    if let (Some((av, bv)), Some(p)) = (fraction_for_match, first_percent) {
        if p.frac_digits <= MAX_PERCENT_DECIMALS {
            if let Some(stated) = p.percent_scaled {
                if let Ok(ratio) = Ratio::new(av, bv) {
                    if let Ok(expected) = ratio.percent_scaled(p.frac_digits as u8) {
                        if expected != stated {
                            let expected_str = ratio
                                .percent_with_decimals(p.frac_digits as u8)
                                .unwrap_or_else(|_| "?".to_string());
                            precision.push(ClaimIssue::new(
                                IssueKind::UnsupportedPrecision,
                                format!(
                                    "stated percentage does not match {}/{} rounded to {} decimal(s): expected {}",
                                    av, bv, p.frac_digits, expected_str
                                ),
                            ));
                        }
                    }
                }
            }
        }
    }

    let any_percent = tokens.iter().any(|t| t.is_percent);
    let any_unit = tokens.iter().any(|t| t.attached_unit.is_some()) || any_unit_word(bytes);

    let mut issues = Vec::new();
    if any_percent && !has_denominator {
        issues.push(ClaimIssue::new(
            IssueKind::MissingDenominator,
            "percentage claim has no explicit denominator or baseline (expected a/b or a of b)",
        ));
    }
    if !any_unit {
        issues.push(ClaimIssue::new(
            IssueKind::MissingUnit,
            "numeric claim has no recognized unit (e.g. declarations, lines, bytes, clauses)",
        ));
    }
    if !prep.has_date {
        issues.push(ClaimIssue::new(
            IssueKind::MissingDate,
            "claim has no date (expected YYYY-MM-DD or ISO timestamp)",
        ));
    }
    if !prep.has_digest {
        issues.push(ClaimIssue::new(
            IssueKind::MissingDigest,
            "claim has no full digest (expected sha256:<64 hex>)",
        ));
    }
    if !prep.has_label {
        issues.push(ClaimIssue::new(
            IssueKind::MissingLabel,
            "claim has no evidence label (expected [proved]/[measured]/[design]/[inferred]/[unverified]/[speculation])",
        ));
    }
    issues.extend(conflicts);
    issues.extend(precision);
    issues
}
