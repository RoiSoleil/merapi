fn split_scientific(text: &str) -> (bool, String, i32) {
    let (negative, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text, "0"));
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    (negative, digits.to_string(), exponent.parse().unwrap_or(0))
}

fn even_tie<T: std::fmt::LowerExp + std::str::FromStr + PartialEq>(
    value: T,
    digits: &str,
) -> Option<String> {
    let (rest, last) = digits.split_at(digits.len() - 1);
    let last: u8 = last.parse().ok().filter(|d| d % 2 == 1)?;
    let longer = format!("{value:.*e}", digits.len());
    let (_, longer, _) = split_scientific(&longer);
    let even = [last - 1, last + 1].into_iter().find(|even| {
        let below = last.min(*even);
        *even < 10 && longer == format!("{rest}{below}5")
    })?;
    let (_, exact, exponent) = split_scientific(&format!("{value:.1100e}"));
    let even = format!("{rest}{even}");
    let text = format!("{}.{}e{exponent}", &even[..1], &even[1..]);
    let found = text.parse::<T>().ok()?;
    let positive = format!("{value:e}");
    let same = format!("{found:e}") == positive.trim_start_matches('-');
    (exact == longer && same).then_some(even)
}

fn render(negative: bool, digits: &str, exponent: i32) -> String {
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    if (-3..7).contains(&exponent) {
        if exponent < 0 {
            out.push_str("0.");
            for _ in 0..(-exponent - 1) {
                out.push('0');
            }
            out.push_str(digits);
        } else {
            let int_len = exponent as usize + 1;
            if digits.len() <= int_len {
                out.push_str(digits);
                for _ in digits.len()..int_len {
                    out.push('0');
                }
                out.push_str(".0");
            } else {
                out.push_str(&digits[..int_len]);
                out.push('.');
                out.push_str(&digits[int_len..]);
            }
        }
    } else {
        out.push_str(&digits[..1]);
        out.push('.');
        if digits.len() > 1 {
            out.push_str(&digits[1..]);
        } else {
            out.push('0');
        }
        out.push('E');
        out.push_str(&exponent.to_string());
    }
    out
}

pub fn double_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0.0"
        } else {
            "0.0"
        }
        .to_string();
    }
    let (negative, mut digits, mut exponent) = split_scientific(&format!("{value:e}"));
    if digits.len() == 1 {
        let two = format!("{value:.1e}");
        if two.parse::<f64>().ok() == Some(value) {
            let (_, d, e) = split_scientific(&two);
            digits = d;
            exponent = e;
        }
    }
    if let Some(even) = even_tie(value, &digits) {
        digits = even;
    }
    render(negative, &digits, exponent)
}

pub fn float_to_string(value: f32) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0.0"
        } else {
            "0.0"
        }
        .to_string();
    }
    let (negative, mut digits, mut exponent) = split_scientific(&format!("{value:e}"));
    if digits.len() == 1 {
        let two = format!("{value:.1e}");
        if two.parse::<f32>().ok() == Some(value) {
            let (_, d, e) = split_scientific(&two);
            digits = d;
            exponent = e;
        }
    }
    if let Some(even) = even_tie(value, &digits) {
        digits = even;
    }
    render(negative, &digits, exponent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doubles_like_java() {
        assert_eq!(double_to_string(1.0), "1.0");
        assert_eq!(double_to_string(0.1), "0.1");
        assert_eq!(double_to_string(-2.5), "-2.5");
        assert_eq!(double_to_string(100.0), "100.0");
        assert_eq!(double_to_string(1234567.0), "1234567.0");
        assert_eq!(double_to_string(1.0e7), "1.0E7");
        assert_eq!(double_to_string(12345678.9), "1.23456789E7");
        assert_eq!(double_to_string(0.001), "0.001");
        assert_eq!(double_to_string(0.0001), "1.0E-4");
        assert_eq!(
            double_to_string(f64::MIN_POSITIVE * 0.0 + 4.9e-324),
            "4.9E-324"
        );
        assert_eq!(double_to_string(f64::MAX), "1.7976931348623157E308");
        assert_eq!(double_to_string(1.0 / 3.0), "0.3333333333333333");
        assert_eq!(double_to_string(2e23), "2.0E23");
        assert_eq!(double_to_string(-0.0), "-0.0");
    }

    #[test]
    fn floats_like_java() {
        assert_eq!(float_to_string(1.0), "1.0");
        assert_eq!(float_to_string(0.1), "0.1");
        assert_eq!(float_to_string(1.0e10), "1.0E10");
        assert_eq!(float_to_string(3.4028235e38), "3.4028235E38");
        assert_eq!(float_to_string(1.4e-45), "1.4E-45");
        assert_eq!(float_to_string(1.0 / 3.0), "0.33333334");
    }

    #[test]
    fn ties_choose_the_even_digit() {
        assert_eq!(double_to_string(2f64.powi(-25)), "2.9802322387695312E-8");
        assert_eq!(
            double_to_string(-(2f64.powi(-25))),
            "-2.9802322387695312E-8"
        );
        assert_eq!(
            double_to_string(26388279066624.062),
            "2.6388279066624062E13"
        );
    }
}
