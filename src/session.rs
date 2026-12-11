use std::{
    fmt,
    io::{self, IsTerminal, Read, Write},
    os::unix::process::ExitStatusExt,
    process::{ExitStatus, Stdio},
    sync::Arc,
    thread,
};

use pty_process::blocking::Pty;
use rustix::io::Errno;
use signal_hook::{consts::SIGWINCH, iterator::Signals};

use crate::{
    command_line::CommandLine,
    terminal::{self, RawMode},
};

const OUTPUT_CHUNK_SIZE: usize = 64 * 1024;
const COMMAND_NOT_FOUND: u8 = 127;
const COMMAND_NOT_EXECUTABLE: u8 = 126;
const INTERNAL_FAILURE: u8 = 1;
const KILLED_BY_SIGNAL_BASE: i32 = 128;

pub(crate) struct CompletedCommand {
    pub(crate) exit_code: u8,
    /// Everything the command wrote to the terminal, escape sequences included.
    pub(crate) raw_output: Vec<u8>,
}

/// Runs the command inside a pseudo-terminal (PTY) and shows its output live.
///
/// The command believes it is talking to a real terminal, so colours, prompts
/// and full-screen programs behave as they do without `cmdo`.
pub(crate) fn run(command_line: &CommandLine) -> Result<CompletedCommand, SessionError> {
    let (pty, command_side) = pty_process::blocking::open().map_err(into_io_error)?;
    let pty = Arc::new(pty);
    let stdin = io::stdin();
    let mut command = command_line.to_command();

    let _raw_mode = if stdin.is_terminal() {
        terminal::copy_settings(&stdin, &command_side)?;
        Some(attach_keyboard(&pty)?)
    } else {
        // Piped input goes straight to the command, keeping its end-of-file.
        command = command.stdin(Stdio::inherit());
        None
    };

    let mut child =
        command
            .spawn(command_side)
            .map_err(|error| SessionError::CommandNotStarted {
                command: command_line.to_string(),
                cause: into_io_error(error),
            })?;

    let raw_output = show_and_record_output(&pty)?;
    let exit_code = exit_code_of(child.wait()?);
    Ok(CompletedCommand {
        exit_code,
        raw_output,
    })
}

fn attach_keyboard(pty: &Arc<Pty>) -> io::Result<RawMode> {
    forward_window_resizes(Arc::clone(pty))?;
    forward_keystrokes(Arc::clone(pty));
    RawMode::enter()
}

/// The thread is never joined: it stays blocked on the keyboard until the process exits.
fn forward_keystrokes(pty: Arc<Pty>) {
    thread::spawn(move || {
        // An error means the command has exited and closed its side.
        let _ = io::copy(&mut io::stdin(), &mut &*pty);
    });
}

fn forward_window_resizes(pty: Arc<Pty>) -> io::Result<()> {
    let mut resizes = Signals::new([SIGWINCH])?;
    thread::spawn(move || {
        for _ in resizes.forever() {
            // A failed resize leaves the old size in place, which is harmless.
            let _ = terminal::copy_window_size(io::stdin(), &*pty);
        }
    });
    Ok(())
}

/// Returns once the command and everything it started have closed the PTY.
// Shortcut: a background process left holding the PTY keeps this waiting after
// the command exits. The fuller version would also stop on the child's exit.
fn show_and_record_output(mut pty: &Pty) -> io::Result<Vec<u8>> {
    let mut stdout = io::stdout().lock();
    let mut chunk = vec![0; OUTPUT_CHUNK_SIZE];
    let mut recorded = Vec::new();

    loop {
        match pty.read(&mut chunk) {
            Ok(0) => return Ok(recorded),
            Ok(length) => {
                stdout.write_all(&chunk[..length])?;
                stdout.flush()?;
                recorded.extend_from_slice(&chunk[..length]);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if is_closed_pty(&error) => return Ok(recorded),
            Err(error) => return Err(error),
        }
    }
}

/// Linux reports a closed PTY as an I/O error; macOS reports end-of-file.
fn is_closed_pty(error: &io::Error) -> bool {
    error.raw_os_error() == Some(Errno::IO.raw_os_error())
}

/// Mirrors the shell: a command killed by signal N exits with 128 + N.
fn exit_code_of(status: ExitStatus) -> u8 {
    status
        .code()
        .or_else(|| status.signal().map(|signal| KILLED_BY_SIGNAL_BASE + signal))
        .and_then(|code| u8::try_from(code).ok())
        .unwrap_or(u8::MAX)
}

fn into_io_error(error: pty_process::Error) -> io::Error {
    match error {
        pty_process::Error::Io(error) => error,
        pty_process::Error::Rustix(errno) => errno.into(),
    }
}

#[derive(Debug)]
pub(crate) enum SessionError {
    CommandNotStarted { command: String, cause: io::Error },
    Io(io::Error),
}

impl SessionError {
    /// Uses the shell's exit codes for a command that could not be started.
    pub(crate) fn exit_code(&self) -> u8 {
        match self {
            Self::CommandNotStarted { cause, .. } if cause.kind() == io::ErrorKind::NotFound => {
                COMMAND_NOT_FOUND
            }
            Self::CommandNotStarted { .. } => COMMAND_NOT_EXECUTABLE,
            Self::Io(_) => INTERNAL_FAILURE,
        }
    }
}

impl fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CommandNotStarted { command, cause } => {
                write!(formatter, "cannot run `{command}`: {cause}")
            }
            Self::Io(cause) => cause.fmt(formatter),
        }
    }
}

impl From<io::Error> for SessionError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
