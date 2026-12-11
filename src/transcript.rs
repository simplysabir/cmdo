//! The text that lands on the clipboard: the command, what it printed, and
//! its exit code when it failed.

use crate::{command_line::CommandLine, terminal_text};

pub(crate) fn render(command_line: &CommandLine, raw_output: &[u8], exit_code: u8) -> String {
    let command = format!("$ {command_line}");
    let output = Some(terminal_text::visible_text(raw_output)).filter(|text| !text.is_empty());
    let failure = (exit_code != 0).then(|| format!("[exit {exit_code}]"));

    [Some(command), output, failure]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_status() -> CommandLine {
        CommandLine::from_words("git".into(), vec!["status".into()])
    }

    #[test]
    fn successful_command_has_no_exit_line() {
        assert_eq!(
            render(&git_status(), b"clean\r\n", 0),
            "$ git status\nclean"
        );
    }

    #[test]
    fn failed_command_ends_with_its_exit_code() {
        assert_eq!(
            render(&git_status(), b"fatal: not a repository\r\n", 128),
            "$ git status\nfatal: not a repository\n[exit 128]"
        );
    }

    #[test]
    fn silent_command_is_only_the_command_line() {
        assert_eq!(render(&git_status(), b"", 0), "$ git status");
        assert_eq!(render(&git_status(), b"", 1), "$ git status\n[exit 1]");
    }
}
