pub fn currency_is_valid(currency: &str) -> bool {
    !currency.is_empty() && currency.chars().count() <= 8
}
