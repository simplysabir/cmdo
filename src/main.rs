mod cli;
mod command_line;
mod session;
mod terminal;

use std::{
    env,
    os::unix::process::ExitStatusExt,
    process::{ExitCode, ExitStatus},
};

use cli::Invocation;

const USAGE_ERROR: u8 = 2;
const KILLED_BY_SIGNAL_BASE: i32 = 128;

fn main() -> ExitCode {
    match Invocation::parse(env::args_os().skip(1)) {
        Invocation::Help => {
            print!("{}", cli::USAGE);
            ExitCode::SUCCESS
        }
        Invocation::Version => {
            println!("cmdo {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Invocation::MissingCommand => {
            eprint!("{}", cli::USAGE);
            ExitCode::from(USAGE_ERROR)
        }
        Invocation::Run(command_line) => match session::run(&command_line) {
            Ok(status) => exit_code_of(status),
            Err(error) => {
                eprintln!("cmdo: {error}");
                ExitCode::from(error.exit_code())
            }
        },
    }
}

/// Mirrors the shell: a command killed by signal N exits with 128 + N.
fn exit_code_of(status: ExitStatus) -> ExitCode {
    let code = status
        .code()
        .or_else(|| status.signal().map(|signal| KILLED_BY_SIGNAL_BASE + signal))
        .and_then(|code| u8::try_from(code).ok())
        .unwrap_or(u8::MAX);
    ExitCode::from(code)
}
