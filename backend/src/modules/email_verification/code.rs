use rand::rngs::OsRng;
use rand::Rng;

pub const CODE_DIGITS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyOutcome {
    Matched,
    Mismatch,
    Missing,
}

pub fn generate_code() -> String {
    let value = OsRng.gen_range(0..1_000_000u32);
    format!("{value:0width$}", width = CODE_DIGITS)
}

pub fn code_format_is_valid(code: &str) -> bool {
    code.len() == CODE_DIGITS && code.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_codes_are_six_digits() {
        for _ in 0..32 {
            let code = generate_code();
            assert!(code_format_is_valid(&code), "{code}");
        }
        assert!(!code_format_is_valid("12345"));
        assert!(!code_format_is_valid("12345a"));
        assert!(!code_format_is_valid("１２３４５６"));
    }
}
