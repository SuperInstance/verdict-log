//! Hand-rolled JSON (documented subset) parser and key-order-preserving writer.
//!
//! Supported subset: objects with string keys, arrays, strings (with all JSON
//! escapes including \uXXXX surrogate pairs), booleans, null and **integers**
//! (signed or unsigned, no fractions and no exponents). Floating-point numbers
//! are rejected with an explicit error: the `verdict-log/run/v1` schema uses
//! exact integers (for example `percent_tenths` instead of a float ratio) so
//! canonical output is reproducible across platforms.
//!
//! Objects are represented as `Vec<(String, Json)>` in insertion order, so a
//! generic round-trip through this type preserves the order it was parsed in.
//! Schema serializers always build objects in a fixed, documented key order.

use crate::error::{Error, Result};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Maximum nesting depth accepted by the parser.
pub const MAX_DEPTH: usize = 64;

/// An exact integer number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Num {
    /// Negative (or signed) integer.
    Int(i64),
    /// Non-negative integer.
    UInt(u64),
}

/// A JSON value in the documented subset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Json {
    /// `null`
    Null,
    /// `true` or `false`
    Bool(bool),
    /// An exact integer.
    Num(Num),
    /// A string.
    Str(String),
    /// An array.
    Array(Vec<Json>),
    /// An object; fields are kept in insertion order.
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Parse a complete JSON document (no trailing non-whitespace allowed).
    pub fn parse(text: &str) -> Result<Json> {
        let mut p = Parser {
            bytes: text.as_bytes(),
            pos: 0,
        };
        p.skip_ws();
        let value = p.value(0)?;
        p.skip_ws();
        if p.pos != p.bytes.len() {
            return Err(Error::new(format!(
                "json: trailing characters at byte {}",
                p.pos
            )));
        }
        Ok(value)
    }

    /// Build an object from borrowed keys and values, preserving order.
    pub fn obj(fields: Vec<(&str, Json)>) -> Json {
        Json::Object(
            fields
                .into_iter()
                .map(|(k, v)| (String::from(k), v))
                .collect(),
        )
    }

    /// Look up a field on an object (returns `None` for non-objects or absent keys).
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Require the value to be an object and return its fields.
    pub fn as_object(&self) -> Result<&[(String, Json)]> {
        match self {
            Json::Object(fields) => Ok(fields),
            _ => Err(Error::new("json: expected object")),
        }
    }

    /// Require a string.
    pub fn as_str(&self) -> Result<&str> {
        match self {
            Json::Str(s) => Ok(s),
            _ => Err(Error::new("json: expected string")),
        }
    }

    /// Require a boolean.
    pub fn as_bool(&self) -> Result<bool> {
        match self {
            Json::Bool(b) => Ok(*b),
            _ => Err(Error::new("json: expected boolean")),
        }
    }

    /// Require a non-negative integer that fits in `u64`.
    pub fn as_u64(&self) -> Result<u64> {
        match self {
            Json::Num(Num::UInt(n)) => Ok(*n),
            Json::Num(Num::Int(n)) if *n >= 0 => Ok(*n as u64),
            _ => Err(Error::new("json: expected non-negative integer")),
        }
    }

    /// Require an integer that fits in `i64`.
    pub fn as_i64(&self) -> Result<i64> {
        match self {
            Json::Num(Num::Int(n)) => Ok(*n),
            Json::Num(Num::UInt(n)) if *n <= i64::MAX as u64 => Ok(*n as i64),
            _ => Err(Error::new("json: expected integer fitting in i64")),
        }
    }

    /// Require an array.
    pub fn as_array(&self) -> Result<&[Json]> {
        match self {
            Json::Array(items) => Ok(items),
            _ => Err(Error::new("json: expected array")),
        }
    }

    /// Render compact canonical JSON to a string.
    pub fn to_compact(&self) -> String {
        let mut out = String::new();
        self.write_compact(&mut out);
        out
    }

    /// Render pretty-printed (2-space indent) JSON to a string.
    pub fn to_pretty(&self) -> String {
        let mut out = String::new();
        self.write_pretty(&mut out, 0);
        out
    }

    /// Write compact JSON to `out`.
    pub fn write_compact(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(true) => out.push_str("true"),
            Json::Bool(false) => out.push_str("false"),
            Json::Num(Num::Int(n)) => out.push_str(&format!("{n}")),
            Json::Num(Num::UInt(n)) => out.push_str(&format!("{n}")),
            Json::Str(s) => write_escaped(s, out),
            Json::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_compact(out);
                }
                out.push(']');
            }
            Json::Object(fields) => {
                out.push('{');
                for (i, (k, v)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_escaped(k, out);
                    out.push(':');
                    v.write_compact(out);
                }
                out.push('}');
            }
        }
    }

    /// Write pretty-printed JSON to `out`.
    pub fn write_pretty(&self, out: &mut String, indent: usize) {
        match self {
            Json::Array(items) if !items.is_empty() => {
                out.push_str("[\n");
                for (i, item) in items.iter().enumerate() {
                    push_indent(out, indent + 1);
                    item.write_pretty(out, indent + 1);
                    if i + 1 < items.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                push_indent(out, indent);
                out.push(']');
            }
            Json::Object(fields) if !fields.is_empty() => {
                out.push_str("{\n");
                for (i, (k, v)) in fields.iter().enumerate() {
                    push_indent(out, indent + 1);
                    write_escaped(k, out);
                    out.push_str(": ");
                    v.write_pretty(out, indent + 1);
                    if i + 1 < fields.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                push_indent(out, indent);
                out.push('}');
            }
            other => other.write_compact(out),
        }
    }
}

fn push_indent(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push_str("  ");
    }
}

fn write_escaped(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn err<T>(&self, msg: &str) -> Result<T> {
        Err(Error::new(format!("json: {} at byte {}", msg, self.pos)))
    }

    fn value(&mut self, depth: usize) -> Result<Json> {
        if depth > MAX_DEPTH {
            return self.err("nesting too deep");
        }
        self.skip_ws();
        match self.peek() {
            None => self.err("unexpected end of input"),
            Some(b'n') => {
                self.literal("null")?;
                Ok(Json::Null)
            }
            Some(b't') => {
                self.literal("true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.literal("false")?;
                Ok(Json::Bool(false))
            }
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b'[') => self.array(depth + 1),
            Some(b'{') => self.object(depth + 1),
            Some(b'-') | Some(b'0'..=b'9') => self.number(),
            Some(_) => self.err("unexpected character"),
        }
    }

    fn literal(&mut self, lit: &str) -> Result<()> {
        let bytes = lit.as_bytes();
        if self.bytes.len() >= self.pos + bytes.len()
            && &self.bytes[self.pos..self.pos + bytes.len()] == bytes
        {
            self.pos += bytes.len();
            Ok(())
        } else {
            self.err("invalid literal")
        }
    }

    fn array(&mut self, depth: usize) -> Result<Json> {
        if depth > MAX_DEPTH {
            return self.err("nesting too deep");
        }
        self.bump(); // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.value(depth)?);
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b']') => return Ok(Json::Array(items)),
                _ => return self.err("expected ',' or ']'"),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Json> {
        if depth > MAX_DEPTH {
            return self.err("nesting too deep");
        }
        self.bump(); // '{'
        let mut fields: Vec<(String, Json)> = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(fields));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return self.err("expected object key string");
            }
            let key = self.string()?;
            if fields.iter().any(|(k, _)| *k == key) {
                return Err(Error::new(format!(
                    "json: duplicate object key {:?} at byte {}",
                    key, self.pos
                )));
            }
            self.skip_ws();
            match self.bump() {
                Some(b':') => {}
                _ => return self.err("expected ':'"),
            }
            let value = self.value(depth)?;
            fields.push((key, value));
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b'}') => return Ok(Json::Object(fields)),
                _ => return self.err("expected ',' or '}'"),
            }
        }
    }

    fn number(&mut self) -> Result<Json> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.pos == digits_start {
            return self.err("invalid number");
        }
        if let Some(b) = self.peek() {
            if matches!(b, b'.' | b'e' | b'E') {
                return self
                    .err("floating-point numbers are outside the verdict-log/run/v1 JSON subset");
            }
        }
        // Reject leading zeros such as 01 (strict JSON).
        if self.pos - digits_start > 1 && self.bytes[digits_start] == b'0' {
            return self.err("leading zeros are not allowed");
        }
        let slice = core::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| Error::new("json: invalid utf-8 in number"))?;
        if slice.starts_with('-') {
            let n: i64 = slice
                .parse()
                .map_err(|_| Error::new(format!("json: integer out of i64 range: {slice}")))?;
            Ok(Json::Num(Num::Int(n)))
        } else {
            let n: u64 = slice
                .parse()
                .map_err(|_| Error::new(format!("json: integer out of u64 range: {slice}")))?;
            Ok(Json::Num(Num::UInt(n)))
        }
    }

    fn string(&mut self) -> Result<String> {
        match self.bump() {
            Some(b'"') => {}
            _ => return self.err("expected '\"'"),
        }
        let mut out: Vec<u8> = Vec::new();
        loop {
            let b = match self.bump() {
                Some(b) => b,
                None => return self.err("unterminated string"),
            };
            match b {
                b'"' => break,
                b'\\' => {
                    let esc = match self.bump() {
                        Some(c) => c,
                        None => return self.err("unterminated escape"),
                    };
                    match esc {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'/' => out.push(b'/'),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0c),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let ch = self.unicode_escape()?;
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        _ => return self.err("invalid escape"),
                    }
                }
                0x00..=0x1f => return self.err("raw control character in string"),
                other => out.push(other),
            }
        }
        String::from_utf8(out).map_err(|_| Error::new("json: invalid utf-8 in string"))
    }

    fn unicode_escape(&mut self) -> Result<char> {
        let hi = self.hex4()?;
        let code = if (0xD800..=0xDBFF).contains(&hi) {
            if self.bump() != Some(b'\\') || self.bump() != Some(b'u') {
                return self.err("high surrogate not followed by low surrogate");
            }
            let lo = self.hex4()?;
            if !(0xDC00..=0xDFFF).contains(&lo) {
                return self.err("invalid low surrogate");
            }
            0x10000 + (((hi - 0xD800) as u32) << 10) + (lo - 0xDC00) as u32
        } else if (0xDC00..=0xDFFF).contains(&hi) {
            return self.err("unexpected low surrogate");
        } else {
            hi as u32
        };
        char::from_u32(code).ok_or_else(|| Error::new("json: invalid unicode scalar value"))
    }

    fn hex4(&mut self) -> Result<u16> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let b = match self.bump() {
                Some(b) => b,
                None => return self.err("truncated \\u escape"),
            };
            let digit = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => return self.err("invalid hex digit"),
            };
            value = (value << 4) | digit as u16;
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_escapes() {
        let v = Json::parse(r#"{"a": [1, -2, true, null, "x\n\u00e9\ud83d\ude00"]}"#).unwrap();
        let arr = v.get("a").unwrap().as_array().unwrap();
        assert_eq!(arr[0].as_u64().unwrap(), 1);
        assert_eq!(arr[1].as_i64().unwrap(), -2);
        assert!(arr[2].as_bool().unwrap());
        assert!(matches!(arr[3], Json::Null));
        assert_eq!(arr[4].as_str().unwrap(), "x\né😀");
        assert_eq!(v.to_compact(), r#"{"a":[1,-2,true,null,"x\né😀"]}"#);
    }

    #[test]
    fn rejects_floats_and_duplicates() {
        assert!(
            Json::parse("1.5")
                .unwrap_err()
                .message()
                .contains("floating-point")
        );
        assert!(
            Json::parse(r#"{"a":1,"a":2}"#)
                .unwrap_err()
                .message()
                .contains("duplicate")
        );
    }

    #[test]
    fn depth_limit_is_exactly_max_depth() {
        // F14: MAX_DEPTH = 64 means 64 nested containers are accepted and the
        // 65th is rejected (previously 65 empty containers slipped through the
        // empty-container short-circuit).
        assert!(Json::parse(&format!("{}{}", "[".repeat(64), "]".repeat(64))).is_ok());
        assert!(Json::parse(&format!("{}{}", "[".repeat(65), "]".repeat(65))).is_err());
    }
}
