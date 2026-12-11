use std::ffi::OsString;

use crate::command_line::CommandLine;

pub(crate) const USAGE: &str = "\
Run a command and copy it with its output to the clipboard.

Usage:
  cmdo <command> [arguments...]
  cmdo '<shell pipeline>'
  cmdo setup                 Make shell aliases work after cmdo (run once)

Options:
  --help       Show this message
  --version    Show the version
";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Invocation {
    Help,
    Version,
    Setup,
    MissingCommand,
    Run(CommandLine),
}

impl Invocation {
    /// Options and `setup` are only recognised as the first word; later ones
    /// belong to the command.
    pub(crate) fn parse(words: impl IntoIterator<Item = OsString>) -> Self {
        let mut words = words.into_iter();
        let Some(first) = words.next() else {
            return Self::MissingCommand;
        };

        match first.to_str() {
            Some("--help") => Self::Help,
            Some("--version") => Self::Version,
            Some("setup") => Self::Setup,
            _ => Self::Run(CommandLine::from_words(first, words.collect())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(words: &[&str]) -> Invocation {
        Invocation::parse(words.iter().map(OsString::from))
    }

    #[test]
    fn no_words_is_a_missing_command() {
        assert_eq!(parse(&[]), Invocation::MissingCommand);
    }

    #[test]
    fn leading_option_is_recognised() {
        assert_eq!(parse(&["--help"]), Invocation::Help);
        assert_eq!(parse(&["--version"]), Invocation::Version);
    }

    #[test]
    fn setup_is_recognised_only_as_the_first_word() {
        assert_eq!(parse(&["setup"]), Invocation::Setup);
        assert!(matches!(parse(&["echo", "setup"]), Invocation::Run(_)));
    }

    #[test]
    fn option_after_the_command_belongs_to_the_command() {
        let expected = CommandLine::Program {
            program: "git".into(),
            arguments: vec!["--version".into()],
        };
        assert_eq!(parse(&["git", "--version"]), Invocation::Run(expected));
    }

    #[test]
    fn lone_word_is_a_shell_script() {
        let expected = CommandLine::ShellScript("git log | head".into());
        assert_eq!(parse(&["git log | head"]), Invocation::Run(expected));
    }
}
