# RESULTS — verdict-log (Stage-3 prototype)

Built: 2026-12-29. Worker: deepseek-flash (Stage 3). Scope: `stage3/verdict-log/` only; all
other files read-only; no network, no clone, no push.

Labels: **[proved]** = ran/checked locally this session; **[measured]** = logged number parsed from the
supplied evidence; **[design]** = deliberate schema/API/choice; **[inferred]** = reasoned, not directly
verified; **[unverified]** = reported by an external source without independent confirmation.

## Result

A zero-external-dependency Rust crate `verdict-log` (schema `verdict-log/run/v1`) with:

- schema-first CheckRun record + RunReport manifest summary + hand-rolled JSON subset parser/writer
  (key-order-stable canonical serialization, key-reorder tolerant parsing);
- aggregation rule (reject dominates; declined/broken-input never rejected; empty-list guard) and
  coverage accounting (sum + integer-computed percent);
- Sutherland audit adapter (markdown table and flattened recheck text -> identical CheckRuns) and an
  OxiLean-style FileReport/Summary adapter (synthetic-but-realistic fixtures);
- reference CLI (`emit`, `aggregate`, `validate`, `lint`);
- golden fixtures for the real 8-check audit table, the 10-check extended view, 12 aggregation cases,
  and six proposed formal-conformance expected-verdict vectors;
- 56 tests passing in both debug and release; library builds `no_std` + `alloc`.

## Files

- `Cargo.toml`, `src/lib.rs`, `src/error.rs`, `src/json.rs` (hand-rolled JSON subset),
  `src/model.rs` (CheckRun/Status/Cause/Coverage/TimelineEvent + validation + codec),
  `src/aggregate.rs` (Outcome/StatusCounts/CoverageTotal/Aggregate/aggregate),
  `src/codec.rs` (RunReport/Document/parse_document/parse_runs),
  `src/ratio.rs` (exact `Ratio` integer arithmetic, folded from Stage-4 coverage-unit),
  `src/lint.rs` (`lint_claim` numeric-claim linting, folded from Stage-4 coverage-unit),
  `src/adapter/sutherland.rs`, `src/adapter/oxilean.rs`, `src/bin/verdict-log.rs` (CLI).
- `schema/verdict-log.run.v1.schema.json` — JSON Schema draft 2020-12, `$id = "verdict-log/run/v1"`.
- `tests/golden_audit.rs`, `tests/aggregation_cases.rs`, `tests/schema_roundtrip.rs`,
  `tests/adapters.rs`, `tests/cli.rs`, `tests/regressions.rs`, `tests/probe.rs`,
  `tests/common/mod.rs`.
- `fixtures/`: `sutherland-audit.md` and `sutherland-recheck.txt` (copies of the read-only
  evidence), `verdict-log.sutherland-8check.jsonl`, `verdict-log.sutherland-8check.report.json`,
  `verdict-log.sutherland-extended.jsonl`, `aggregation-cases.json`, six `oxilean-*.json`
  fixtures, `verdict-log.oxilean-summary.jsonl`, `formal-conformance/expected-verdicts.lean4export.jsonl`.
- `README.md` (schema documentation + non-goals), `RESULTS.md` (this file),
  `FIX-NOTES.md` (fix-batch ledger), `off-duty.md` (reflection).

## Golden acceptance checklist

| requirement | result | label | evidence |
|---|---|---|---|
| CheckRun: check, tool+version, started/ended, exit code, status (Pass/Reject/NoVerdict/Pending/NotRun), cause taxonomy (Capacity, VersionSkew, UnsupportedConstruct, ResourceLimit, BrokenInput, NotRun, OperatorAbort), coverage {checked,total,unit}, peak memory, diagnostic, artifact digest, timeline | implemented; 14-key fixed schema, all present/nullable | [proved] | `src/model.rs`, `tests/schema_roundtrip.rs` |
| Aggregation: any reject -> Rejected; else any pending/no_verdict/not_run -> Incomplete; else Passed; declined != rejected; BrokenInput orthogonal; reject dominates; empty list | implemented; empty list -> Incomplete (guarded, `empty: true`) | [proved] | `src/aggregate.rs`, `tests/aggregation_cases.rs` (12 cases) |
| Coverage accounting sum + ratio, manifest-friendly summary | per-run integer percent; aggregate sums per unit; report JSON | [proved] | `src/aggregate.rs`, `src/codec.rs` |
| Schema-first: documented JSON/JSONL schema, `$schema`/version `verdict-log/run/v1`, key-order-stable serialization/round-trip, hand-rolled JSON | implemented; JSON subset strict (no floats); unknown/duplicate keys rejected; report aggregate verified on parse | [proved] | `schema/verdict-log.run.v1.schema.json`, `src/json.rs`, `tests/schema_roundtrip.rs` |
| Sutherland adapter parses audit table/record text from both evidence files | implemented; markdown and flattened text yield identical 8 runs | [proved] | `src/adapter/sutherland.rs`, `tests/golden_audit.rs` |
| OxiLean-style FileReport/Summary fixture adapter | implemented; fixture field names are a realistic synthetic model | [design]/[proved for fixture] | `src/adapter/oxilean.rs`, `tests/adapters.rs` |
| CLI subcommands to aggregate/validate/emit | implemented (also `--report`, `--text`, stdin `-`) | [proved] | `src/bin/verdict-log.rs`, `tests/cli.rs` |
| Real 8-check table -> 5 pass / 1 pending / 2 no-verdict / 0 rejected; aggregate Outcome = Incomplete | matches exactly | [measured + proved] | `fixtures/verdict-log.sutherland-8check.jsonl`, golden tests |
| Two no-verdicts carry cause Capacity, coverage 1,598,150 / 2,314,919 declarations = 69.0%; accepted 1,071,000,000 lines / 61.3 GB; declined at 1,285,000,000 lines; `declined: arena: expr constructor at capacity` | matches; 69.0% = integer `percent_tenths 690`; accepted/declined lines and GB in timeline detail | [measured + proved] | `tests/golden_audit.rs` |
| Version-skew example `declined: in-process model of Hironaka.PrincCert: reflexive member` | two supplementary v4.36.0 runs (con-leche, con-ron), cause VersionSkew, exit 2; extended = 10 checks | [measured + proved] | `tests/golden_audit.rs`, `fixtures/verdict-log.sutherland-extended.jsonl` |
| 12 aggregation cases incl. declined != rejected, reject dominates, pending/not_run, BrokenInput, empty list | 12 cases in fixture, all asserted | [proved] | `fixtures/aggregation-cases.json`, `tests/aggregation_cases.rs` |
| Schema roundtrip + key-reorder stability | CheckRun and RunReport roundtrip; reversed key order re-canonicalizes byte-identically; tampered aggregate rejected | [proved] | `tests/schema_roundtrip.rs` |
| Expected-verdict fixture for upstream formal-conformance | 6 vectors prepared in own dir; upstream not modified; format is a proposal | [design] | `fixtures/formal-conformance/` |
| Non-goals documented (not proof truth, not attestation/signing, adapters depend on external formats, not per-declaration) | documented in README and schema description | [proved] | `README.md` |
| 0 external deps, `#![forbid(unsafe_code)]`, no_std+alloc feasible or std with justification | 0 deps; forbid(unsafe_code); library no_std+alloc verified; std only for CLI | [proved] | `Cargo.toml`, `src/lib.rs`, command below |
| Tests pass debug + release | 56 passed / 0 failed in both | [proved] | commands and output below |

## Exact commands and observed results

All run from `.research-cache/gln-crates/stage3/verdict-log/`.

### Build and tests

```text
$ cargo build
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.46s

$ cargo test
     Running unittests src/lib.rs            -> 6 passed; 0 failed
     Running unittests src/bin/verdict-log.rs -> 0 passed; 0 failed
     Running tests/adapters.rs               -> 8 passed; 0 failed
     Running tests/aggregation_cases.rs      -> 3 passed; 0 failed
     Running tests/cli.rs                    -> 5 passed; 0 failed
     Running tests/golden_audit.rs           -> 8 passed; 0 failed
     Running tests/probe.rs                  -> 1 passed; 0 failed
     Running tests/regressions.rs            -> 19 passed; 0 failed
     Running tests/schema_roundtrip.rs       -> 6 passed; 0 failed
     Doc-tests verdict_log                   -> 0 passed; 0 failed
     (total 56 passed, 0 failed)

$ cargo test --release
     same 9 test binaries: 6 + 0 + 8 + 3 + 5 + 8 + 1 + 19 + 6 = 56 passed; 0 failed

$ cargo build --no-default-features
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.23s
    (library builds no_std + alloc; zero warnings)
```

### Fixture provenance hashes (copies of read-only evidence)

```text
$ sha256sum fixtures/sutherland-audit.md fixtures/sutherland-recheck.txt
8a2b9be5d85681043dbccce944c0a0064468eeb5b342ba10587fc1adae45f84c  fixtures/sutherland-audit.md
fcd5cd14f80c85b7d01a6729b0d87acc0aaf01b9f53728574d16dfc0100eb0a5  fixtures/sutherland-recheck.txt
```

### Generated golden hashes

```text
cee9f0a1ecaabd91a9927f0a66553b6623215661e9f6ce42ae2ce9bd756420b1  fixtures/verdict-log.sutherland-8check.jsonl
93269b39c2e65bb93feb3ca3516735c9f5654d73af99d8e838626cbed773133f  fixtures/verdict-log.sutherland-8check.report.json
85758977c77848bb2a19fba2ee88cf3e26b38a718c4fbf5a867f83c36f13c403  fixtures/verdict-log.sutherland-extended.jsonl
e02c86b9d87687e7d874b1d66eb9c331d5c661ce2c1d06d0a4f94476d1c13429  fixtures/aggregation-cases.json
```

### CLI checks

```text
$ ./target/debug/verdict-log emit --from sutherland fixtures/sutherland-audit.md | wc -l
8

$ ./target/debug/verdict-log emit --from sutherland fixtures/sutherland-recheck.txt > /tmp/vl-txt.jsonl
$ diff /tmp/vl-md.jsonl /tmp/vl-txt.jsonl && echo IDENTICAL
IDENTICAL

$ ./target/debug/verdict-log aggregate --text fixtures/verdict-log.sutherland-8check.jsonl
outcome: incomplete
checks: 8 (pass=5 reject=0 no_verdict=2 pending=1 not_run=0)
no_verdict_causes: capacity=2
coverage[declarations]: 3,196,300/4,629,838 (69.0%) across 2 run(s)

$ ./target/debug/verdict-log emit --from sutherland-extended fixtures/sutherland-audit.md \
    | ./target/debug/verdict-log aggregate --text -
outcome: incomplete
checks: 10 (pass=5 reject=0 no_verdict=4 pending=1 not_run=0)
no_verdict_causes: capacity=2 version_skew=2
coverage[declarations]: 3,196,300/4,629,838 (69.0%) across 2 run(s)

$ ./target/debug/verdict-log validate fixtures/verdict-log.sutherland-8check.jsonl \
      fixtures/verdict-log.sutherland-8check.report.json
ok: fixtures/verdict-log.sutherland-8check.jsonl: 8 check(s), outcome incomplete
ok: fixtures/verdict-log.sutherland-8check.report.json: 8 check(s), outcome incomplete

$ ./target/debug/verdict-log emit --from oxilean fixtures/oxilean-filereport-mathlib-slice.json
{"check":"mathlib-slice-28832.ndjson","tool":"oxilean-verify","tool_version":"0.1.7",...,"exit_code":0,"status":"no_verdict","cause":"unsupported_construct","coverage":{"checked":27523,"total":28832,"unit":"declarations"},"diagnostic":"unsupported: 1309 declaration(s) declined (nested inductives: 4; depends on unsupported: 1305)",...}

$ ./target/debug/verdict-log emit --from oxilean fixtures/oxilean-filereport-fuel-limit.json
... "status":"no_verdict","cause":"resource_limit","coverage":{"checked":992,"total":1000,...}

$ ./target/debug/verdict-log emit --from oxilean fixtures/oxilean-filereport-rejected.json
... "exit_code":1,"status":"reject","cause":null,"coverage":{"checked":3,"total":3,...},"diagnostic":"rejected: 1 declaration(s) failed kernel recheck (T.bad)"

$ ./target/debug/verdict-log emit --from oxilean fixtures/oxilean-filereport-broken.json
... "exit_code":2,"status":"no_verdict","cause":"broken_input","coverage":null,"diagnostic":"premature end of input (broken ndjson export)"

$ ./target/debug/verdict-log --version
verdict-log 0.1.0 (schema verdict-log/run/v1)
```

## What each adapter extracted from the real audit text (measured from fixtures)

- 8 checks in table order: challenge export (pass, exit 0, 19:19Z, lean4export v4.34.0), comparator
  (pending, started 19:22Z, 105 GB), con-leche --compare (pass, exit 0, 19:29Z), con-ron --compare
  (no_verdict, capacity, exit 2, 19:29Z, coverage 1,598,150/2,314,919), Lean paranoid (pass, exit 0,
  2026-12-29 15:27Z, started 19:22Z, 132 GB), nanoda (pass, exit 0, 21:01Z), con-leche (pass, exit 0,
  19:29Z), con-ron (no_verdict, capacity, exit 2, 19:29Z, coverage 1,598,150/2,314,919). [measured from
  audit fixtures; audit itself is a secondary source -> [unverified] against primary logs]
- Solution export digest `sha256:c3072ccce91fe4e6e9cd4019a5508ec39d721cca6058f24f0f20f2fb586dc5c7` on 7 rows;
  challenge export digest `sha256:8877c7ea795aab5af1b892d4075718b2ac6d5c36be3914a2c45814faa4363803` on the
  challenge-export row. [measured, from the audit table]
- Supplementary v4.36.0 runs: con-leche and con-ron, no_verdict + version_skew, exit 2, diagnostic
  `declined: in-process model of Hironaka.PrincCert: reflexive member`. [measured, from audit prose]

## 12 aggregation cases and observed outcomes

| # | case id | input summary | outcome | empty | causes |
|---|---|---|---|---|---|
| 1 | all_pass | pass,pass,pass | passed | false | - |
| 2 | single_reject | pass,reject,pass | rejected | false | - |
| 3 | reject_dominates | pass, no_verdict(capacity), reject, pending | rejected | false | capacity 1 |
| 4 | declined_is_not_rejected | pass, no_verdict(capacity), no_verdict(version_skew) | incomplete | false | capacity 1, version_skew 1 |
| 5 | pending_only | pass, pending | incomplete | false | - |
| 6 | not_run_only | pass, not_run(not_run) | incomplete | false | not_run 1 |
| 7 | pending_and_not_run | pending, not_run | incomplete | false | - |
| 8 | broken_input_is_not_reject | pass, no_verdict(broken_input) | incomplete | false | broken_input 1 |
| 9 | broken_input_plus_reject | no_verdict(broken_input), reject | rejected | false | broken_input 1 |
| 10 | unsupported_construct | pass, no_verdict(unsupported_construct) | incomplete | false | unsupported_construct 1 |
| 11 | abort_and_resource_limit | pass, no_verdict(operator_abort), no_verdict(resource_limit) | incomplete | false | resource_limit 1, operator_abort 1 |
| 12 | empty_list | (none) | incomplete | true | - |

All 12 match their expected outcome/empty/causes in `tests/aggregation_cases.rs`. [proved]

## Decisions, mismatches and deviations

1. **Empty list aggregates to Incomplete, not Passed.** The literal rule (Rejected if any reject; else
   Incomplete if any pending/no_verdict/not_run; else Passed) would report Passed for zero checks. A vacuous
   Passed is a footgun for an audit manifest, so the implementation guards the empty case as Incomplete with
   `empty: true`. Documented in README and tested. [design]
2. **Coverage attached to both con-ron rows; aggregate sums them.** The audit gives one probe result
   (1,598,150 of 2,314,919 declarations = 69.0%). Both no-verdict con-ron rows report that coverage, so the
   aggregate sum is 3,196,300 / 4,629,838 = 69.0% across 2 runs; either row alone is exactly 1,598,150 /
   2,314,919 = 69.0%. README states the summation caveat (sum over runs, not a union). [design]
3. **Version-skew runs are supplementary, not part of the 8-check golden.** The published table has 8
   checks; the prose mentions two additional v4.36.0 bundled runs. `parse_table` returns the 8;
   `parse_version_skew` returns the two; `--from sutherland-extended` yields 10. [design]
4. **Timestamps: year fixed to 2026** (audit page context: December 2026) and times normalised to
   `YYYY-MM-DDTHH:MM:00Z`. [design/inferred from audit date]
5. **Peak memory is decimal GB** (105 GB -> 105,000,000,000 B; 132 GB -> 132,000,000,000 B) as printed in the
   prose. [design]
6. **Artifact digest mapping:** challenge-export row -> challenge export uncompressed sha256
   (8877c7ea...); the other 7 rows -> solution export uncompressed sha256 (c3072ccc...). The compressed
   `.zst` digest (257599ce...) is not stored. [design]
7. **No causes for pending.** The comparator is running and no cause is attached; cause is only for
   `no_verdict` (required) and `not_run` (optional not_run/operator_abort). [design]
8. **`no_verdict_causes` counts any run carrying a cause** (NoVerdict or NotRun), in taxonomy order.
   [design]
9. **OxiLean fixtures are synthetic** with field names invented from documented semantics (tool,
   tool_version, input, summary{total,verified,unsupported,rejected,unsupported_reasons}, declarations,
   error, files[]/totals). Numbers for the RH FileReport (204,583 / 35m38s / 13.2 GiB) and the Mathlib slice
   (27,523 verified / 1,309 unsupported = 4 nested inductives + 1,305 dependents) come from the OxiLean
   README in `m4-scratch/competitors/oxilean-verify.README` [unverified third-party]; the
   fuel-limit (992/1000), rejected (2/3 + 1 rejected) and broken-input fixtures are synthetic [design].
   Do not treat the fixture field names as OxiLean's actual JSON keys.
10. **OxiLean unsupported -> two causes:** dominant named bucket decides: fuel/timeout/resource limit/budget
    -> `resource_limit`, everything else -> `unsupported_construct`. This deliberately
    separates the resource-limit conflation upstream reports as `unsupported`. [design]
11. **OxiLean declared counts are cross-checked:** `total` must equal verified+unsupported+rejected;
    a mismatch is an adapter error rather than silent acceptance. [design]
12. **Adapter diagnostic heuristics for flattened text:** the decline message ends at newline, backtick or
    space-colon, because the flattened dump has no backticks around the message. Works for both evidence
    copies (tested identical output). [proved]
13. **JSON subset excludes floats** deliberately (integer `percent_tenths` + string `percent`)
    so canonical output is platform independent. [design]
14. The prototype session set **`publish = false`**; crates.io name availability was verified by Stage-2 M4
    (2026-12-29) [unverified at that session, not re-checked there]. The crate was subsequently
    published on crates.io; max version at this prose correction is 0.1.4. [verified-by-fetch]
15. **MSRV:** `rust-version = "1.85"` is declared for edition 2024, but only rustc/cargo 1.99.1 was
    available here; building on 1.85 was not tested. [unverified]
16. **Sutherland audit is a secondary source.** The fixture copies are from `inputs/sutherland-audit.md` and
    `m4-scratch/sutherland-recheck.txt`; primary logs/machine records were not re-fetched. All golden
    numbers are the values stated on that page. [measured / unverified against primary logs]

## Uncertainties and blockers

- No blockers within the assigned scope; the deliverable is complete and self-contained offline.
- Unverified externally: exact OxiLean `--json` field names; upstream `formal-conformance` fixture
  loader format (our expected-verdict JSONL is a proposed shape); primary audit logs (we reproduce the copied
  page text only); MSRV 1.85.
- Non-blocking Low residuals from re-verification: standalone `Aggregate::validate` completeness
  (R2), JSON Schema lacks `u64` maxima on integer counters (R3; Rust parser authoritative), and
  `Coverage::ratio()` remains a lossy `f64` view (use `exact_ratio()` / `percent_fixed()`).
- The crate intentionally does not re-check declarations, sign records, or judge statement fidelity; those
  belong to OxiLean / kernels / claim-surface / in-toto-DSSE respectively.
