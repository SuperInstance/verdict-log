# verdict-log

Schema-first, zero-external-dependency Rust crate for **cross-checker verification-run records**
(schema identifier: `verdict-log/run/v1`), with a tiny reference implementation, adapters,
golden fixtures and a reference CLI.

- External dependencies: **0** (`Cargo.toml` has an empty `[dependencies]` section).
- Safety: `#![forbid(unsafe_code)]` in the library and binary.
- Platform: library is `no_std` + `alloc` (`--no-default-features`); the default
  `std` feature enables the reference CLI. Built and tested with rustc/cargo 1.99.1 (edition 2024,
  `rust-version = "1.85"`).
- Schema: documented below and in `schema/verdict-log.run.v1.schema.json` (JSON Schema draft 2020-12,
  `$id = "verdict-log/run/v1"`).

## What this is

`verdict-log` is the **cross-checker run-report layer**: it records *what* was checked, *by which
tool and version*, over *what coverage*, *how the run ended*, and *why a run produced no verdict*. It exists
because the published audit of a large Lean artifact (Sutherland, gln, 2026-12-29) is a set of eight
heterogeneous checks reported as "5 of 8 checks passed; 1 still running (comparator); 2 gave no verdict (the
export is too large for con-ron). Nothing has been rejected." No per-checker schema can express that run
report, its coverage, or its three different reasons for *no verdict*.

The golden input is that real 8-check table, encoded in
`fixtures/verdict-log.sutherland-8check.jsonl` / `.report.json`:

| outcome | pass | reject | no_verdict | pending | not_run | no-verdict causes | coverage |
|---|---|---|---|---|---|---|---|
| `incomplete` | 5 | 0 | 2 | 1 | 0 | Capacity × 2 | 1,598,150 / 2,314,919 declarations = 69.0% per con-ron row |

## Non-goals (read these first)

1. **Not proof truth.** A `pass` means a named tool accepted a named artifact over a named coverage.
   It never implies that a theorem is true, or that a statement means what its name suggests.
2. **Not per-declaration verdict checking.** OxiLean (`oxilean-verify`) and the Lean kernels own
   per-declaration verdicts. `verdict-log` aggregates *runs*.
3. **Not an attestation envelope or signing layer.** There are no signatures, keys, transparency logs or
   timestamps authorities here. Wrap or sign the emitted records with in-toto/DSSE (or similar) externally.
4. **Adapters depend on external formats.** The Sutherland adapter targets the published audit layout
   (markdown table or flattened text dump); the OxiLean adapter targets a **realistic synthetic**
   FileReport/Summary fixture modeled on OxiLean's documented semantics. Neither adapter is a contract that
   those external formats will not change.
5. **Not a general JSON library.** The hand-rolled parser implements a documented JSON subset: objects,
   arrays, strings (full escapes including UTF-16 surrogate pairs), booleans, null and **exact integers**.
   Floating-point numbers and exponents are rejected on purpose; ratios are reported as
   `percent_tenths` integers and a decimal string.
6. **No Langlands branding and no dependency on the artifact.** The crate stands alone; test vectors are
   copied audit text (Apache-2.0 artifact / public audit page) and synthetic fixtures.

## Quick start

```sh
cargo build
cargo test                      # debug: 60 tests
cargo test --release            # release: 60 tests
cargo build --no-default-features   # no_std + alloc library

# Encode the real 8-check audit table from either source text (identical output):
./target/debug/verdict-log emit --from sutherland fixtures/sutherland-audit.md
./target/debug/verdict-log emit --from sutherland fixtures/sutherland-recheck.txt

# Manifest-friendly report JSON (pretty), or human summary:
./target/debug/verdict-log emit --from sutherland --report fixtures/sutherland-audit.md
./target/debug/verdict-log aggregate --text fixtures/verdict-log.sutherland-8check.jsonl
# outcome: incomplete
# checks: 8 (pass=5 reject=0 no_verdict=2 pending=1 not_run=0)
# no_verdict_causes: capacity=2
# coverage[declarations]: 3,196,300/4,629,838 (69.0%) across 2 run(s)

# Pipeline: extended = 8 table checks + 2 supplementary v4.36.0 version-skew runs
./target/debug/verdict-log emit --from sutherland-extended fixtures/sutherland-audit.md \
  | ./target/debug/verdict-log aggregate --text -
# outcome: incomplete
# checks: 10 (pass=5 reject=0 no_verdict=4 pending=1 not_run=0)
# no_verdict_causes: capacity=2 version_skew=2

# Validate JSON/JSONL/report documents (report aggregate consistency is checked):
./target/debug/verdict-log validate fixtures/verdict-log.sutherland-8check.report.json
# ok: fixtures/verdict-log.sutherland-8check.report.json: 8 check(s), outcome incomplete

# OxiLean-style FileReport / Summary fixtures:
./target/debug/verdict-log emit --from oxilean fixtures/oxilean-filereport-mathlib-slice.json
./target/debug/verdict-log emit --from oxilean-summary fixtures/oxilean-summary.json
```

Input may be a file path or `-` for stdin. The CLI subcommands are `emit`, `aggregate`,
`validate` and `lint` (plus `--help` / `--version`).

## Schema `verdict-log/run/v1`

### CheckRun

A CheckRun is one JSON object. **All 14 core keys are always emitted** (absent optional values are `null`,
empty timeline is `[]`), in this fixed canonical key order. An optional 15th key,
`extensions` (a JSON object), is emitted **only when present** so existing records stay
byte-identical:

```json
{"check":"con-ron","tool":"con-ron","tool_version":"v4.37.0-rc2","started_at":null,"ended_at":"2026-12-28T19:29:00Z","exit_code":2,"status":"no_verdict","cause":"capacity","coverage":{"checked":1598150,"total":2314919,"unit":"declarations"},"peak_mem_bytes":null,"diagnostic":"declined: arena: expr constructor at capacity","artifact":"Results-solution.ndjson","artifact_digest":"sha256:c3072ccce91fe4e6e9cd4019a5508ec39d721cca6058f24f0f20f2fb586dc5c7","timeline":[{"at":null,"event":"accepted_prefix","detail":"accepted prefix: 1,071,000,000 lines (61.3 GB), 1,598,150 of 2,314,919 declarations"},{"at":"2026-12-28T19:29:00Z","event":"declined","detail":"declined at 1,285,000,000 lines: declined: arena: expr constructor at capacity"}]}
```

| key | type | meaning |
|---|---|---|
| `check` | string (non-empty) | Check label, e.g. `comparator` or `challenge export` |
| `tool` | string (non-empty) | Tool name, e.g. `con-ron` |
| `tool_version` | string (non-empty) | Tool version, e.g. `v4.37.0-rc2` (or `unknown`) |
| `started_at`, `ended_at` | RFC3339 string or null | Run start / end |
| `exit_code` | integer or null | Process exit code (null while still pending) |
| `status` | enum | `pass`, `reject`, `no_verdict`, `pending`, `not_run` |
| `cause` | enum or null | Non-verdict cause (see below) |
| `coverage` | object or null | `{checked, total, unit}`; `checked <= total` |
| `peak_mem_bytes` | integer or null | Peak memory in bytes (adapters read GB as decimal 1e9 bytes) |
| `diagnostic` | string or null | Checker's decline/reject message or summary |
| `artifact`, `artifact_digest` | string or null | Artifact name and digest, conventionally `sha256:<64 hex>` |
| `timeline` | array | Events `{at, event, detail}` (`at` RFC3339 or null) |
| `extensions` | object (optional) | Single documented extension slot for tool/gate-specific data (e.g. `{"gate_rules": {…}}`); omitted when absent; unknown top-level keys are still rejected; must be an object if present |

### Status semantics

| status | meaning |
|---|---|
| `pass` | The checker accepted the covered part of the artifact. |
| `reject` | The checker examined the artifact and refused it. The only status that can produce a Rejected aggregate. |
| `no_verdict` | The checker declined to give a verdict (or could not). **Requires a cause. Never a rejection.** |
| `pending` | The run is still in progress (e.g. the running comparator). |
| `not_run` | The check was scheduled but never ran. |

### Non-verdict cause taxonomy

| cause | definition | evidence from the motivating audit / OxiLean |
|---|---|---|
| `capacity` | Checker's in-memory arena/model ran out of room | `declined: arena: expr constructor at capacity` after 1,598,150 / 2,314,919 declarations (69.0%) |
| `version_skew` | A tool/version in the stack cannot process the artifact | `declined: in-process model of Hironaka.PrincCert: reflexive member` (v4.36.0 bundles) |
| `unsupported_construct` | A named construct or feature is unsupported | OxiLean's named `unsupported` buckets (e.g. nested inductives: 4) |
| `resource_limit` | A fuel / time / stack / memory budget was exhausted | OxiLean's eight heavy declarations hitting `--decl-fuel` / `--decl-timeout` (reported `unsupported` upstream; separated here) |
| `broken_input` | Input malformed, truncated, unreadable, bad flags, I/O error | OxiLean `VerifyError` / exit 2; truncated prefix decode (`premature end`). **Orthogonal to reject.** |
| `not_run` | The check never started | Completeness taxonomy |
| `operator_abort` | An operator stopped the run before a verdict | Completeness taxonomy |

### Aggregation rule

Given a list of runs:

1. If **any** run has status `reject` -> outcome `rejected` (reject dominates everything).
2. Else if **any** run is `pending`, `no_verdict` or `not_run` -> outcome `incomplete`.
3. Else if the list is **empty** -> outcome `incomplete` with `empty: true` (a vacuous Passed is never reported).
4. Else (every run is `pass` and there is at least one) -> outcome `passed`.

Consequences encoded in the 12 aggregation cases (`fixtures/aggregation-cases.json`):

- declined / no-verdict is **never** reported as `rejected`;
- `broken_input` is orthogonal to `reject`: it yields `incomplete` unless a real `reject` is also present;
- a single `reject` dominates pending, no-verdict and not-run;
- pending / not_run produce `incomplete`;
- an empty list produces `incomplete` (`empty: true`).

### Coverage accounting

`coverage = {checked, total, unit}`. `checked` counts units for which the tool reached a decision
(accepted or rejected) - not merely units read. `unit` names the unit (`declarations`, `theorems`, ...).

- Per run: `percent_tenths = round(1000 * checked / total)` computed with integer arithmetic on `u128`
  (`(checked*1000 + total/2) / total`); `percent` is a string such as `69.0%`; both are `null`
  when `total == 0`.
- Aggregate: for each unit, sums `checked`, `total` and counts `runs` that reported coverage
  for that unit, sorted by unit name.
- **Summation caveat:** the aggregate sums each run's coverage. If two checkers report coverage of the same
  prefix (as the two con-ron rows in the golden audit do), it is counted twice. In the golden audit the sum is
  3,196,300 / 4,629,838 = 69.0% across 2 runs; either row alone is 1,598,150 / 2,314,919 = 69.0%. Treat the
  aggregate figure as "coverage summed over runs", not a union.

### RunReport (manifest-friendly summary)

```json
{
  "$schema": "verdict-log/run/v1",
  "aggregate": {
    "outcome": "incomplete",
    "counts": { "pass": 5, "reject": 0, "no_verdict": 2, "pending": 1, "not_run": 0 },
    "no_verdict_causes": [ { "cause": "capacity", "count": 2 } ],
    "rejected": false,
    "empty": false,
    "coverage": [
      { "unit": "declarations", "checked": 3196300, "total": 4629838, "runs": 2,
        "percent_tenths": 690, "percent": "69.0%" }
    ]
  },
  "checks": [ ]
}
```

`no_verdict_causes` counts every run that carries a cause (NoVerdict or NotRun), in taxonomy order.
`RunReport::from_json_value` recomputes the aggregate from `checks` and rejects a report whose
`aggregate` block is stale or tampered. A report may also carry an optional top-level
`extensions` object (set via `RunReport::with_extensions`, parsed back, omitted when absent).
Unknown top-level keys are still rejected. The full golden document is
`fixtures/verdict-log.sutherland-8check.report.json`.

### Canonical JSON and round-trip stability

- **Key-order-stable**: serializers always emit objects in the fixed order documented above
  (`$schema, aggregate, checks`, then optional `extensions` for reports; the 14 CheckRun keys in
  the table order, then optional `extensions`).
- **Key-reorder tolerant**: the parser accepts object keys in any order; unknown keys, duplicate keys, wrong
  types and floats are errors. Re-parsing a reordered document and re-serializing yields byte-identical
  canonical output (tested).
- **All keys present**: optional values are `null`, so the shape never changes between records.
- Documents accepted by the library/CLI: a RunReport object, a JSON array of CheckRuns, a single CheckRun
  object (compact or pretty), or JSONL with one compact CheckRun per line.

### Validation invariants

Enforced by `CheckRun::validate` on construction/parse (and by `validate`):

- `check`, `tool`, `tool_version` non-empty; timestamps valid RFC3339 with in-range fields;
- `pass` / `reject` / `pending` must not carry a cause;
- `no_verdict` requires a cause and cannot use `not_run` as that cause;
- `not_run` may carry only `not_run`, `operator_abort` or `null`;
- coverage: non-empty unit, `checked <= total`;
- timeline events: non-empty name, valid optional timestamp;
- extensions (when present at check or report level): must be a JSON object (null/scalars rejected);
- report: `$schema == "verdict-log/run/v1"` and the `aggregate` block equals the recomputed aggregate.

## Adapters

Adapters live in `src/adapter/` and are the only place that parses external formats.

### `sutherland` (real audit page / flattened recheck text)

`sutherland::parse_table(text) -> Result<Vec<CheckRun>>` parses either the markdown pipe table in
`inputs/sutherland-audit.md` or the flattened text in `m4-scratch/sutherland-recheck.txt` (both copied
into `fixtures/` for self-contained tests; both produce byte-identical runs).

Extraction map:

| table row | tool / version (from prose) | status | exit | ended (UTC -> RFC3339) | notes |
|---|---|---|---|---|---|
| challenge export | lean4export / v4.34.0 | pass | 0 | 2026-12-28T19:19:00Z | artifact Results-challenge.ndjson, digest 8877c7ea... |
| comparator | Lean comparator / v4.36.0 | pending | null | null | started 2026-12-28T19:22:00Z; 105 GB peak |
| con-leche --compare | con-leche / v4.37.0-rc2 | pass | 0 | 2026-12-28T19:29:00Z | |
| con-ron --compare | con-ron / v4.37.0-rc2 | no_verdict (capacity) | 2 | 2026-12-28T19:29:00Z | coverage 1,598,150 / 2,314,919 declarations |
| Lean paranoid | Lean paranoid kernel / v4.36.0 | pass | 0 | 2026-12-29T15:27:00Z | started 2026-12-28T19:22:00Z; 132 GB peak |
| nanoda | nanoda / v4.36.0 | pass | 0 | 2026-12-28T21:01:00Z | |
| con-leche | con-leche / v4.37.0-rc2 | pass | 0 | 2026-12-28T19:29:00Z | |
| con-ron | con-ron / v4.37.0-rc2 | no_verdict (capacity) | 2 | 2026-12-28T19:29:00Z | coverage 1,598,150 / 2,314,919 declarations |

Also extracted from the prose: the accepted-prefix probe (1,071,000,000 lines / 61.3 GB, 1,598,150 of
2,314,919 declarations; declined at 1,285,000,000 lines) becomes `coverage` and timeline events on both
con-ron rows; `declined: arena: expr constructor at capacity` becomes the diagnostic; the solution and
challenge export sha256 digests are attached; memory is read as decimal GB (105 GB = 105,000,000,000 bytes).
Timestamps omit the year in the audit; the adapter uses 2026 (page context: December 2026).

`sutherland::parse_version_skew(text) -> Result<Vec<CheckRun>>` synthesises the two supplementary runs
described in the prose: con-leche and con-ron bundled with Lean v4.36.0, status `no_verdict`, cause
`version_skew`, exit 2, diagnostic `declined: in-process model of Hironaka.PrincCert: reflexive member`.
The default CLI `--from sutherland` emits only the 8 table checks; `--from sutherland-extended` appends
these two (10 checks, 5 pass / 1 pending / 4 no-verdict, causes capacity x2 and version_skew x2).

The adapter never invents a cause: a no-verdict cell whose reason cannot be classified is an error.

### `oxilean` (FileReport / Summary fixture)

The OxiLean JSON field names in the fixtures are a **realistic synthetic model** of the documented OxiLean
semantics (three-bucket verdicts, exit codes 0/1/2, named unsupported buckets, fuel/timeout limits reported
as unsupported, a `--json` report). They are marked `[design]` in RESULTS.md and should be adapted
if upstream's exact JSON schema differs.

- `oxilean::from_file_report(text) -> Result<CheckRun><` - one FileReport object.
- `oxilean::from_summary(text) -> Result<Vec<CheckRun>><` - one run per `files[]` entry, or one run from
  `totals` when there are no files.
- `oxilean::from_jsonl(text)` and `oxilean::parse(text)` - JSONL, JSON array, or single object (auto-detect).

Fixture fields understood: `tool`, `tool_version` (or `version`), `input` (or `file` / `path`),
`started_at`, `ended_at`, `exit_code`, `peak_memory_bytes`, `input_sha256` (or
`artifact_digest`), `summary { total, verified, unsupported, rejected, unsupported_reasons }` or top-level
counts or `declarations [{name,status,reason}]`, `error` (broken input), `files[]` / `totals` for
summaries. Unknown fields are ignored (tolerant external-format adapter).

Mapping:

| OxiLean condition | verdict-log record |
|---|---|
| `error` present (broken input) | `no_verdict` + cause `broken_input`, exit default 2, diagnostic = error. Never Reject. |
| `rejected > 0` | `reject`, cause null, exit default 1, diagnostic names up to 3 rejected declarations |
| `unsupported > 0` | `no_verdict`; cause from the dominant named bucket: fuel/timeout/resource limit/budget -> `resource_limit`, other buckets -> `unsupported_construct`; exit default 0 |
| otherwise | `pass`, exit default 0 |
| coverage | `{checked: verified + rejected, total, unit: "declarations"}` |

## Fixtures

| file | purpose |
|---|---|
| `fixtures/sutherland-audit.md` | Copy of `inputs/sutherland-audit.md` (sha256 8a2b9be5...45f84c) |
| `fixtures/sutherland-recheck.txt` | Copy of `m4-scratch/sutherland-recheck.txt` (sha256 fcd5cd14...100eb0a5) |
| `fixtures/verdict-log.sutherland-8check.jsonl` | Golden 8 CheckRuns from the audit table (compact JSONL) |
| `fixtures/verdict-log.sutherland-8check.report.json` | Golden RunReport for the 8 checks |
| `fixtures/verdict-log.sutherland-extended.jsonl` | Golden 10 checks (table + two supplementary version-skew runs) |
| `fixtures/aggregation-cases.json` | 12 aggregation cases with expected outcomes/causes |
| `fixtures/oxilean-filereport-rh.json` | Synthetic pass FileReport (204,583 verified) |
| `fixtures/oxilean-filereport-mathlib-slice.json` | Synthetic unsupported-construct FileReport (27,523 / 28,832) |
| `fixtures/oxilean-filereport-fuel-limit.json` | Synthetic resource-limit FileReport (8 heavy declarations) |
| `fixtures/oxilean-filereport-rejected.json` | Synthetic reject FileReport (1 rejected = the alarm) |
| `fixtures/oxilean-filereport-broken.json` | Synthetic broken-input FileReport (premature end, exit 2) |
| `fixtures/oxilean-summary.json` | Synthetic run-level Summary with two files |
| `fixtures/verdict-log.oxilean-summary.jsonl` | Emitted CheckRuns for the summary fixture |
| `fixtures/formal-conformance/expected-verdicts.lean4export.jsonl` | Proposed expected-verdict vectors for upstream formal-conformance (see its README) |

## Formal-conformance fixture (prepared, not upstream)

`fixtures/formal-conformance/expected-verdicts.lean4export.jsonl` contains six self-describing
expected-verdict vectors (pass / no_verdict+capacity / no_verdict+version_skew / no_verdict+broken_input /
no_verdict+unsupported_construct / no_verdict+resource_limit / reject) with exit codes, diagnostics and coverage.
It is a **proposal** for upstream `formal-conformance` (not modified). See
`fixtures/formal-conformance/README.md` for provenance and caveats.

## Library API (summary)

```rust
use verdict_log::{
    aggregate, parse_document, parse_runs,
    Cause, CheckRun, Coverage, Json, Outcome, RunReport, Status, TimelineEvent, SCHEMA,
};

let runs = verdict_log::sutherland::parse_table(audit_text)?;
let agg = aggregate(&runs);
assert_eq!(agg.outcome, Outcome::Incomplete);

let report = RunReport::new(runs)?;
let json = report.to_json_pretty();
let parsed = RunReport::from_json_str(&json)?; // verifies aggregate consistency
let doc = parse_document(&json)?;               // Report | Runs
```

Key items: `SCHEMA`, `Status`, `Cause`, `Coverage`, `TimelineEvent`,
`CheckRun` (with `validate`, `to_json`, `from_json_str`), `Outcome`, `Aggregate`,
`CoverageTotal`, `aggregate`, `RunReport`, `Document`, `parse_document`, `parse_runs`,
`Json` (hand-rolled parser/writer), `sutherland::{parse_table, parse_version_skew}`,
`oxilean::{from_file_report, from_summary, from_jsonl, parse}`,
`Ratio` + `Coverage::{exact_ratio, percent_fixed}` (exact integer coverage
arithmetic, folded from the Stage-4 `coverage-unit` prototype; the wire schema
keeps its free-string `unit` field), and `lint::{lint_claim, IssueKind, ClaimIssue}`
(numeric-claim linting). The CLI additionally exposes a `lint <input>` subcommand
that prints the claim issues as a JSON array.

Construction conveniences: `CheckRun::new(check, tool, tool_version, status)`,
`CheckRun::pass`/`reject`/`no_verdict(check, tool, tool_version[, cause])`,
`TimelineEvent::with_detail`/`with_at`, and `RunReport::with_extensions`.
The optional `extensions` object is the single documented extension slot at both
CheckRun and RunReport level (unknown top-level keys remain errors). For
`artifact_digest`, `sha256_hex(bytes)` / `artifact_digest_sha256(bytes)` (exported
from `verdict_log::digest` and re-exported at crate root) provide a zero-dependency
`sha256:<64 hex>` value; callers may still supply another documented algorithm
string.

## no_std and features

- `--no-default-features` builds the library as `no_std` + `alloc` (verified).
- Default feature `std` enables the CLI binary (`required-features = ["std"]`); the library itself
  does not use `std`.
- Zero external dependencies; `#![forbid(unsafe_code)]`.

## Limitations and open questions

- The Sutherland adapter is tightly coupled to the published audit layout (specific headers, prose phrases,
  and one audit year). A format change should be expected to require an adapter update.
- The OxiLean-style fixture field names are synthetic; verify against upstream `oxilean-verify --json`
  when integrating.
- Peak memory in the audit prose is given in decimal GB; stored bytes use 1 GB = 10^9 B. If a tool reports
  GiB, convert before storing.
- The empty-list guard (empty -> Incomplete, never a vacuous Passed) is a deliberate choice; the literal
  "else Passed" fall-through would report Passed for zero checks.
- Schema evolution: only `verdict-log/run/v1` is defined. Unknown top-level fields (other than the
  documented optional `extensions` object), unknown enum values and any other schema id are rejected.
  A future v2 should keep the same aggregate/coverage ideas.
- Calendar-invalid but range-valid dates (e.g. `2026-02-31`) and `checked <= total` are enforced by
  the Rust parser only; JSON Schema cannot express them. The schema also declares no `u64` maximum
  on integer counters (the parser rejects values > `u64::MAX`). [R3, gpu-numerics re-verify]
- Standalone `Aggregate::validate` checks outcome/rejection/cause ordering but still accepts a few
  impossible standalone aggregates (`empty=true` with nonzero counts, cause-count sum mismatch,
  coverage `runs=99`); report parsing and CLI `validate` are unaffected because aggregates are
  recomputed/compared. [R2, gpu-numerics re-verify]
- `Coverage::ratio()` is the documented lossy `f64` convenience view; use `exact_ratio()` /
  `percent_fixed()` for exact arithmetic.

## License

MIT OR Apache-2.0 — see [`LICENSE-MIT`](LICENSE-MIT) and
[`LICENSE-APACHE`](LICENSE-APACHE). Copyright (c) 2026 Casey DiGennaro /
SuperInstance.
