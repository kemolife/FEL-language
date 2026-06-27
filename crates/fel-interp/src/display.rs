/// Format an `f64` to match PHP's `(string)$float` behaviour, which uses
/// C's `%.14g` format (14 significant digits, trailing zeros stripped, no
/// trailing `.`) and then appends `.0` when the result has neither a decimal
/// point nor an exponent marker.
///
/// Reference outputs (authority from the real PHP interpreter):
///   12.0              → "12.0"
///   5.0               → "5.0"
///   12.56             → "12.56"
///   π                 → "3.1415926535898"
///   e                 → "2.718281828459"
///   √2                → "1.4142135623731"
///   78.53981633974483 → "78.539816339745"
pub fn format_float(f: f64) -> String {
    // Handle special IEEE 754 values first.
    if f.is_nan() {
        return "NAN".to_string();
    }
    if f.is_infinite() {
        return if f > 0.0 {
            "INF".to_string()
        } else {
            "-INF".to_string()
        };
    }

    // PHP uses C `%.14g`: 14 significant digits, %g rules.
    // %g uses scientific notation when exp < -4 or exp >= precision (14).
    // We replicate this with the following steps:
    //   1. Compute the base-10 exponent of |f|.
    //   2. Choose fixed vs scientific notation according to %g rules.
    //   3. Format with the appropriate number of fractional digits.
    //   4. Strip trailing zeros (and a trailing lone '.').
    //   5. If no '.' or 'e'/'E' in result, append ".0".

    const PRECISION: i32 = 14; // significant digits

    if f == 0.0 {
        return "0.0".to_string();
    }

    let abs = f.abs();
    // floor(log10(abs)) gives the exponent for the leading digit.
    // `log10` can mis-round at exact powers of 10 (e.g. log10(1000.0) ≈
    // 2.9999999…), so clamp by one step in each direction.
    let mut exp = abs.log10().floor() as i32;
    if 10f64.powi(exp + 1) <= abs {
        exp += 1;
    } else if 10f64.powi(exp) > abs {
        exp -= 1;
    }

    let s = if (-4..PRECISION).contains(&exp) {
        // Fixed notation: (PRECISION - 1 - exp) fractional digits.
        let frac_digits = (PRECISION - 1 - exp).max(0) as usize;
        let raw = format!("{:.prec$}", f, prec = frac_digits);
        strip_trailing_zeros(raw)
    } else {
        // Scientific notation: (PRECISION - 1) fractional digits in mantissa.
        let raw = format!("{:.prec$e}", f, prec = (PRECISION - 1) as usize);
        // Rust uses 'e' lowercase and zero-pads the exponent differently from C.
        // Reformat to match C's %e style: sign, no leading zeros beyond one digit.
        normalise_sci(raw)
    };

    // If there is no '.' and no 'e'/'E', PHP appends ".0".
    if !s.contains('.') && !s.contains('e') && !s.contains('E') {
        format!("{}.0", s)
    } else {
        s
    }
}

/// Strip trailing zeros after the decimal point; also remove a lone trailing '.'.
fn strip_trailing_zeros(mut s: String) -> String {
    if s.contains('.') {
        // Remove trailing zeros.
        while s.ends_with('0') {
            s.pop();
        }
        // Remove the decimal point if nothing follows it.
        if s.ends_with('.') {
            s.pop();
        }
    }
    s
}

/// Normalise a Rust `{:e}` scientific-notation string to C `%e` style:
/// - lowercase 'e'
/// - sign always present after 'e'
/// - exponent has at least 1 digit, no unnecessary leading zeros
fn normalise_sci(s: String) -> String {
    // Rust format: "1.23456789012345e2" or "1.23456789012345e-2"
    // We need to strip trailing zeros from the mantissa too.
    let (mantissa_part, exp_part) = if let Some(pos) = s.find('e') {
        (&s[..pos], &s[pos + 1..])
    } else {
        return s;
    };

    let mantissa_stripped = strip_trailing_zeros(mantissa_part.to_string());

    let exp_val: i32 = exp_part.parse().unwrap_or(0);
    let exp_str = if exp_val >= 0 {
        format!("E+{}", exp_val)
    } else {
        format!("E{}", exp_val)
    };

    format!("{}{}", mantissa_stripped, exp_str)
}

#[cfg(test)]
mod tests {
    use super::format_float;

    #[test]
    fn spot_checks() {
        assert_eq!(format_float(12.0), "12.0");
        assert_eq!(format_float(5.0), "5.0");
        assert_eq!(format_float(12.56), "12.56");
        assert_eq!(format_float(std::f64::consts::PI), "3.1415926535898");
        assert_eq!(format_float(std::f64::consts::E), "2.718281828459");
        assert_eq!(format_float(2.0_f64.sqrt()), "1.4142135623731");
        assert_eq!(format_float(78.53981633974483), "78.539816339745");
    }
}
