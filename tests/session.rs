//! Runs the built `cmdo` binary, both with piped input and inside a test terminal.
//!
//! A fake `pbcopy` placed first on `PATH` writes to a file, so the tests never
//! touch the real clipboard.

use std::{
    ffi::OsString,
    fs,
    io::{Read, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use pty_process::{Size, blocking};
use rustix::termios::tcgetattr;

const CMDO: &str = env!("CARGO_BIN_EXE_cmdo");
const CLIPBOARD_FILE_VARIABLE: &str = "CMDO_TEST_CLIPBOARD";

static FAKE_PBCOPY_DIRECTORY: LazyLock<PathBuf> = LazyLock::new(|| {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fake-pbcopy");
    let script = directory.join("pbcopy");
    fs::create_dir_all(&directory).expect("directory is created");
    fs::write(
        &script,
        format!("#!/bin/sh\ncat > \"${CLIPBOARD_FILE_VARIABLE}\"\n"),
    )
    .expect("script is written");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755))
        .expect("script is made executable");
    directory
});

struct FakeClipboard {
    file: PathBuf,
}

impl FakeClipboard {
    fn new() -> Self {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let file = FAKE_PBCOPY_DIRECTORY.join(format!("clipboard-{}-{id}", std::process::id()));
        Self { file }
    }

    /// The fake `pbcopy` fails because it cannot create its file.
    fn broken() -> Self {
        let file = FAKE_PBCOPY_DIRECTORY.join("missing-directory/clipboard");
        Self { file }
    }

    fn environment(&self) -> [(&'static str, OsString); 2] {
        let mut path = FAKE_PBCOPY_DIRECTORY.clone().into_os_string();
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        [
            ("PATH", path),
            (CLIPBOARD_FILE_VARIABLE, self.file.clone().into()),
        ]
    }

    fn contents(&self) -> Option<String> {
        fs::read_to_string(&self.file).ok()
    }
}

struct PipedRun {
    stdout: String,
    stderr: String,
    exit_code: Option<i32>,
    clipboard: Option<String>,
}

fn run_with_piped_input(arguments: &[&str], input: &str) -> PipedRun {
    run_with_clipboard(&FakeClipboard::new(), arguments, input)
}

fn run_with_clipboard(clipboard: &FakeClipboard, arguments: &[&str], input: &str) -> PipedRun {
    let mut child = Command::new(CMDO)
        .args(arguments)
        .envs(clipboard.environment())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cmdo starts");

    let mut stdin = child.stdin.take().expect("stdin is piped");
    stdin.write_all(input.as_bytes()).expect("input is written");
    drop(stdin);

    let output = child.wait_with_output().expect("cmdo finishes");
    PipedRun {
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        exit_code: output.status.code(),
        clipboard: clipboard.contents(),
    }
}

struct TerminalRun {
    screen: String,
    exit_code: Option<i32>,
    clipboard: Option<String>,
    settings_restored: bool,
}

/// `interact` plays the user: it can type, resize, or wait for output.
fn run_in_terminal(arguments: &[&str], interact: impl FnOnce(&mut blocking::Pty)) -> TerminalRun {
    let clipboard = FakeClipboard::new();
    let (mut terminal, command_side) = blocking::open().expect("test terminal opens");
    terminal
        .resize(Size::new(30, 100))
        .expect("test terminal resizes");
    let settings_before = tcgetattr(&terminal).expect("settings are readable");

    let mut child = blocking::Command::new(CMDO)
        .args(arguments)
        .envs(clipboard.environment())
        .spawn(command_side)
        .expect("cmdo starts");
    interact(&mut terminal);

    // Reading fails with an I/O error on Linux once cmdo exits; that ends the screen too.
    let mut screen = Vec::new();
    let _ = terminal.read_to_end(&mut screen);
    let exit_code = child.wait().expect("cmdo finishes").code();
    let settings_after = tcgetattr(&terminal).expect("settings are readable");

    TerminalRun {
        screen: String::from_utf8_lossy(&screen).into_owned(),
        exit_code,
        clipboard: clipboard.contents(),
        // Termios has no equality, so its debug output is compared.
        settings_restored: format!("{settings_before:?}") == format!("{settings_after:?}"),
    }
}

fn wait_for_text(terminal: &mut blocking::Pty, expected: &str) {
    let mut seen = String::new();
    let mut byte = [0];
    while !seen.contains(expected) {
        terminal.read_exact(&mut byte).expect("terminal stays open");
        seen.push(char::from(byte[0]));
    }
}

#[test]
fn output_is_shown() {
    let run = run_with_piped_input(&["echo", "hello"], "");
    assert_eq!(run.stdout, "hello\r\n");
    assert_eq!(run.exit_code, Some(0));
}

#[test]
fn command_and_output_are_copied() {
    let run = run_with_piped_input(&["echo", "hello world"], "");
    assert_eq!(
        run.clipboard.as_deref(),
        Some("$ echo 'hello world'\nhello world")
    );
    assert_eq!(run.stderr, "cmdo: copied 2 lines\n");
}

#[test]
fn failed_command_is_copied_with_its_exit_code() {
    let run = run_with_piped_input(&["echo oops; exit 3"], "");
    assert_eq!(
        run.clipboard.as_deref(),
        Some("$ echo oops; exit 3\noops\n[exit 3]")
    );
    assert_eq!(run.exit_code, Some(3));
}

#[test]
fn colours_are_shown_but_not_copied() {
    let run = run_in_terminal(&["printf", r"\033[31mred\033[0m\n"], |_| {});
    assert!(
        run.screen.contains("\x1b[31mred\x1b[0m"),
        "screen was: {:?}",
        run.screen
    );
    assert_eq!(
        run.clipboard.as_deref(),
        Some("$ printf '\\033[31mred\\033[0m\\n'\nred")
    );
}

#[test]
fn full_screen_program_is_copied_as_a_note() {
    let run = run_with_piped_input(&["printf", r"\033[?1049hfull screen\033[?1049lafter\n"], "");
    let clipboard = run.clipboard.expect("something is copied");
    assert!(
        clipboard.ends_with("\n[interactive program]\nafter"),
        "clipboard was: {clipboard:?}"
    );
}

#[test]
fn huge_output_is_copied_without_its_middle() {
    let run = run_with_piped_input(
        &["head -c 3000000 /dev/zero | tr '\\0' y; echo; echo the end"],
        "",
    );
    let clipboard = run.clipboard.expect("something is copied");
    assert!(
        clipboard.len() < 2_100_000,
        "clipboard was {} bytes",
        clipboard.len()
    );
    assert!(clipboard.contains(" bytes omitted ...]"));
    assert!(clipboard.ends_with("\nthe end"));
}

#[test]
fn setup_adds_the_alias_once() {
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("home-{}", std::process::id()));
    fs::create_dir_all(&home).expect("home is created");
    let startup_file = home.join(".zshrc");
    fs::write(&startup_file, "export EDITOR=vim").expect("startup file is written");

    for _ in 0..2 {
        let status = Command::new(CMDO)
            .arg("setup")
            .env("HOME", &home)
            .env_remove("ZDOTDIR")
            .stdout(Stdio::null())
            .status()
            .expect("cmdo starts");
        assert!(status.success());
    }

    assert_eq!(
        fs::read_to_string(&startup_file).expect("startup file is readable"),
        "export EDITOR=vim\nalias cmdo='cmdo '\n"
    );
}

#[test]
fn copy_failure_is_reported_and_keeps_the_exit_code() {
    let run = run_with_clipboard(&FakeClipboard::broken(), &["exit 3"], "");
    assert!(
        run.stderr.contains("cmdo: could not copy to the clipboard"),
        "stderr was: {:?}",
        run.stderr
    );
    assert_eq!(run.exit_code, Some(3));
}

#[test]
fn lone_argument_runs_as_a_shell_pipeline() {
    let run = run_with_piped_input(&["echo hello | tr a-z A-Z"], "");
    assert_eq!(run.stdout, "HELLO\r\n");
}

#[test]
fn exit_code_is_the_commands() {
    let run = run_with_piped_input(&["exit 3"], "");
    assert_eq!(run.exit_code, Some(3));
}

#[test]
fn command_killed_by_signal_exits_with_128_plus_signal() {
    let run = run_with_piped_input(&["kill -TERM $$"], "");
    assert_eq!(run.exit_code, Some(128 + 15));
}

#[test]
fn unknown_program_exits_with_127_and_copies_nothing() {
    let run = run_with_piped_input(&["cmdo-test-no-such-program", "argument"], "");
    assert_eq!(run.exit_code, Some(127));
    assert!(
        run.stderr
            .starts_with("cmdo: cannot run `cmdo-test-no-such-program argument`"),
        "stderr was: {:?}",
        run.stderr
    );
    assert_eq!(run.clipboard, None);
}

#[test]
fn piped_input_reaches_the_command_and_ends() {
    let run = run_with_piped_input(&["cat"], "no trailing newline");
    assert_eq!(run.stdout, "no trailing newline");
}

#[test]
fn no_arguments_prints_usage_and_fails() {
    let run = run_with_piped_input(&[], "");
    assert_eq!(run.exit_code, Some(2));
    assert!(run.stderr.contains("Usage:"));
}

#[test]
fn command_sees_a_terminal_of_the_same_size() {
    let run = run_in_terminal(&["test -t 0 && test -t 1 && stty size"], |_| {});
    assert!(
        run.screen.contains("30 100"),
        "screen was: {:?}",
        run.screen
    );
    assert_eq!(run.exit_code, Some(0));
}

#[test]
fn keystrokes_reach_the_command() {
    let run = run_in_terminal(&["read answer && echo \"got $answer\""], |terminal| {
        terminal
            .write_all(b"typed\n")
            .expect("keystrokes are written");
    });
    assert!(
        run.screen.contains("got typed"),
        "screen was: {:?}",
        run.screen
    );
}

#[test]
fn window_resize_reaches_the_command() {
    let wait_for_new_size =
        "echo ready; until [ \"$(stty size)\" = '40 120' ]; do sleep 0.05; done; echo resized";
    let run = run_in_terminal(&[wait_for_new_size], |terminal| {
        wait_for_text(terminal, "ready");
        terminal
            .resize(Size::new(40, 120))
            .expect("test terminal resizes");
    });
    assert!(
        run.screen.contains("resized"),
        "screen was: {:?}",
        run.screen
    );
}

#[test]
fn terminal_settings_are_restored() {
    let run = run_in_terminal(&["true"], |_| {});
    assert!(run.settings_restored);
}
