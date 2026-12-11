//! Turns raw terminal output into the text a person would read on screen.

use vte::{Params, Parser, Perform};

use crate::recording::Recording;

const BACKSPACE: u8 = 0x08;
const ERASE_IN_LINE: char = 'K';
const ERASE_TO_LINE_END: u16 = 0;
const ERASE_WHOLE_LINE: u16 = 2;
const SET_PRIVATE_MODE: char = 'h';
const RESET_PRIVATE_MODE: char = 'l';
const PRIVATE_MODE_MARKER: &[u8] = b"?";
/// Private modes that switch to the alternate screen used by full-screen programs.
const ALTERNATE_SCREEN_MODES: [u16; 3] = [47, 1047, 1049];
const INTERACTIVE_PROGRAM_NOTE: &str = "[interactive program]";

/// Removes escape sequences and replays carriage returns, backspaces and line
/// erases, so a progress bar becomes its final frame instead of every frame.
///
/// Whatever a full-screen program (vim, htop, less) drew is replaced by a note.
pub(crate) fn visible_text(recording: &Recording) -> String {
    let kept = recording.kept();
    let mut screen = Screen::default();

    Parser::new().advance(&mut screen, kept.start);
    if kept.omitted_bytes > 0 {
        screen.note_omission(kept.omitted_bytes);
    }
    // A fresh parser, so a sequence cut off at the end of `start` cannot swallow `end`.
    Parser::new().advance(&mut screen, kept.end);

    screen.into_text()
}

#[derive(Default, PartialEq, Eq)]
enum ActiveScreen {
    #[default]
    Main,
    Alternate,
}

#[derive(Default)]
struct Screen {
    active: ActiveScreen,
    finished_lines: Vec<String>,
    current_line: Vec<char>,
    cursor_column: usize,
}

impl Screen {
    fn into_text(mut self) -> String {
        self.finish_line();
        self.finished_lines.join("\n").trim_end().to_owned()
    }

    fn finish_line(&mut self) {
        let line: String = self.current_line.drain(..).collect();
        self.finished_lines.push(line.trim_end().to_owned());
        self.cursor_column = 0;
    }

    fn add_note(&mut self, note: String) {
        if !self.current_line.is_empty() {
            self.finish_line();
        }
        self.finished_lines.push(note);
    }

    fn note_omission(&mut self, omitted_bytes: usize) {
        // Inside a full-screen program the omitted bytes were never going to be shown.
        // Shortcut: if the program's exit from the alternate screen was among the
        // omitted bytes, the rest is hidden too. Tracking the screen while
        // recording would fix that.
        if self.active == ActiveScreen::Main {
            self.add_note(format!("[... {omitted_bytes} bytes omitted ...]"));
        }
    }

    fn enter_alternate_screen(&mut self) {
        if self.active == ActiveScreen::Main {
            self.add_note(INTERACTIVE_PROGRAM_NOTE.to_owned());
            self.active = ActiveScreen::Alternate;
        }
    }

    fn erase_in_line(&mut self, mode: u16) {
        match mode {
            ERASE_TO_LINE_END => self.current_line.truncate(self.cursor_column),
            ERASE_WHOLE_LINE => self.current_line.clear(),
            // Erasing before the cursor is rare in command output and is not replayed.
            _ => {}
        }
    }
}

impl Perform for Screen {
    fn print(&mut self, character: char) {
        if self.active == ActiveScreen::Alternate {
            return;
        }

        if let Some(cell) = self.current_line.get_mut(self.cursor_column) {
            *cell = character;
        } else {
            // An erased line can be shorter than the cursor position.
            self.current_line.resize(self.cursor_column, ' ');
            self.current_line.push(character);
        }
        self.cursor_column += 1;
    }

    fn execute(&mut self, control: u8) {
        if self.active == ActiveScreen::Alternate {
            return;
        }

        match control {
            b'\n' => self.finish_line(),
            b'\r' => self.cursor_column = 0,
            b'\t' => self.print('\t'),
            BACKSPACE => self.cursor_column = self.cursor_column.saturating_sub(1),
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, action: char) {
        match (intermediates, action) {
            (PRIVATE_MODE_MARKER, SET_PRIVATE_MODE) if names_alternate_screen(params) => {
                self.enter_alternate_screen();
            }
            (PRIVATE_MODE_MARKER, RESET_PRIVATE_MODE) if names_alternate_screen(params) => {
                self.active = ActiveScreen::Main;
            }
            ([], ERASE_IN_LINE) if self.active == ActiveScreen::Main => {
                self.erase_in_line(first_number(params).unwrap_or(ERASE_TO_LINE_END));
            }
            _ => {}
        }
    }
}

fn names_alternate_screen(params: &Params) -> bool {
    params
        .iter()
        .flatten()
        .any(|mode| ALTERNATE_SCREEN_MODES.contains(mode))
}

fn first_number(params: &Params) -> Option<u16> {
    params.iter().flatten().next().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of(raw_output: &[u8]) -> String {
        let mut recording = Recording::default();
        recording.push(raw_output);
        visible_text(&recording)
    }

    #[test]
    fn plain_lines_are_kept() {
        assert_eq!(text_of(b"one\r\ntwo\r\n"), "one\ntwo");
    }

    #[test]
    fn colours_are_removed() {
        assert_eq!(
            text_of(b"\x1b[1;31merror\x1b[0m: failed\r\n"),
            "error: failed"
        );
    }

    #[test]
    fn window_title_sequence_is_removed() {
        assert_eq!(text_of(b"\x1b]0;my title\x07done"), "done");
    }

    #[test]
    fn progress_bar_collapses_to_its_last_frame() {
        assert_eq!(text_of(b"10%\r50%\r100%\r\n"), "100%");
    }

    #[test]
    fn carriage_return_overwrites_from_the_line_start() {
        assert_eq!(text_of(b"abcdef\rxy"), "xycdef");
    }

    #[test]
    fn erase_to_end_of_line_drops_the_old_tail() {
        assert_eq!(text_of(b"downloading...\r\x1b[Kdone\r\n"), "done");
    }

    #[test]
    fn erase_whole_line_keeps_the_cursor_column() {
        assert_eq!(text_of(b"abc\x1b[2Kd"), "   d");
    }

    #[test]
    fn backspace_overwrites_the_previous_character() {
        assert_eq!(text_of(b"abc\x08\x08XY"), "aXY");
    }

    #[test]
    fn trailing_whitespace_and_blank_lines_are_trimmed() {
        assert_eq!(text_of(b"\r\nline   \r\n\r\n\r\n"), "\nline");
    }

    #[test]
    fn unicode_is_kept() {
        assert_eq!(text_of("café → ✓\r\n".as_bytes()), "café → ✓");
    }

    #[test]
    fn full_screen_program_is_replaced_by_a_note() {
        let raw_output = b"before\r\n\x1b[?1049h\x1b[2J~ editor ~\r\n\x1b[K\x1b[?1049lafter\r\n";
        assert_eq!(text_of(raw_output), "before\n[interactive program]\nafter");
    }

    #[test]
    fn full_screen_program_that_never_leaves_is_still_a_note() {
        assert_eq!(text_of(b"\x1b[?1049;25hdrawing"), "[interactive program]");
    }

    #[test]
    fn omitted_middle_is_marked() {
        let mut recording = Recording::with_limits(8, 8);
        recording.push(b"first\r\nsecond\r\nthird\r\nfourth\r\nlast\r\n");
        assert_eq!(
            visible_text(&recording),
            "first\ns\n[... 22 bytes omitted ...]\nlast"
        );
    }

    #[test]
    fn omission_inside_a_full_screen_program_is_not_marked() {
        let mut recording = Recording::with_limits(8, 16);
        recording.push(b"\x1b[?1049hlots of drawing here\r\n\x1b[?1049ldone\n");
        assert_eq!(visible_text(&recording), "[interactive program]\ndone");
    }
}
