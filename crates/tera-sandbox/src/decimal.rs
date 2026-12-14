//! The exact decimal of the comparison of two results (Dokumentasi.md section 8.4 step 5).
//!
//! Two results are compared through an exact decimal, never through a floating point
//! number: a value of 64 bits does not fit in a `f64` without a loss, and a loss in the
//! comparison of two results is a wrong verdict on a candidate.

use std::cmp::Ordering;

/// The error of a decimal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecimalError {
    /// The text holds no decimal number.
    NotANumber(String),
}

impl std::fmt::Display for DecimalError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotANumber(text) => write!(formatter, "{text} is not a decimal number"),
        }
    }
}

impl std::error::Error for DecimalError {}

/// A decimal number, exactly.
///
/// The number holds the digits on the left of the point and the digits on the right of the
/// point; its value is the whole part, plus the fraction divided by ten to the power of the
/// number of the digits of the fraction.
#[derive(Debug, Clone)]
pub struct Decimal {
    /// Whether the number is below zero.
    negative: bool,
    /// The digits on the left of the point, the most significant first.
    whole: Vec<u8>,
    /// The digits on the right of the point, the most significant first.
    fraction: Vec<u8>,
}

impl Decimal {
    /// The zero.
    #[must_use]
    pub fn zero() -> Self {
        Self {
            negative: false,
            whole: Vec::new(),
            fraction: Vec::new(),
        }
    }

    /// Read a decimal from a text.
    ///
    /// # Errors
    ///
    /// Returns [`DecimalError`] when the text holds no decimal number.
    pub fn parse(text: &str) -> Result<Self, DecimalError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(DecimalError::NotANumber(text.to_string()));
        }
        let (body, exponent) = match text.find(['e', 'E']) {
            Some(at) => {
                let exponent = text[at + 1..]
                    .parse::<i32>()
                    .map_err(|_| DecimalError::NotANumber(text.to_string()))?;
                (&text[..at], exponent)
            }
            None => (text, 0),
        };
        let (body, negative) = match body.strip_prefix('-') {
            Some(rest) => (rest, true),
            None => (body.strip_prefix('+').unwrap_or(body), false),
        };
        let (whole, fraction) = match body.split_once('.') {
            Some((whole, fraction)) => (whole, fraction),
            None => (body, ""),
        };
        if whole.is_empty() && fraction.is_empty() {
            return Err(DecimalError::NotANumber(text.to_string()));
        }
        if !whole.chars().all(|c| c.is_ascii_digit())
            || !fraction.chars().all(|c| c.is_ascii_digit())
        {
            return Err(DecimalError::NotANumber(text.to_string()));
        }
        let mut number = Self {
            negative,
            whole: whole.bytes().map(|c| c - b'0').collect(),
            fraction: fraction.bytes().map(|c| c - b'0').collect(),
        };
        number.apply_exponent(exponent);
        number.trim();
        Ok(number)
    }

    /// Move the point of the number by an exponent.
    fn apply_exponent(&mut self, exponent: i32) {
        if exponent == 0 {
            return;
        }
        if exponent > 0 {
            let exponent = u32::try_from(exponent).unwrap_or(u32::MAX);
            let mut left = exponent;
            while left > 0 {
                if self.fraction.is_empty() {
                    self.whole.push(0);
                } else {
                    let digit = self.fraction.remove(0);
                    self.whole.push(digit);
                }
                left -= 1;
            }
        } else {
            let exponent = exponent.unsigned_abs();
            for _ in 0..exponent {
                match self.whole.pop() {
                    Some(digit) => self.fraction.insert(0, digit),
                    None => self.fraction.insert(0, 0),
                }
            }
        }
    }

    /// Drop the leading zeros of the whole part and the trailing zeros of the fraction.
    fn trim(&mut self) {
        let first = self
            .whole
            .iter()
            .position(|digit| *digit != 0)
            .unwrap_or(self.whole.len());
        self.whole.drain(..first);
        while self.fraction.last() == Some(&0) {
            self.fraction.pop();
        }
        if self.whole.is_empty() && self.fraction.is_empty() {
            self.negative = false;
        }
    }

    /// Whether the number is the zero.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.whole.iter().all(|digit| *digit == 0) && self.fraction.iter().all(|digit| *digit == 0)
    }

    /// The number of the digits on the right of the point.
    #[must_use]
    pub fn scale(&self) -> u32 {
        u32::try_from(self.fraction.len()).unwrap_or(u32::MAX)
    }

    /// Round the number to a number of digits on the right of the point.
    ///
    /// The rounding is the one of PostgreSQL: a dropped digit that is at least five rounds
    /// the digit that is kept away from zero.
    #[must_use]
    pub fn round(&self, digits: u8) -> Self {
        let keep = usize::from(digits);
        let mut number = self.clone();
        if number.fraction.len() > keep {
            let round_up = number.fraction[keep] >= 5;
            number.fraction.truncate(keep);
            if round_up {
                number.increment();
            }
        } else {
            number
                .fraction
                .extend(std::iter::repeat_n(0u8, keep - number.fraction.len()));
        }
        number
    }

    /// Add one to the number, and carry from the fraction to the whole part.
    fn increment(&mut self) {
        let fraction_len = self.fraction.len();
        let mut digits = self.whole.clone();
        digits.extend_from_slice(&self.fraction);
        let mut at = digits.len();
        loop {
            if at == 0 {
                digits.insert(0, 1);
                break;
            }
            at -= 1;
            if digits[at] == 9 {
                digits[at] = 0;
            } else {
                digits[at] += 1;
                break;
            }
        }
        self.whole = digits[..digits.len() - fraction_len].to_vec();
        self.fraction = digits[digits.len() - fraction_len..].to_vec();
    }

    /// The whole part and the fraction of the number, the fraction of a given scale.
    fn parts(&self, scale: u32) -> (Vec<u8>, Vec<u8>) {
        let whole = self.whole.clone();
        let mut fraction = self.fraction.clone();
        if fraction.len() > scale as usize {
            fraction.truncate(scale as usize);
        } else {
            fraction.extend(std::iter::repeat_n(0u8, scale as usize - fraction.len()));
        }
        (whole, fraction)
    }
}

impl std::fmt::Display for Decimal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_zero() {
            return write!(formatter, "0");
        }
        if self.negative {
            write!(formatter, "-")?;
        }
        if self.whole.is_empty() {
            write!(formatter, "0")?;
        } else {
            for digit in &self.whole {
                write!(formatter, "{digit}")?;
            }
        }
        if !self.fraction.is_empty() {
            write!(formatter, ".")?;
            for digit in &self.fraction {
                write!(formatter, "{digit}")?;
            }
        }
        Ok(())
    }
}

impl PartialEq for Decimal {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Decimal {}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        if let (true, true) = (self.is_zero(), other.is_zero()) {
            return Ordering::Equal;
        }
        match (self.negative, other.negative) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (true, true) => other.cmp_magnitude(self),
            (false, false) => self.cmp_magnitude(other),
        }
    }
}

impl Decimal {
    /// Compare the magnitudes of two numbers.
    fn cmp_magnitude(&self, other: &Self) -> Ordering {
        let scale = self.scale().max(other.scale());
        let (left_whole, left_fraction) = self.parts(scale);
        let (right_whole, right_fraction) = other.parts(scale);
        match left_whole.len().cmp(&right_whole.len()) {
            Ordering::Equal => {}
            other => return other,
        }
        match left_whole.cmp(&right_whole) {
            Ordering::Equal => {}
            other => return other,
        }
        left_fraction.cmp(&right_fraction)
    }
}

#[cfg(test)]
mod tests {
    use super::Decimal;

    #[test]
    fn a_decimal_is_read_exactly() {
        let number = Decimal::parse("9007199254740993.15").expect("the decimal");
        assert_eq!(number.to_string(), "9007199254740993.15");
    }

    #[test]
    fn two_decimals_of_the_same_value_are_equal() {
        let left = Decimal::parse("1.50").expect("the decimal");
        let right = Decimal::parse("1.5").expect("the decimal");
        assert_eq!(left, right, "the two decimals hold the same value");
    }

    #[test]
    fn a_decimal_is_rounded_away_from_zero() {
        assert_eq!(
            Decimal::parse("1.005")
                .expect("the decimal")
                .round(2)
                .to_string(),
            "1.01"
        );
        assert_eq!(
            Decimal::parse("-1.005")
                .expect("the decimal")
                .round(2)
                .to_string(),
            "-1.01"
        );
        assert_eq!(
            Decimal::parse("1.004")
                .expect("the decimal")
                .round(2)
                .to_string(),
            "1.00"
        );
        assert_eq!(
            Decimal::parse("9.99")
                .expect("the decimal")
                .round(1)
                .to_string(),
            "10.0"
        );
    }

    #[test]
    fn a_decimal_is_ordered() {
        let small = Decimal::parse("1.5").expect("the decimal");
        let large = Decimal::parse("1.51").expect("the decimal");
        assert!(small < large, "the smaller decimal is smaller");
        let negative = Decimal::parse("-2").expect("the decimal");
        assert!(negative < small, "the negative decimal is smaller");
        let ten = Decimal::parse("10").expect("the decimal");
        assert!(
            ten > small,
            "the two decimals are not ordered by their text"
        );
    }

    #[test]
    fn a_text_that_is_not_a_decimal_is_refused() {
        assert!(Decimal::parse("abc").is_err(), "the text is refused");
        assert!(Decimal::parse("").is_err(), "the empty text is refused");
        assert!(Decimal::parse("1.2.3").is_err(), "the text is refused");
    }
}
