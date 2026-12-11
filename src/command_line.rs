use std::{borrow::Cow, env, ffi::OsString, fmt, iter};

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

/// Shows the command as it could be typed back into a shell.
impl fmt::Display for CommandLine {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShellScript(script) => formatter.write_str(&script.to_string_lossy()),
            Self::Program { program, arguments } => {
                let words = iter::once(program)
                    .chain(arguments)
                    .map(|word| shell_quoted(word.to_string_lossy()))
                    .collect::<Vec<_>>();
                formatter.write_str(&words.join(" "))
            }
        }
    }
}

fn shell_quoted(word: Cow<'_, str>) -> Cow<'_, str> {
    let needs_no_quotes =
        |character: char| character.is_ascii_alphanumeric() || "_-./:=@%+,".contains(character);

    if !word.is_empty() && word.chars().all(needs_no_quotes) {
        word
    } else {
        Cow::Owned(format!("'{}'", word.replace('\'', r"'\''")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn displayed(first: &str, rest: &[&str]) -> String {
        let rest = rest.iter().map(OsString::from).collect();
        CommandLine::from_words(first.into(), rest).to_string()
    }

    #[test]
    fn plain_words_are_joined_with_spaces() {
        assert_eq!(
            displayed("git", &["log", "--oneline", "-n5"]),
            "git log --oneline -n5"
        );
    }

    #[test]
    fn words_with_spaces_or_shell_characters_are_quoted() {
        assert_eq!(
            displayed("git", &["commit", "-m", "fix the bug"]),
            "git commit -m 'fix the bug'"
        );
        assert_eq!(
            displayed("echo", &["$HOME", "*.rs", ""]),
            "echo '$HOME' '*.rs' ''"
        );
    }

    #[test]
    fn single_quote_inside_a_word_is_escaped() {
        assert_eq!(displayed("echo", &["it's"]), r"echo 'it'\''s'");
    }

    #[test]
    fn shell_script_is_shown_as_typed() {
        assert_eq!(displayed("git log | head -n 3", &[]), "git log | head -n 3");
    }
}
