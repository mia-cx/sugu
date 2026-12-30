//! Decimal numbers as text. `float.c` follows the same rules, digit for digit.

/// `String#fixed` writes at most this many digits after the point.
pub const MOST_DIGITS: i32 = 100;

/// The text that `print` shows, which is a literal or one after a minus sign. It has the
/// fewest digits that read back as the same number when `value` is rounded to them.
pub fn text(value: f64) -> String {
    if value == 0.0 {
        return "0.0".into();
    }
    let rounded = |after| format!("{:.*e}", after, value.abs());
    let same = |text: &String| text.parse() == Ok(value.abs());
    // Seventeen digits are always enough.
    let shortest = (0..16).map(rounded).find(same);
    let shortest = shortest.unwrap_or_else(|| rounded(16));
    let (digits, exponent) = shortest.split_once('e').expect("asked for one");
    let digits = digits.replace('.', "");
    let sign = if value < 0.0 { "-" } else { "" };
    let exponent: i32 = exponent.parse().expect("a small number");
    let (whole, rest) = match exponent {
        -4..=-1 => {
            let zeros = "0".repeat(-exponent as usize - 1);
            return format!("{sign}0.{zeros}{digits}");
        }
        0..=15 => {
            let digits = format!("{digits:0<width$}", width = exponent as usize + 1);
            let (whole, rest) = digits.split_at(exponent as usize + 1);
            let rest = if rest.is_empty() { "0" } else { rest };
            return format!("{sign}{whole}.{rest}");
        }
        _ => digits.split_at(1),
    };
    let point = if rest.is_empty() { "" } else { "." };
    format!("{sign}{whole}{point}{rest}e{exponent}")
}

/// Exactly this many digits after the point. A half goes to the even digit.
pub fn fixed(value: f64, digits: usize) -> String {
    let text = format!("{:.*}", digits, value.abs());
    let zero = text.bytes().all(|b| matches!(b, b'0' | b'.'));
    let sign = if value < 0.0 && !zero { "-" } else { "" };
    sign.to_owned() + &text
}

/// Why a text isn't a Float. `std::text` knows these numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    NotANumber = 1,
    TooLarge = 2,
}

/// Reads a number as JSON writes it.
pub fn read(text: &str) -> Result<f64, ReadError> {
    fn digits(text: &str) -> (usize, &str) {
        let end = text.bytes().take_while(u8::is_ascii_digit).count();
        (end, &text[end..])
    }
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (whole, mut rest) = digits(unsigned);
    let mut valid = whole == 1 || whole > 1 && !unsigned.starts_with('0');
    if let Some(after) = rest.strip_prefix('.') {
        let (count, after) = digits(after);
        valid &= count > 0;
        rest = after;
    }
    if let Some(after) = rest.strip_prefix(['e', 'E']) {
        let (count, after) = digits(after.strip_prefix(['+', '-']).unwrap_or(after));
        valid &= count > 0;
        rest = after;
    }
    if !valid || !rest.is_empty() {
        return Err(ReadError::NotANumber);
    }
    let value: f64 = text.parse().expect("checked above");
    match value.is_finite() {
        true => Ok(value),
        false => Err(ReadError::TooLarge),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spells_numbers_so_that_they_read_back() {
        for (value, wanted) in [
            (0.0, "0.0"),
            (-0.0, "0.0"),
            (1.0, "1.0"),
            (-2.0, "-2.0"),
            (0.1 + 0.2, "0.30000000000000004"),
            (100.0, "100.0"),
            (1234567.25, "1234567.25"),
            (0.0001, "0.0001"),
            (0.00012345, "0.00012345"),
            (0.00001, "1e-5"),
            (1.5e-7, "1.5e-7"),
            (9999999999999998.0, "9999999999999998.0"),
            (1e16, "1e16"),
            (-1.5e16, "-1.5e16"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e308"),
            // Halfway between two spellings, and a power of two.
            (1097718834198879.25, "1097718834198879.2"),
            (
                f64::from_bits(0x0060_0000_0000_0000),
                "7.1202363472230444e-307",
            ),
        ] {
            assert_eq!(text(value), wanted);
            assert_eq!(read(wanted), Ok(value));
        }
    }

    #[test]
    fn rounds_to_a_fixed_number_of_digits() {
        for (value, digits, wanted) in [
            (2.675, 2, "2.67"),
            (0.125, 2, "0.12"),
            (0.375, 2, "0.38"),
            (2.5, 0, "2"),
            (-0.001, 2, "0.00"),
            (-0.0, 1, "0.0"),
            (-1.25, 1, "-1.2"),
            (1e22, 1, "10000000000000000000000.0"),
        ] {
            assert_eq!(fixed(value, digits), wanted);
        }
    }

    #[test]
    fn reads_what_json_allows_and_nothing_else() {
        for (text, wanted) in [
            ("3", 3.0),
            ("-0", 0.0),
            ("1E+5", 1e5),
            ("0.5e-1", 0.05),
            ("1.7976931348623158e308", f64::MAX),
            ("1e-999", 0.0),
        ] {
            assert_eq!(read(text), Ok(wanted), "{text}");
        }
        let wrong = "|-|+1|01|-01|1.|.5|1e|1e+|1.e5| 1|1 |0x1|inf|nan|1_000|1,5|1.5.2|--1|1e1.5|é";
        for text in wrong.split('|') {
            assert_eq!(read(text), Err(ReadError::NotANumber), "{text}");
        }
        assert_eq!(read("-1e999"), Err(ReadError::TooLarge));
    }
}
