//! Dependency-free date/time utilities for the FEL interpreter.
//!
//! All functions operate in UTC.  The calendar algorithms are Howard Hinnant's
//! well-known civil/days formulas (integer-only, no external crate required).

use std::time::{SystemTime, UNIX_EPOCH};

// ── Civil calendar algorithms (Howard Hinnant) ────────────────────────────────

/// Convert a proleptic Gregorian (y, m, d) to days since 1970-01-01.
/// `m` is 1-based (1 = January).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + (d - 1); // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146097 + doe - 719468
}

/// Convert days since 1970-01-01 to (year, month, day) in UTC.
/// `month` and `day` are 1-based.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

// ── Public API ────────────────────────────────────────────────────────────────

/// Return the current Unix timestamp (seconds since 1970-01-01 00:00:00 UTC).
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Format a Unix timestamp using a subset of PHP `date()` format codes (UTC).
///
/// Supported codes: `Y y m n d j H G i s`.  Any other character is copied verbatim.
pub fn format(ts: i64, fmt: &str) -> String {
    let days = ts.div_euclid(86400);
    let secs = ts.rem_euclid(86400);

    let (year, month, day) = civil_from_days(days);
    let hour = secs / 3600;
    let minute = (secs % 3600) / 60;
    let second = secs % 60;

    let mut out = String::with_capacity(fmt.len() + 8);
    for ch in fmt.chars() {
        match ch {
            'Y' => out.push_str(&format!("{:04}", year)),
            'y' => out.push_str(&format!("{:02}", year.rem_euclid(100))),
            'm' => out.push_str(&format!("{:02}", month)),
            'n' => out.push_str(&month.to_string()),
            'd' => out.push_str(&format!("{:02}", day)),
            'j' => out.push_str(&day.to_string()),
            'H' => out.push_str(&format!("{:02}", hour)),
            'G' => out.push_str(&hour.to_string()),
            'i' => out.push_str(&format!("{:02}", minute)),
            's' => out.push_str(&format!("{:02}", second)),
            other => out.push(other),
        }
    }
    out
}

/// Parse a UTC date string into a Unix timestamp.
///
/// Accepted formats: `"Y-m-d H:i:s"` and `"Y-m-d"`.
/// Returns `0` on any parse failure (mirrors PHP `strtotime(...) ?: 0`).
pub fn parse(s: &str) -> i64 {
    // Try "Y-m-d H:i:s" first (19 chars minimum: "1970-01-01 00:00:00")
    let s = s.trim();

    // Helper: parse a decimal integer from a string slice, returning None on failure.
    fn parse_int(s: &str) -> Option<i64> {
        s.parse::<i64>().ok()
    }

    // "Y-m-d H:i:s"
    if s.len() >= 19 {
        let date_part = &s[..10];
        let rest = &s[10..];
        // rest must start with " " or "T"
        if rest.starts_with(' ') || rest.starts_with('T') {
            let time_part = &rest[1..];
            if let Some((y, m, d)) = parse_date_part(date_part) {
                if let Some((h, mi, se)) = parse_time_part(time_part) {
                    let days = days_from_civil(y, m as i64, d as i64);
                    return days * 86400 + h * 3600 + mi * 60 + se;
                }
            }
        }
        // Fall through and try "Y-m-d" if the above failed.
        let _ = parse_int; // suppress unused warning
    }

    // "Y-m-d" (exactly 10 chars)
    if s.len() >= 10 {
        if let Some((y, m, d)) = parse_date_part(&s[..10]) {
            let days = days_from_civil(y, m as i64, d as i64);
            return days * 86400;
        }
    }

    0
}

fn parse_date_part(s: &str) -> Option<(i64, u32, u32)> {
    // Expects "YYYY-MM-DD"
    if s.len() < 10 {
        return None;
    }
    let y = s[0..4].parse::<i64>().ok()?;
    if s.as_bytes().get(4) != Some(&b'-') {
        return None;
    }
    let m = s[5..7].parse::<u32>().ok()?;
    if s.as_bytes().get(7) != Some(&b'-') {
        return None;
    }
    let d = s[8..10].parse::<u32>().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some((y, m, d))
}

fn parse_time_part(s: &str) -> Option<(i64, i64, i64)> {
    // Expects "HH:MM:SS" (at least 8 chars)
    if s.len() < 8 {
        return None;
    }
    let h = s[0..2].parse::<i64>().ok()?;
    if s.as_bytes().get(2) != Some(&b':') {
        return None;
    }
    let m = s[3..5].parse::<i64>().ok()?;
    if s.as_bytes().get(5) != Some(&b':') {
        return None;
    }
    let se = s[6..8].parse::<i64>().ok()?;
    if !(0..24).contains(&h) || !(0..60).contains(&m) || !(0..60).contains(&se) {
        return None;
    }
    Some((h, m, se))
}

/// Return the absolute difference between two timestamps in seconds.
/// Uses i128 to avoid overflow panics on extreme values (e.g., i64::MIN and i64::MAX).
pub fn diff(a: i64, b: i64) -> i64 {
    ((b as i128) - (a as i128))
        .unsigned_abs()
        .min(i64::MAX as u128) as i64
}

/// Add `secs` seconds to a timestamp.
/// Saturates on overflow (returns i64::MAX if overflow would occur).
pub fn add(ts: i64, secs: i64) -> i64 {
    ts.saturating_add(secs)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_round_trip() {
        // 1970-01-01 must be day 0
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));

        // 2025-01-01 = 1735689600 / 86400 = 20089 days
        assert_eq!(days_from_civil(2025, 1, 1), 20089);
        assert_eq!(civil_from_days(20089), (2025, 1, 1));
    }

    #[test]
    fn format_epoch() {
        assert_eq!(format(0, "Y-m-d H:i:s"), "1970-01-01 00:00:00");
    }

    #[test]
    fn diff_normal() {
        assert_eq!(diff(1000, 5000), 4000);
        assert_eq!(diff(5000, 1000), 4000);
    }

    #[test]
    fn diff_extreme() {
        // diff(i64::MIN, i64::MAX) must not panic and clamp to i64::MAX
        let result = diff(i64::MIN, i64::MAX);
        assert_eq!(result, i64::MAX);
    }

    #[test]
    fn add_normal() {
        assert_eq!(add(1000, 86400), 87400);
    }

    #[test]
    fn add_saturate() {
        // add(i64::MAX, 1) must not panic and saturate to i64::MAX
        let result = add(i64::MAX, 1);
        assert_eq!(result, i64::MAX);
    }
}
