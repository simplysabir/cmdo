use std::{
    io::{self, Stdin},
    os::fd::AsFd,
};

use rustix::termios::{OptionalActions, Termios, tcgetattr, tcgetwinsize, tcsetattr, tcsetwinsize};

pub(crate) fn copy_settings(from: impl AsFd, to: impl AsFd) -> io::Result<()> {
    tcsetattr(&to, OptionalActions::Now, &tcgetattr(&from)?)?;
    copy_window_size(from, to)
}

pub(crate) fn copy_window_size(from: impl AsFd, to: impl AsFd) -> io::Result<()> {
    Ok(tcsetwinsize(to, tcgetwinsize(from)?)?)
}

/// Keeps the terminal in raw mode, so every keystroke reaches the command
/// unprocessed. Dropping it restores the original settings.
pub(crate) struct RawMode {
    stdin: Stdin,
    original: Termios,
}

impl RawMode {
    pub(crate) fn enter() -> io::Result<Self> {
        let stdin = io::stdin();
        let original = tcgetattr(&stdin)?;

        let mut raw = original.clone();
        raw.make_raw();
        tcsetattr(&stdin, OptionalActions::Now, &raw)?;

        Ok(Self { stdin, original })
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        // Nothing useful can be done if the terminal is already gone.
        let _ = tcsetattr(&self.stdin, OptionalActions::Now, &self.original);
    }
}
