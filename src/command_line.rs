use std::{env, ffi::OsString};

use pty_process::blocking::Command;

const FALLBACK_SHELL: &str = "/bin/sh";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CommandLine {
    Program {
        program: OsString,
        arguments: Vec<OsString>,
    },
    ShellScript(OsString),
}

impl CommandLine {
    /// A lone word runs through the shell, so `cmdo 'git log | head'` works.
    pub(crate) fn from_words(first: OsString, rest: Vec<OsString>) -> Self {
        if rest.is_empty() {
            Self::ShellScript(first)
        } else {
            Self::Program {
                program: first,
                arguments: rest,
            }
        }
    }

    pub(crate) fn to_command(&self) -> Command {
        match self {
            Self::Program { program, arguments } => Command::new(program).args(arguments),
            Self::ShellScript(script) => {
                let shell = env::var_os("SHELL").unwrap_or_else(|| FALLBACK_SHELL.into());
                Command::new(shell).arg("-c").arg(script)
            }
        }
    }
}
