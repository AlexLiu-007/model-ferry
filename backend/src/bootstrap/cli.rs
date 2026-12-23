use anyhow::bail;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Serve,
    Migrate,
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
        Some(other) => bail!("unknown command: {other}"),
    }
}
