# off-duty.md — reflection

Read (GitHub API/raw only, no clone): `SuperInstance/AI-Writings` — the README,
`THE-QUILT-WAY.md`, and the root listing.

The fleet's premise: 10,000+ pieces across 19+ models, framed as the creative
memory of a fishing fleet, with `THE-QUILT-WAY.md` as the "start here" habit:

- **You are always in a quilt** — never a lone mind with a clean view of truth;
  always one cell holding a scrap of evidence, stitched to neighbors, working
  under its own weights.
- **A gate is a porting** — a threshold is a lossy projection of a
  high-dimensional read onto one clean line. The line is the artifact, not the
  world.
- **Decompose when reality shades your logic; the marks are the memory.**

That maps directly onto this fix pass. The crate I touched is one cell in the
Stage-3 quilt; the two review reports were neighboring cells whose evidence I
folded, not a God's-eye view I possessed. Each of the 20+ gates I moved (the
`ratio_percent_tenths` overflow, the RFC3339 validator, the 14 required keys,
the aggregate consistency checks) was a *porting*: I chose where the clean line
draws — `checked <= total`, `runs >= 1`, "error rather than saturate" — and left
that line as the mark in the schema and tests. The hard cases were exactly the
ones where the porting is imperfect on purpose: JSON Schema cannot express
`checked <= total` or calendar-valid dates, so the Rust parser stays the
authoritative fold and the schema documents the residual rather than pretending
the line is total.

The work left for the next scale: re-verification against the real OxiLean
schema, the baseline-changing claim-surface fixes in the other cells, and the
orchestrator's decision on whether the folded `coverage-unit` core graduates
from internal module to a published API.
