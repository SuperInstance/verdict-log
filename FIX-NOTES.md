# verdict-log — Stage-3 fix batch notes

Fix worker pass over `gln-crates/stage3/verdict-log/` addressing every confirmed
defect from the expertise-first reviews (`rev-gpu-numerics.md` and
`rev-coverage-schema.md`), plus the safe fold-in of the Stage-4 `coverage-unit`
`Ratio`/coverage arithmetic and `lint_claim` surfaces. That session held
publication. The crate was subsequently published on crates.io.

Scope: only files under this crate were modified. Review reports, scratch, other
crates, docs, and inputs were left untouched.

---

## Per-finding status

Legend: FIXED = code changed + regression test added; FIXED (no direct test) = code
changed, behavior covered by an existing test or a private-helper unit test.

### A. Integer/numeric/schema robustness (gpu-numerics)

| ID | Sev | Status | Before | After |
|---|---|---|---|---|
| VL-1 | Med | FIXED | `StatusCounts::total()` debug-panicked / release-wrapped on `pass=u64::MAX, reject=1`; parser accepted unbounded counts | `total()` uses saturating addition; `from_json_value` rejects counts whose sum exceeds `u64::MAX` (`aggregate.rs`) |
| VL-2 | Med | FIXED | `ratio_percent_tenths(u64::MAX,1)` wrapped; `CoverageTotal` accepted `checked>total` and `runs=0` | `ratio_percent_tenths` returns `None` for `total==0` or `checked>total` (`model.rs`); `CoverageTotal::from_json_value` rejects `runs==0` and `checked>total`, and requires the `percent_tenths`/`percent` keys (`aggregate.rs`) |
| VL-3 | Med-low | FIXED | `Aggregate::from_json_value` accepted internally inconsistent blocks | Added `Aggregate::validate()` (outcome↔counts/rejected/empty, unique+taxonomy-sorted causes with count≥1, sorted unique coverage rows) and called it from `from_json_value` (`aggregate.rs`) |
| VL-4 | Med-low | FIXED | Timestamp validator accepted `2026-02-31T...`, trailing garbage, bare `.`, `+99:99` | Rewrote `validate_timestamp` to a strict RFC3339 parser with calendar-valid dates, leap-year handling, `HH:MM` offset bounds, fraction digits, and full-string consumption (`model.rs`) |
| VL-5 | Low | FIXED | CheckRun parsed with only 4 keys; `timeline:null` accepted | `CheckRun::from_json_value` requires all 14 schema keys; `timeline` must be an array (null rejected); `TimelineEvent` requires `at`/`detail` (`model.rs`) |
| VL-PIPE | Low | FIXED | `println!` panicked (rc 101) on EPIPE when piped to `head -c` | CLI routes output through a locked `BufWriter` that treats `BrokenPipe` as success (`src/bin/verdict-log.rs`) |

### B. Adapters, coverage, schema (coverage-schema)

| ID | Sev | Status | Before | After |
|---|---|---|---|---|
| F1 | High | FIXED | `{}` / `{"totals":"oops"}` / `{"files":[],"totals":{}}` / `{"summary":{}}` → `pass` 0/0 | `counts_from_container` requires an object carrying at least one count key; empty summaries error like the `{}` FileReport path (`oxilean.rs`) |
| F2 | Med | FIXED | Summary with `files[]` ignored `totals` and top-level `error` | With non-empty `files[]`, a summary-level `error` is rejected, and a present `totals` block must equal the sum of per-file counts (`oxilean.rs`) |
| F3 | Med | FIXED | Summary counts masked a rejected `declarations[]` entry | A `declarations[]` list is recounted and cross-checked against **both** the `summary` and the top-level `total`/`verified`/`unsupported`/`rejected` counts; mismatch errors (`oxilean.rs`, `cross_check_declarations`) |
| F4 | Med | FIXED | `&str` byte-slicing panicked (exit 101) on non-ASCII audit text | `parse_utc_timestamp` is fully byte-based; `extract_version`/`extract_lean4export_version` clamp prose windows to char boundaries (`floor_char_boundary`); digest scan uses `get(..64)` (`sutherland.rs`) |
| F5 | Med | FIXED | Timestamp validation loose | See VL-4; schema `timestamp` now carries an RFC3339 `pattern` (`schema/*.json`) |
| F6 | Med | FIXED | Schema ↔ parser disagreed both ways | Parser now requires all schema-required keys (CheckRun 14 keys, timeline `at`/`detail`, `percent_tenths`/`percent`); schema now rejects `no_verdict` without cause, `pass`/`reject`/`pending` with cause, `not_run` with a disallowed cause, out-of-i32 exit codes, whitespace-only units, and malformed timestamps via `if/then` + `minimum`/`maximum` + `pattern` |
| F7 | Med | FIXED | Coverage sums saturated at `u64::MAX` (two valid runs → 100.0% not 50.0%) | `aggregate()` widens to `u128`, checks for overflow, and errors if a unit's summed checked/total exceeds `u64::MAX` (`aggregate.rs`) |
| F8 | Med | FIXED | `n * 1_000_000_000` unchecked (GB overflow) | `extract_gb_after` uses `checked_mul` (`sutherland.rs`) |
| F9 | Low | FIXED | OxiLean `verified+unsupported+rejected` debug-overflowed | All OxiLean count sums use `checked_add` (`oxilean.rs`) |
| F10 | Low | FIXED | Whitespace-only `unit` accepted | `Coverage::validate` rejects empty-or-whitespace-only units (`model.rs`); schema adds `minLength`/`pattern` |
| F11 | Low | FIXED | Lossy `Coverage::ratio()` returned `1.0` for `(u64::MAX-1)/u64::MAX` | Added exact `Ratio` (`src/ratio.rs`) + `Coverage::exact_ratio()` / `Coverage::percent_fixed()`; `ratio()` kept as the documented lossy view |
| F12 | Low | FIXED | Zero/partial `unsupported_reasons` drove the cause | `parse_reasons` rejects zero-count entries; `counts_from_container` requires the reason sum to equal `unsupported` (and rejects reasons when `unsupported==0`) (`oxilean.rs`) |
| F13 | Low | FIXED | `oxilean::parse("[]")` returned empty `Ok` | Empty JSON array now errors `no reports found` (`oxilean.rs`) |
| F14 | Low | FIXED | `MAX_DEPTH=64` accepted 65 nested arrays | Depth guard also applied at container entry (`json.rs`); 64 nested arrays accepted, 65 rejected |

---

## Schema changes

`schema/verdict-log.run.v1.schema.json` (still draft 2020-12, `$id` unchanged):

- `$defs.timestamp`: added an RFC3339 `pattern` that validates field shapes and
  numeric ranges (month 01-12, day 01-31, hour 00-23, minute/second 00-59,
  offset 00-23:00-59, no leap second). Calendar-date *combinations* (e.g. Feb 31)
  are enforced only by the Rust parser — JSON Schema cannot express them — and
  that residual is documented in the schema description.
- `$defs.coverage.unit` / `$defs.coverage_total.unit`: `minLength: 1` + `pattern: "\\S"`
  (reject whitespace-only unit names).
- `$defs.check_run.exit_code`: `minimum: -2147483648`, `maximum: 2147483647` (i32).
- `$defs.check_run`: added an `allOf` of `if`/`then` blocks encoding the status→cause
  invariants (`pass`/`reject`/`pending` ⇒ null cause; `no_verdict` ⇒ non-null cause
  in the allowed set; `not_run` ⇒ `not_run`/`operator_abort`/null).

`checked <= total` on `coverage_total` remains un-expressible in JSON Schema
(cross-field numeric comparison); the Rust parser is authoritative for it, and
all *emitted* fixtures already satisfy it.

## Fold-in design (from `coverage-unit`)

- `src/ratio.rs`: exact reduced `Ratio` (`new`, `fraction`, `exact`, `scaled`,
  `decimal`, `percent_scaled`, `percent_with_decimals`, `percent` (3dp),
  `percent_tenths`, …) using `u128` integer arithmetic and round-half-up. Returns
  the crate `Error` type (no external `ConvertError`).
- `src/lint.rs`: `lint_claim` + `IssueKind`/`ClaimIssue`, ported with a
  lint-internal `LintUnit` vocabulary. **The strict typed `Unit` enum was NOT
  imported into schema v1** — `verdict-log` keeps its free-string `unit` field.
- Public surface added (additive): `Ratio`, `Coverage::exact_ratio()`,
  `Coverage::percent_fixed(decimals)`, `lint::{lint_claim, IssueKind, ClaimIssue}`,
  and a CLI `lint <input>` subcommand. No existing command/output changed.
- `coverage-unit` remains unpublished and unmodified.

## Breaking / behavioral changes (internal API)

- `ratio_percent_tenths` now returns `None` (not a wrapped value) for
  `checked > total`.
- `aggregate()` now returns `Result<Aggregate>`: it accumulates coverage sums
  in `u128` and errors when a unit's summed `checked`/`total` would exceed
  `u64::MAX` (previously saturating, which distorted ratios — F7).
- `Document::aggregate()` now returns `Result<Aggregate>` and `parse_document`
  validates run-list representability, so `validate` rejects unrepresentable
  JSONL/array runs. `RunReport.checks` is now private (getter `checks()`); every
  `RunReport` is validated at construction, so `RunReport::aggregate()` is a safe
  infallible recompute. The saturating helper was **removed** — no silent
  saturation is reachable (R1).
- `CheckRun`/`TimelineEvent`/`CoverageTotal`/`StatusCounts`/`Aggregate` parsing is
  stricter (required keys, cross-field consistency). This is the intended
  schema/parser alignment; valid emitted documents are unaffected.
- The `opt_str` helper was removed (superseded by `req_opt_str`).

## New tests

- `tests/regressions.rs` (19 tests): VL-1..VL-5, F1/F2/F3/F5/F6/F7/F10/F11/F12/F13,
  R1/R2/R3, timestamp acceptance/rejection, exact-ratio con-ron 69.037% / tenths 690.
- `src/json.rs` unit test: F14 depth boundary (64 ok, 65 rejected).
- `src/adapter/sutherland.rs` unit tests: F4 non-ASCII no-panic, F8 GB overflow.
- `tests/probe.rs`: `Ratio`/`lint` export smoke (con-ron 69.037% / 690).
- Updated `tests/schema_roundtrip.rs` (`strict_validation_errors` now uses the full
  14-key shape; tamper test covers both the consistency check and the
  recompute-and-compare check) and `tests/cli.rs` (tamper message split into two
  cases).

Test counts: **56 passed** in debug, **56 passed** in release (0 failures).

## Validation performed

- `cargo test --offline` (debug): 56 passed.
- `cargo test --offline --release`: 56 passed.
- `cargo fmt --check`: clean.
- `cargo clippy --offline --all-targets -- -D warnings`: clean.
- JSON Schema (Python `jsonschema 4.19.2`, Draft 2020-12): all emitted/golden
  fixtures VALID; 7 adversarial schema-should-reject cases all REJECTED
  (no_verdict without cause, pass with cause, out-of-i32 exit, missing required
  key, null timeline, whitespace unit, malformed timestamp).
- Determinism: `emit`/`aggregate` byte-identical (sha256) across repeated runs.
- Broken pipe: `aggregate … | head -c 5` returns rc 0 (no panic, empty stderr).
- CLI spot-checks: F1/F2/F3/F13 malformed OxiLean inputs all exit 1 with clear
  errors; a non-ASCII Sutherland input exits 1 (no panic).

## Remaining risks / limits

- The Sutherland adapter is still layout-specific; the F4 fixes make it panic-free
  on malformed text but do not make it a general prose parser.
- OxiLean fixtures remain synthetic (upstream `oxilean-verify --json` schema was
  not available offline).
- `Coverage::ratio()` remains lossy `f64` by design (documented); use
  `exact_ratio()`/`percent_fixed()` for exact arithmetic.
- Free-string coverage `unit` case/plural variants still aggregate as distinct
  rows (pre-existing, documented sum-not-union caveat); only whitespace-only
  units are rejected.
- JSON Schema cannot express `checked <= total` or calendar-valid dates; the Rust
  parser is authoritative there, and the residual is documented in the schema.

## Files changed (all under `gln-crates/stage3/verdict-log/`)

- `src/model.rs`, `src/aggregate.rs`, `src/json.rs`, `src/lib.rs`
- `src/adapter/oxilean.rs`, `src/adapter/sutherland.rs`
- `src/bin/verdict-log.rs`
- `src/ratio.rs` (new), `src/lint.rs` (new)
- `schema/verdict-log.run.v1.schema.json`
- `tests/regressions.rs` (new), `tests/probe.rs` (new), `tests/schema_roundtrip.rs`,
  `tests/cli.rs`
- `README.md` (additive API/lint note)
- `logs/` (validation outputs; see `logs/emit-*.jsonl`, `logs/agg-report.json`)
- `FIX-NOTES.md` (this file)

---

## Outside-builder triage fixes (2026-12-30, ob-01 lean-audit-gate)

Source: `outside-builders/CRITIQUE-ROLLUP.md` entry ob-01 and
`outside-builders/lean-audit-gate/FINDINGS.md`. Full repro/observed table in
`stage3/review/TRIAGE-OUTSIDE.md`. Version 0.1.0 -> 0.1.1. Wire schema
`verdict-log/run/v1` unchanged; golden fixture bytes unchanged.

| ID | Sev | Status | Change |
|---|---|---|---|
| F9 | Low/nit | FIXED | `TimelineEvent::with_detail` / `with_at`; `CheckRun::new` + `pass`/`reject`/`no_verdict` constructors; `Default` still available. |
| F11 | Low | FIXED | Optional `extensions` JSON-object slot on `CheckRun` and `RunReport` (`RunReport::with_extensions`/`extensions()`), omitted when `None` so existing records stay byte-identical; non-object rejected; unknown top-level keys still rejected. Added zero-dep SHA-256 `sha256_hex`/`artifact_digest_sha256` (NIST vectors) for `artifact_digest`. Schema adds optional `extensions` object at check_run and report level. |

`CheckRun` gained a public `extensions: Option<Json>` field; struct-literal
users must set it (or use `..CheckRun::default()` / the new constructors).
Tests 56 -> 60 (new `tests/outside_triage.rs` 3 + `src/digest.rs` 1). Golden
`emit`/`aggregate` bytes and hashes unchanged.

## Residual reverify fixes (R1–R5)

Follow-up pass against `rev-coverage-schema-reverify.md` (G1 FAIL: 2 Medium + 3 Low).

| ID | Sev | Status | Fix |
|---|---|---|---|
| R1 | Med | FIXED | Removed the internal `aggregate_saturating` helper entirely. `Document::aggregate()` now returns `Result<Aggregate>`; `parse_document` validates run-list representability (`aggregate(&runs)?`) on all three `Runs` paths, so `validate` exits 1 on unrepresentable JSONL/array runs; `RunReport.checks` is now **private** (getter `checks()`), and `RunReport::aggregate()` is a safe infallible recompute of a validated report (`codec.rs`, `aggregate.rs`, `bin/verdict-log.rs`) |
| R2 | Med | FIXED | Extracted `cross_check_declarations` and applied it to the top-level `total`/`verified`/`unsupported`/`rejected` counts branch as well as the `summary` branch, so a rejected `declarations[]` entry can no longer be masked (`oxilean.rs`) |
| R3 | Low | FIXED | Tightened the schema `timestamp` `pattern` to range-check month/day/hour/minute/second and offset (`(0[1-9]|1[0-2])-…`, `([01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]`, offset `([01][0-9]|2[0-3]):[0-5][0-9]`), so `+99:99`, month 99, hour 99, and leap-second `:60` are schema-rejected in agreement with the parser; added a `coverage_total` description documenting the `checked <= total` parser-only invariant (`schema/*.json`) |
| R4 | Low | FIXED | README/RESULTS updated to 56 tests, the `lint` CLI, and the new `src/ratio.rs`/`src/lint.rs`/`tests/regressions.rs`/`tests/probe.rs`/`FIX-NOTES.md` files; FIX-NOTES F3/F7/timestamp/F6 claims corrected to match the residuals |
| R5 | Low | FIXED | `Coverage::percent_fixed` doc now notes `None` for `total==0`, `decimals > MAX_DECIMALS`, or integer overflow (`model.rs`) |

New regression tests: `tests/regressions.rs::document_and_report_reject_unrepresentable_runs` (R1),
`::oxilean_top_level_counts_contradict_declarations_errors` (R2),
`::schema_timestamp_pattern_tightens_ranges` (R3). Test totals: **56 debug / 56 release**.

Re-verified: `cargo test` debug + release (56/56), `cargo fmt --check` clean,
`cargo clippy --offline --all-targets -- -D warnings` clean, `--no-default-features`
lib builds, JSON Schema validation (all emitted docs VALID; the R3 timestamp
cases `+99:99`/month-99/leap-60 now schema-REJECTED), determinism byte-identical,
broken-pipe rc 0. Con-ron 69.037% / tenths 690 and all goldens unchanged.
