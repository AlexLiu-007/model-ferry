//! 精确有理数运算：全部基于 i128，禁止浮点。

use crate::model::PriceError;
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rational {
    pub(crate) num: i128,
    pub(crate) den: i128,
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    if a == 0 {
        1
    } else {
        a
    }
}

impl Rational {
    pub(crate) fn new(num: i128, den: i128) -> Result<Self, PriceError> {
        if den == 0 {
            return Err(PriceError::InvalidRequest("zero denominator".to_owned()));
        }
        let (num, den) = if den < 0 {
            (
                num.checked_neg().ok_or(PriceError::Overflow)?,
                den.checked_neg().ok_or(PriceError::Overflow)?,
            )
        } else {
            (num, den)
        };
        let divisor = gcd(num, den);
        Ok(Self {
            num: num / divisor,
            den: den / divisor,
        })
    }

    pub(crate) fn from_int(value: i128) -> Self {
        Self { num: value, den: 1 }
    }

    pub(crate) fn is_zero(&self) -> bool {
        self.num == 0
    }

    pub(crate) fn is_negative(&self) -> bool {
        self.num < 0
    }

    pub(crate) fn add(self, other: Self) -> Result<Self, PriceError> {
        let left = self
            .num
            .checked_mul(other.den)
            .ok_or(PriceError::Overflow)?;
        let right = other
            .num
            .checked_mul(self.den)
            .ok_or(PriceError::Overflow)?;
        let num = left.checked_add(right).ok_or(PriceError::Overflow)?;
        let den = self
            .den
            .checked_mul(other.den)
            .ok_or(PriceError::Overflow)?;
        Self::new(num, den)
    }

    pub(crate) fn mul(self, other: Self) -> Result<Self, PriceError> {
        let g1 = gcd(self.num, other.den);
        let g2 = gcd(other.num, self.den);
        let a = self.num / g1;
        let d = other.den / g1;
        let b = other.num / g2;
        let c = self.den / g2;
        let num = a.checked_mul(b).ok_or(PriceError::Overflow)?;
        let den = c.checked_mul(d).ok_or(PriceError::Overflow)?;
        Self::new(num, den)
    }

    pub(crate) fn div(self, other: Self) -> Result<Self, PriceError> {
        if other.num == 0 {
            return Err(PriceError::InvalidRequest("division by zero".to_owned()));
        }
        let inverted = Self {
            num: other.den,
            den: other.num,
        };
        self.mul(inverted)
    }

    pub(crate) fn compare(self, other: Self) -> Result<Ordering, PriceError> {
        let left = self
            .num
            .checked_mul(other.den)
            .ok_or(PriceError::Overflow)?;
        let right = other
            .num
            .checked_mul(self.den)
            .ok_or(PriceError::Overflow)?;
        Ok(left.cmp(&right))
    }

    /// 四舍五入（绝对值 half-up）：0.5 -> 1，-0.5 -> -1。
    pub(crate) fn round_half_up(&self) -> Result<i128, PriceError> {
        let doubled = self.num.checked_mul(2).ok_or(PriceError::Overflow)?;
        let abs = doubled.checked_abs().ok_or(PriceError::Overflow)?;
        let den = self.den.checked_mul(2).ok_or(PriceError::Overflow)?;
        let rounded = abs.checked_add(self.den).ok_or(PriceError::Overflow)?;
        let value = rounded / den;
        if self.num < 0 {
            value.checked_neg().ok_or(PriceError::Overflow)
        } else {
            Ok(value)
        }
    }

    pub(crate) fn to_i64(self) -> Result<i64, PriceError> {
        i64::try_from(self.num).map_err(|_| PriceError::Overflow)
    }

    pub(crate) fn parse_decimal(raw: &str) -> Option<Self> {
        let text = raw.trim();
        if text.is_empty() {
            return None;
        }
        let (negative, rest) = match text.as_bytes()[0] {
            b'-' => (true, &text[1..]),
            b'+' => (false, &text[1..]),
            _ => (false, text),
        };
        if rest.is_empty() {
            return None;
        }
        let (int_part, frac_part) = match rest.split_once('.') {
            Some((int_part, frac_part)) => (int_part, frac_part),
            None => (rest, ""),
        };
        if !int_part.chars().all(|c| c.is_ascii_digit())
            || !frac_part.chars().all(|c| c.is_ascii_digit())
            || (int_part.is_empty() && frac_part.is_empty())
        {
            return None;
        }
        if int_part.len() + frac_part.len() > 34 {
            return None;
        }
        let mut num: i128 = 0;
        for ch in int_part.chars().chain(frac_part.chars()) {
            let digit = ch.to_digit(10)? as i128;
            num = num.checked_mul(10)?.checked_add(digit)?;
        }
        let mut den: i128 = 1;
        for _ in 0..frac_part.len() {
            den = den.checked_mul(10)?;
        }
        if negative {
            num = num.checked_neg()?;
        }
        Self::new(num, den).ok()
    }

    pub(crate) fn format_decimal(&self) -> String {
        if self.den == 1 {
            return self.num.to_string();
        }
        Self::format_ratio(self.num, self.den)
    }

    fn format_ratio(num: i128, den: i128) -> String {
        // 仅用于把十进制分母的结果格式化为 JSON 数字字符串（den 为 2/5 的幂）。
        let negative = num < 0;
        let abs = num.abs();
        let int_part = abs / den;
        let mut remainder = abs % den;
        let mut digits = String::new();
        let mut guard = 0;
        while remainder != 0 && guard < 30 {
            remainder = remainder
                .checked_mul(10)
                .expect("decimal remainder multiplication cannot overflow");
            let digit = remainder / den;
            remainder %= den;
            digits.push(char::from(b'0' + digit as u8));
            guard += 1;
        }
        while digits.ends_with('0') {
            digits.pop();
        }
        let sign = if negative { "-" } else { "" };
        if digits.is_empty() {
            format!("{sign}{int_part}")
        } else {
            format!("{sign}{int_part}.{digits}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rational_round_half_up_semantics() {
        assert_eq!(Rational::new(1, 2).unwrap().round_half_up().unwrap(), 1);
        assert_eq!(Rational::new(3, 2).unwrap().round_half_up().unwrap(), 2);
        assert_eq!(Rational::new(5, 2).unwrap().round_half_up().unwrap(), 3);
        assert_eq!(Rational::new(-1, 2).unwrap().round_half_up().unwrap(), -1);
        assert_eq!(Rational::new(-3, 2).unwrap().round_half_up().unwrap(), -2);
        assert_eq!(Rational::new(49, 100).unwrap().round_half_up().unwrap(), 0);
        assert_eq!(Rational::new(50, 100).unwrap().round_half_up().unwrap(), 1);
        assert_eq!(Rational::new(51, 100).unwrap().round_half_up().unwrap(), 1);
    }

    #[test]
    fn rational_arithmetic_and_parsing() {
        let a = Rational::parse_decimal("7.242").unwrap();
        assert_eq!(a, Rational::new(3621, 500).unwrap());
        let b = Rational::parse_decimal("-0.5").unwrap();
        assert_eq!(b, Rational::new(-1, 2).unwrap());
        assert!(Rational::parse_decimal("abc").is_none());
        assert!(Rational::parse_decimal("").is_none());
        let sum = Rational::from_int(2).add(b).unwrap();
        assert_eq!(sum, Rational::new(3, 2).unwrap());
        let product = Rational::new(1, 3)
            .unwrap()
            .mul(Rational::new(3, 4).unwrap())
            .unwrap();
        assert_eq!(product, Rational::new(1, 4).unwrap());
        assert_eq!(product.format_decimal(), "0.25");
        assert_eq!(Rational::from_int(5).format_decimal(), "5");
    }
}
