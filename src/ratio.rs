//! Exact rational coverage arithmetic (folded from the Stage-4 `coverage-unit`
//! prototype). No floating point is used anywhere in this module: percentages and
//! fixed-point decimals are computed with `u128` integer arithmetic and
//! round-half-up (ties away from zero), matching the verdict-log
//! `ratio_percent_tenths` formula `(checked*1000 + total/2) / total`.
//!
//! This is an *internal* helper surface layered on top of the free-string
//! `unit` field of the `verdict-log/run/v1` wire schema. It does not change
//! any emitted JSON shape and never imports the stricter typed `Unit` enum into
//! schema v1.

use crate::error::{Error, Result};
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;

/// Maximum decimal places supported by exact scaling/percent rendering.
///
/// With `u64` inputs, `10^MAX_DECIMALS` and the `num * scale` multiplication
/// never overflow `u128`.
pub const MAX_DECIMALS: u8 = 9;

/// Alias kept for callers that think in terms of percent precision.
pub const MAX_PERCENT_DECIMALS: u8 = MAX_DECIMALS;

/// An exact reduced rational number `numerator / denominator` with denominator > 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ratio {
    num: u64,
    den: u64,
}

impl Ratio {
    /// Construct a ratio and reduce it by the greatest common divisor.
    /// Fails with an error when `den == 0`.
    pub fn new(num: u64, den: u64) -> Result<Ratio> {
        if den == 0 {
            return Err(Error::new("ratio: zero denominator"));
        }
        let g = gcd_u64(num, den);
        Ok(Ratio {
            num: num / g,
            den: den / g,
        })
    }

    /// Alias for `Ratio::new`.
    pub fn from_parts(num: u64, den: u64) -> Result<Ratio> {
        Ratio::new(num, den)
    }

    pub const fn numerator(self) -> u64 {
        self.num
    }

    pub const fn denominator(self) -> u64 {
        self.den
    }

    /// Reduced exact fraction `(numerator, denominator)`.
    pub const fn fraction(self) -> (u64, u64) {
        (self.num, self.den)
    }

    /// Exact rational rendering: `1598150/2314919`.
    pub fn exact(self) -> String {
        format!("{}/{}", self.num, self.den)
    }

    /// Exact rational rendering with thousands separators: `1,598,150/2,314,919`.
    pub fn exact_grouped(self) -> String {
        format!(
            "{}/{}",
            group_thousands(self.num),
            group_thousands(self.den)
        )
    }

    /// `round(num * 10^decimals / den)` (nearest, ties away from zero / half-up),
    /// computed in `u128` integer arithmetic. No floating point is used.
    pub fn scaled(self, decimals: u8) -> Result<u64> {
        round_scaled(self.num, 1, self.den, decimals)
    }

    /// Fixed-point decimal rendering with `decimals` digits (half-up rounding).
    pub fn decimal(self, decimals: u8) -> Result<String> {
        Ok(format_scaled(self.scaled(decimals)?, decimals))
    }

    /// `round(percent * 10^decimals)` — integer-scaled percentage (half-up).
    pub fn percent_scaled(self, decimals: u8) -> Result<u64> {
        round_scaled(self.num, 100, self.den, decimals)
    }

    /// Percentage with `decimals` decimal places and a trailing `%` (half-up).
    pub fn percent_with_decimals(self, decimals: u8) -> Result<String> {
        Ok(format!(
            "{}%",
            format_scaled(self.percent_scaled(decimals)?, decimals)
        ))
    }

    /// Canonical percent rendering: 3 decimal places, e.g. `69.037%`.
    pub fn percent(self) -> Result<String> {
        self.percent_with_decimals(3)
    }

    /// Integer tenths of a percent: `round(1000 * num / den)`.
    ///
    /// `1,598,150 / 2,314,919` gives `690` (displayed as `69.0%`), matching the
    /// `verdict-log` formula `(checked*1000 + total/2) / total`.
    pub fn percent_tenths(self) -> Result<u64> {
        self.percent_scaled(1)
    }

    /// One-decimal percent string, e.g. `69.0%`.
    pub fn percent_tenths_string(self) -> Result<String> {
        self.percent_with_decimals(1)
    }

    /// Integer percent, `round(100 * num / den)` (e.g. `69`).
    pub fn integer_percent(self) -> Result<u64> {
        self.percent_scaled(0)
    }

    /// Two-decimal percent scaled integer (`round(10000 * num / den)`).
    pub fn percent_hundredths(self) -> Result<u64> {
        self.percent_scaled(2)
    }

    /// Three-decimal percent scaled integer (`round(100000 * num / den)`).
    pub fn percent_thousandths(self) -> Result<u64> {
        self.percent_scaled(3)
    }
}

fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a.max(1)
}

fn pow10(decimals: u8) -> Result<u128> {
    if decimals > MAX_DECIMALS {
        return Err(Error::new(format!(
            "ratio: precision {decimals} exceeds maximum {MAX_DECIMALS}"
        )));
    }
    Ok(10u128.pow(decimals as u32))
}

fn round_scaled(num: u64, extra: u128, den: u64, decimals: u8) -> Result<u64> {
    let pow = pow10(decimals)?;
    let scale = extra
        .checked_mul(pow)
        .ok_or_else(|| Error::new("ratio: integer overflow"))?;
    let n = (num as u128)
        .checked_mul(scale)
        .ok_or_else(|| Error::new("ratio: integer overflow"))?;
    let d = den as u128;
    if d == 0 {
        return Err(Error::new("ratio: zero denominator"));
    }
    let rounded = (n + d / 2) / d;
    u64::try_from(rounded).map_err(|_| Error::new("ratio: integer overflow"))
}

fn format_scaled(scaled: u64, decimals: u8) -> String {
    if decimals == 0 {
        return scaled.to_string();
    }
    let pow = 10u64.pow(decimals as u32);
    format!(
        "{}.{:0width$}",
        scaled / pow,
        scaled % pow,
        width = decimals as usize
    )
}

fn group_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    let first = digits.len() % 3;
    if first == 0 {
        out.push_str(&digits[..3]);
    } else {
        out.push_str(&digits[..first]);
    }
    let mut i = if first == 0 { 3 } else { first };
    while i < digits.len() {
        out.push(',');
        out.push_str(&digits[i..i + 3]);
        i += 3;
    }
    out
}
