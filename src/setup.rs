//! `cmdo setup`: a one-time change to `~/.zshrc` so aliases work after `cmdo`.

use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::PathBuf,
};

/// The trailing space makes zsh expand an alias in the word that follows `cmdo`.
const ALIAS_LINE: &str = "alias cmdo='cmdo '";
const ZSH_STARTUP_FILE: &str = ".zshrc";

pub(crate) fn run() -> io::Result<()> {
    let startup_file = zsh_startup_file()?;
    let current = match fs::read_to_string(&startup_file) {
        Ok(current) => current,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };

    let Some(addition) = alias_addition(&current) else {
        println!("{} already has the cmdo alias.", startup_file.display());
        return Ok(());
    };

    OpenOptions::new()
        .create(true)
        .append(true)
        .open(&startup_file)?
        .write_all(addition.as_bytes())?;

    println!("Added to {}:", startup_file.display());
    println!("  {ALIAS_LINE}");
    println!("Open a new terminal tab to use aliases after cmdo.");
    Ok(())
}

/// zsh reads its startup file from `$ZDOTDIR` when set, otherwise from the home directory.
fn zsh_startup_file() -> io::Result<PathBuf> {
    env::var_os("ZDOTDIR")
        .or_else(|| env::var_os("HOME"))
        .map(|directory| PathBuf::from(directory).join(ZSH_STARTUP_FILE))
        .ok_or_else(|| io::Error::other("neither ZDOTDIR nor HOME is set"))
}

/// The text to append, or `None` when the alias is already there.
fn alias_addition(current: &str) -> Option<String> {
    if current.lines().any(|line| line.trim() == ALIAS_LINE) {
        return None;
    }

    let separator = if current.is_empty() || current.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    Some(format!("{separator}{ALIAS_LINE}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_is_added_to_an_empty_file() {
        assert_eq!(alias_addition("").as_deref(), Some("alias cmdo='cmdo '\n"));
    }

    #[test]
    fn alias_starts_on_its_own_line() {
        assert_eq!(
            alias_addition("export EDITOR=vim").as_deref(),
            Some("\nalias cmdo='cmdo '\n")
        );
        assert_eq!(
            alias_addition("export EDITOR=vim\n").as_deref(),
            Some("alias cmdo='cmdo '\n")
        );
    }

    #[test]
    fn existing_alias_is_not_added_again() {
        assert_eq!(
            alias_addition("export EDITOR=vim\n  alias cmdo='cmdo '\n"),
            None
        );
    }
}
