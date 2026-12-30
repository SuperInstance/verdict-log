//! `verdict-log`: a tool-neutral verification-run record schema
//! (`verdict-log/run/v1`), a tiny reference implementation, and adapters.
//!
//! This crate is deliberately schema-first and zero-dependency. It is the
//! cross-checker *run-report* layer: it records what a named tool was asked to
//! check, how much of the artifact it covered, how the run ended, and *why* a
//! run produced no verdict. It is **not** a per-declaration proof checker and
//! it makes no claim that a passing check means a statement is true.
//!
//! The library is `no_std` + `alloc` by default; enable the default `std`
//! feature for the reference CLI (and for `std`-only convenience).
#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod adapter;
pub mod aggregate;
pub mod codec;
pub mod digest;
pub mod error;
pub mod json;
pub mod lint;
pub mod model;
pub mod ratio;

pub use adapter::{oxilean, sutherland};
pub use aggregate::{Aggregate, CoverageTotal, Outcome, StatusCounts, aggregate};
pub use codec::{Document, RunReport, parse_document, parse_runs};
pub use digest::{artifact_digest_sha256, sha256_hex};
pub use error::{Error, Result};
pub use json::{Json, Num};
pub use lint::{ClaimIssue, IssueKind, lint_claim};
pub use model::{Cause, CheckRun, Coverage, SCHEMA, Status, TimelineEvent, ratio_percent_tenths};
pub use ratio::Ratio;
