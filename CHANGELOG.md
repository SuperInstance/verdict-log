# Changelog

All notable changes to `verdict-log` are recorded here. Format loosely follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). The crate is published
on crates.io. Claims are labelled `[proved]`,
`[measured]`, `[design]`, `[inferred]`, `[unverified]`.

## [0.1.5] - 2027-01-01

### Changed
- RESULTS.md, CHANGELOG.md, and FIX-NOTES.md: present-tense "not published" /
  `publish = false` claims are corrected. The crate was subsequently published
  on crates.io. Dated 0.1.0 changelog history is unchanged. The prototype-session
  MSRV 1.85 unverified note stays as history of that session. No code change.

## [0.1.3] - 2026-12-30

### Changed
- Metadata only: add `repository` (GitHub) and `homepage` (crates.io) links; no code changes.

## [0.1.2] - 2026-12-30

### Changed
- Metadata only: added `documentation = "https://docs.rs/verdict-log"` to Cargo.toml so
  docs.rs is linked from crates.io (the 0.1.x crates were published before the
  documentation metadata convention). No code or behaviour change.

## [0.1.1] - 2026-12-30

Outside-builder triage fixes (lean-audit-gate ob-01; F9/F11). Wire schema id stays
`verdict-log/run/v1`; golden fixture bytes are unchanged (`extensions` is omitted
when absent).

### Added

- Construction ergonomics (F9): `TimelineEvent::with_detail` / `with_at`;
  `CheckRun::new(check, tool, tool_version, status)` plus `pass`, `reject`,
  `no_verdict(check, tool, tool_version, cause)` convenience constructors. [proved]
- Optional `extensions` JSON-object slot at CheckRun and RunReport level (F11).
  Emitted only when present; parsed/validated as an object (null/scalars rejected);
  unknown top-level keys are still rejected. `RunReport::with_extensions`,
  `RunReport::extensions()`; JSON Schema updated with the optional property. [proved]
- Zero-dependency SHA-256 helper (F11): `digest::sha256_hex` and
  `digest::artifact_digest_sha256` returning `sha256:<64 hex>`, re-exported at
  crate root, with NIST test vectors. [proved]

### Tests

New `tests/outside_triage.rs` (3 tests) + `src/digest.rs` unit test. Total tests
56 -> 60 in debug and release. [proved]

### Limitations

- `extensions` is a single opaque object by design (no arbitrary extra top-level
  keys); the schema remains strict outside it.
- The SHA-256 helper is not constant-time and is not an attestation/signing layer;
  `artifact_digest` still accepts any caller-provided algorithm string.
- `CheckRun::new` does not validate immediately; `validate()` / `RunReport::new`
  enforce status/cause invariants before emit.

## [0.1.0] - 2026-12-30

Stage-3 release candidate after review fixes, independent re-verification (G1
READY with Low residuals only), Stage-4 `coverage-unit` fold-in, and G2
independent checks PASS (schema validation 30/30, deterministic hashes 11/11).
Publication remains held pending G4 user go.

### Added

- Exact integer coverage arithmetic (folded from `coverage-unit`): `Ratio`
  (`src/ratio.rs`), `Coverage::exact_ratio()`, `Coverage::percent_fixed(decimals)`,
  `Coverage::percent_tenths()`, round-half-up `u128` arithmetic. [proved]
- Numeric-claim linting (`src/lint.rs`): `lint_claim`, `IssueKind`, `ClaimIssue`,
  and CLI `verdict-log lint <input>`. [proved]
- Stricter JSON Schema `verdict-log/run/v1`: RFC3339 `timestamp` range pattern,
  `unit` `minLength`/`pattern`, `exit_code` i32 bounds, status→cause `if`/`then`
  invariants, and a `coverage_total` description for the parser-only
  `checked <= total` invariant. [proved]
- New regression/probe tests (`tests/regressions.rs`, `tests/probe.rs`); tests grew
  from 32 to **56** (6+0+8+3+5+8+1+19+6), debug and release. [proved]

### Fixed

- gpu-numerics findings: VL-1 `StatusCounts::total()` overflow/wrap,
  VL-2 `ratio_percent_tenths`/`CoverageTotal` overflow and unchecked
  `checked > total`/`runs == 0`, VL-3 inconsistent `Aggregate`
  (`Aggregate::validate()`), VL-4 loose timestamp validation (strict RFC3339
  parser), VL-5 parser leniency vs required 14 keys/`timeline`, VL-PIPE
  broken-pipe panic (rc 101 → rc 0). [measured]
- coverage-schema findings: F1 empty/malformed OxiLean summary becoming a passing
  0/0 run; F2 summary ignoring totals/error; F3 `declarations[]` contradictions
  masked; F4 Sutherland UTF-8 slicing panics; F5 timestamp validator; F6
  schema↔parser mismatch; F7 aggregate coverage saturation; F8 GB multiplication
  overflow; F9–F14 (checked sums, whitespace units, lossy ratio exact helpers,
  unsupported reasons, empty array, depth boundary). [measured]
- Coverage-schema re-verification R1–R5: removed `aggregate_saturating`,
  `Document::aggregate()` returns `Result`, `parse_document` validates
  representability, `RunReport.checks` private with getter; OxiLean top-level
  counts cross-checked; schema timestamp ranges tightened; docs updated;
  `percent_fixed` doc corrected. [measured]

### Changed (breaking for library/API callers; no wire-schema break)

- `ratio_percent_tenths` now returns `Option<u64>` (`None` for `total == 0` or
  `checked > total`) instead of a wrapped value. [proved; source `src/model.rs`]
- `aggregate()` now returns `Result<Aggregate>`, accumulating coverage sums in
  `u128` and erroring on `u64` overflow; the internal saturating helper was
  removed. `Document::aggregate()` also returns `Result<Aggregate>`.
  `RunReport.checks` is private (`checks()` getter); `RunReport::aggregate()` is
  an infallible recompute of a validated report. [proved; source/FIX-NOTES R1]
- `CheckRun`/`TimelineEvent`/`CoverageTotal`/`StatusCounts`/`Aggregate` parsing is
  stricter (required keys and cross-field consistency). Valid emitted documents are
  unaffected. [proved]
- **`Coverage::ratio()` signature was not changed.** It remains
  `pub fn ratio(&self) -> Option<f64>` (documented lossy convenience view) in the
  current source and in the pre-fix readiness checkout; exact arithmetic is
  available via `exact_ratio()`/`percent_fixed()`. The TRIAGE remark that a
  `ratio()` signature change would be breaking was a fold-in design caution, not an
  applied change. [proved; `src/model.rs:241`, readiness checkout `model.rs:202`]
- Wire format/schema id unchanged (`verdict-log/run/v1`); golden fixtures
  byte-identical. [proved; G2 s3-06]

### Baselines

- con-ron coverage **1,598,150 / 2,314,919 = 69.037%** (`percent_tenths` 690,
  string `"69.0%"`); aggregate (sum over 2 runs) **3,196,300 / 4,629,838 = 69.0%**.
  [measured; G2 s3-04]
- 8-check golden: 5 pass / 1 pending / 2 no_verdict / 0 reject, outcome
  `incomplete` (capacity ×2); values unchanged. [measured]
- Golden hashes unchanged: `cee9f0a1…`, `93269b39…`, `85758977…`, `e02c86b9…`.
  [proved; G2 s3-06]
- Tests: 32 → 56. [proved]

### Limitations

Feb-31 calendar dates and `checked <= total` are parser-only (JSON Schema cannot
express them); the schema has no `u64` maximum on integer counters [R3,
gpu-numerics re-verify]; standalone `Aggregate::validate` accepts a few impossible
combinations [R2, gpu-numerics re-verify];
`Coverage::ratio()` is lossy `f64`; Sutherland adapter is layout-specific;
OxiLean fixtures are synthetic; free-string `unit` case/plural variants aggregate
as distinct rows; MSRV 1.85 declared but only rustc/cargo 1.99.1 tested
[unverified]. A `pass` is a named tool's acceptance over named coverage, never a
proof-truth verdict.
