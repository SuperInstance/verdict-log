# Proposed expected-verdict vectors for upstream `formal-conformance`

Prepared by the Stage-3 `verdict-log` worker (2026-12-29) inside
`stage3/verdict-log/fixtures/formal-conformance/`; **nothing upstream was modified**.
Upstream `formal-conformance` 0.1.1 (cargo-formal) is described as "Conformance suite for
cargo-formal's pinned backends: SMT-LIB2, lean4export and Rust fixtures with expected verdicts"
[unverified, from crates.io metadata in `m4-scratch/competitors/formal-conformance.json`].

## File

`expected-verdicts.lean4export.jsonl` — one JSON object per line, six vectors:

| id | expected status | expected cause | expected exit | evidence label |
|---|---|---|---|---|
| sutherland-gln-8check-con-ron-capacity | no_verdict | capacity | 2 | measured / audit-reported |
| sutherland-gln-version-skew-v4.36.0 | no_verdict | version_skew | 2 | measured / audit-reported |
| oxilean-truncated-export-broken-input | no_verdict | broken_input | 2 | design |
| oxilean-mathlib-slice-unsupported-construct | no_verdict | unsupported_construct | 0 | measured / third-party-reported |
| oxilean-heavy-decl-resource-limit | no_verdict | resource_limit | 0 | design |
| oxilean-rejected-declaration | reject | (none) | 1 | design |

Each line carries: `schema` (`verdict-log/run/v1`), `suite`, `id`, `source`, `evidence_label`,
`tool`, `tool_version`, `input`, `expected_exit_code`, `expected_status`, `expected_cause`,
`expected_diagnostic`, `expected_coverage {checked,total,unit}` or null, `notes`, `evidence`.

## Caveat

The exact fixture format expected by upstream `formal-conformance` was not available offline; this file is a
**proposal** (self-describing JSONL using the `verdict-log/run/v1` vocabulary). Adapt field names before
submission. The two Sutherland vectors are audit-reported values reproduced from
`inputs/sutherland-audit.md` / `m4-scratch/sutherland-recheck.txt`; the OxiLean vectors are modeled on
the OxiLean README and synthetic fixtures in `../oxilean-*.json`. None of these vectors asserts proof truth:
a capacity decline is not a rejection, and a broken input is orthogonal to a rejection.

## Provenance and licenses

- Audit text: public page by Andrew V. Sutherland (MIT), 2026-12-29; artifact `constantterm/gln` is
  Apache-2.0.
- OxiLean README excerpts: `m4-scratch/competitors/oxilean-verify.README`.
- Synthetic fixtures are original to this crate.
