//! Adapters from external cross-checker report formats into CheckRun records.
//!
//! Adapters are intentionally separate from the schema: they depend on other
//! tools' text/JSON formats and are the only parts expected to break when those
//! formats change. The schema and aggregation rule do not depend on them.

pub mod oxilean;
pub mod sutherland;
