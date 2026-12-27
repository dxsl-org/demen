//! Value formatting rules (`vnd`, `usd`, `int`, `numN`, `pctN`) for `.demen` sheets and inline expressions.
use serde::{Deserialize, Serialize};

use crate::calc::CellVal;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum FormatSpec {
    #[default]
    Auto,
    Int,
    Num(u8),
    Pct(u8),
    Vnd,
    Usd,
}

impl FormatSpec {
    /// Parses a format token such as `"vnd"`, `"usd"`, `"int"`, `"num2"`, `"pct1"`, or `"auto"`.
    pub fn parse(spec: &str) -> Option<Self> {
        let lower = spec.trim().to_ascii_lowercase();
        match lower.as_str() {
            "" | "auto" => Some(Self::Auto),
            "int" => Some(Self::Int),
            "vnd" => Some(Self::Vnd),
            "usd" => Some(Self::Usd),
            "num" => Some(Self::Num(2)),
            "pct" => Some(Self::Pct(1)),
            _ if lower.starts_with("num") => {
                let digits = lower.strip_prefix("num")?.parse::<u8>().ok()?;
                Some(Self::Num(digits.min(8)))
            }
            _ if lower.starts_with("pct") => {
                let digits = lower.strip_prefix("pct")?.parse::<u8>().ok()?;
                Some(Self::Pct(digits.min(8)))
            }
            _ => None,
        }
    }
}

/// Formats a [`CellVal`] according to a [`FormatSpec`].
pub fn format_value(val: &CellVal, spec: FormatSpec) -> String {
    match val {
        CellVal::Empty => String::new(),
        CellVal::Text(s) => s.clone(),
        CellVal::Bool(b) => {
            if *b {
                "TRUE".to_owned()
            } else {
                "FALSE".to_owned()
            }
        }
        CellVal::Error(e) => e.code(),
        CellVal::Number(n) => format_number(*n, spec),
    }
}

fn format_number(n: f64, spec: FormatSpec) -> String {
    if !n.is_finite() {
        return "#NUM!".to_owned();
    }
    let clean = if n.abs() < 1e-12 { 0.0 } else { n };
    match spec {
        FormatSpec::Auto => {
            if (clean - clean.round()).abs() < 1e-9 && clean.abs() < 1e15 {
                format!("{}", clean.round() as i64)
            } else {
                let s = format!("{clean:.6}");
                s.trim_end_matches('0').trim_end_matches('.').to_owned()
            }
        }
        FormatSpec::Int => format_grouped(clean, 0, '.', ','),
        FormatSpec::Num(decimals) => format_grouped(clean, decimals, '.', ','),
        FormatSpec::Pct(decimals) => {
            format!("{}%", format_grouped(clean * 100.0, decimals, '.', ','))
        }
        FormatSpec::Vnd => format!("{} ₫", format_grouped(clean, 0, '.', ',')),
        FormatSpec::Usd => {
            if clean < 0.0 {
                format!("-${}", format_grouped(-clean, 2, ',', '.'))
            } else {
                format!("${}", format_grouped(clean, 2, ',', '.'))
            }
        }
    }
}

fn format_grouped(value: f64, decimals: u8, thousands_sep: char, decimal_sep: char) -> String {
    let neg = value < 0.0;
    let abs = value.abs();
    let fixed = format!("{abs:.prec$}", prec = decimals as usize);
    let (int_part, frac_part) = match fixed.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (fixed.as_str(), None),
    };
    let grouped_int = group_thousands(int_part, thousands_sep);
    let mut out = String::with_capacity(grouped_int.len() + decimals as usize + 3);
    if neg && !(grouped_int == "0" && frac_part.is_none_or(|f| f.chars().all(|c| c == '0'))) {
        out.push('-');
    }
    out.push_str(&grouped_int);
    if let Some(frac) = frac_part
        && decimals > 0
    {
        out.push(decimal_sep);
        out.push_str(frac);
    }
    out
}

fn group_thousands(digits: &str, sep: char) -> String {
    let len = digits.len();
    if len <= 3 {
        return digits.to_owned();
    }
    let mut out = String::with_capacity(len + len / 3);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_vietnamese_and_usd_numbers() {
        assert_eq!(
            format_value(&CellVal::Number(3_330_000_000.0), FormatSpec::Vnd),
            "3.330.000.000 ₫"
        );
        assert_eq!(
            format_value(&CellVal::Number(1.11), FormatSpec::Pct(1)),
            "111,0%"
        );
        assert_eq!(
            format_value(&CellVal::Number(1234.5), FormatSpec::Num(2)),
            "1.234,50"
        );
        assert_eq!(
            format_value(&CellVal::Number(-1234.5), FormatSpec::Usd),
            "-$1,234.50"
        );
    }
}
