use anyhow::bail;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Serve,
    Migrate,
    NotifyExpiry,
    SendTestPasswordResetEmail(String),
}

pub fn parse_command() -> anyhow::Result<Command> {
    parse_args(std::env::args().skip(1))
}

fn parse_args(mut args: impl Iterator<Item = String>) -> anyhow::Result<Command> {
    match args.next().as_deref() {
        None => Ok(Command::Serve),
        Some("migrate") => {
            if args.next().is_some() {
                bail!("unexpected arguments after migrate");
            }
            Ok(Command::Migrate)
        }
        Some("notify-expiry") => {
            if args.next().is_some() {
                bail!("unexpected arguments after notify-expiry");
            }
            Ok(Command::NotifyExpiry)
        }
        Some("send-test-password-reset-email") => {
            let recipient = args.next().ok_or_else(|| {
                anyhow::anyhow!("missing recipient for send-test-password-reset-email")
            })?;
            if args.next().is_some() {
                bail!("unexpected arguments after send-test-password-reset-email");
            }
            Ok(Command::SendTestPasswordResetEmail(recipient))
        }
        Some(other) => bail!("unknown command: {other}"),
    }
}
