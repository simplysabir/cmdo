//! Runs the built `cmdo` binary, both with piped input and inside a test terminal.

use std::{
    io::{Read, Write},
    process::{Command, Output, Stdio},
};

use pty_process::{Size, blocking};
use rustix::termios::tcgetattr;

const CMDO: &str = env!("CARGO_BIN_EXE_cmdo");

fn run_with_piped_input(arguments: &[&str], input: &str) -> Output {
    let mut child = Command::new(CMDO)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cmdo starts");

    let mut stdin = child.stdin.take().expect("stdin is piped");
    stdin.write_all(input.as_bytes()).expect("input is written");
    drop(stdin);

    child.wait_with_output().expect("cmdo finishes")
}

struct TerminalRun {
    screen: String,
    exit_code: Option<i32>,
    settings_restored: bool,
}

/// `interact` plays the user: it can type, resize, or wait for output.
fn run_in_terminal(arguments: &[&str], interact: impl FnOnce(&mut blocking::Pty)) -> TerminalRun {
    let (mut terminal, command_side) = blocking::open().expect("test terminal opens");
    terminal
        .resize(Size::new(30, 100))
        .expect("test terminal resizes");
    let settings_before = tcgetattr(&terminal).expect("settings are readable");

    let mut child = blocking::Command::new(CMDO)
        .args(arguments)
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
    let output = run_with_piped_input(&["echo", "hello"], "");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "hello\r\n");
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn lone_argument_runs_as_a_shell_pipeline() {
    let output = run_with_piped_input(&["echo hello | tr a-z A-Z"], "");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "HELLO\r\n");
}

#[test]
fn exit_code_is_the_commands() {
    let output = run_with_piped_input(&["exit 3"], "");
    assert_eq!(output.status.code(), Some(3));
}

#[test]
fn command_killed_by_signal_exits_with_128_plus_signal() {
    let output = run_with_piped_input(&["kill -TERM $$"], "");
    assert_eq!(output.status.code(), Some(128 + 15));
}

#[test]
fn unknown_program_exits_with_127() {
    let output = run_with_piped_input(&["cmdo-test-no-such-program", "argument"], "");
    assert_eq!(output.status.code(), Some(127));
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("cmdo: cannot run the command"));
}

#[test]
fn piped_input_reaches_the_command_and_ends() {
    let output = run_with_piped_input(&["cat"], "no trailing newline");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "no trailing newline"
    );
}

#[test]
fn no_arguments_prints_usage_and_fails() {
    let output = run_with_piped_input(&[], "");
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Usage:"));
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
