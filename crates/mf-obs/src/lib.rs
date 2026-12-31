pub mod request_id;

use std::io::{self, IsTerminal};
use thiserror::Error;
use tracing_subscriber::EnvFilter;

#[derive(Debug, Error)]
pub enum ObsError {
    #[error("invalid value for environment variable LOG_LEVEL: {0}")]
    InvalidLogLevel(String),
    #[error("failed to install tracing subscriber")]
    Subscriber,
}

pub fn init_tracing(log_level: &str) -> Result<(), ObsError> {
    let filter =
        EnvFilter::try_new(log_level).map_err(|err| ObsError::InvalidLogLevel(err.to_string()))?;
    let ansi = io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(ansi)
        .try_init()
        .map_err(|_| ObsError::Subscriber)
}

pub fn redact_credentials(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(position) = rest.find("://") {
        let split_at = position + 3;
        let (head, tail) = rest.split_at(split_at);
        output.push_str(head);
        let end = tail
            .find(|character: char| {
                matches!(character, '/' | '?' | '#' | ',' | '"' | '\'' | ' ')
                    || character.is_whitespace()
            })
            .unwrap_or(tail.len());
        let authority = &tail[..end];
        match (authority.rfind('@'), authority.find(':')) {
            (Some(at), Some(colon)) if colon < at => {
                output.push_str(&authority[..colon + 1]);
                output.push_str("***");
                output.push_str(&authority[at..]);
            }
            _ => output.push_str(authority),
        }
        rest = &tail[end..];
    }
    output.push_str(rest);
    output
}
