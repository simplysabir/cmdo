mod cli;
mod clipboard;
mod command_line;
mod recording;
mod session;
mod setup;
mod terminal;
mod terminal_text;
mod transcript;

use std::{
    env,
    io::{self, IsTerminal},
    process::ExitCode,
};

use cli::Invocation;
use command_line::CommandLine;

const USAGE_ERROR: u8 = 2;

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
        Invocation::Setup => match setup::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("cmdo: setup failed: {error}");
                ExitCode::FAILURE
            }
        },
        Invocation::Run(command_line) => run_and_copy(&command_line),
    }
}

/// The exit code is always the command's, even when copying fails.
fn run_and_copy(command_line: &CommandLine) -> ExitCode {
    let completed = match session::run(command_line) {
        Ok(completed) => completed,
        Err(error) => {
            eprintln!("cmdo: {error}");
            return ExitCode::from(error.exit_code());
        }
    };

    let transcript = transcript::render(command_line, &completed.recording, completed.exit_code);
    match clipboard::copy(&transcript) {
        Ok(()) => print_status(&copied_message(transcript.lines().count())),
        Err(error) => print_status(&format!("could not copy to the clipboard: {error}")),
    }

    ExitCode::from(completed.exit_code)
}

fn copied_message(line_count: usize) -> String {
    let unit = if line_count == 1 { "line" } else { "lines" };
    format!("copied {line_count} {unit}")
}

/// Dimmed on a terminal so it reads as a note, not as command output.
fn print_status(message: &str) {
    if io::stderr().is_terminal() {
        eprintln!("\x1b[2mcmdo: {message}\x1b[0m");
    } else {
        eprintln!("cmdo: {message}");
    }
}
