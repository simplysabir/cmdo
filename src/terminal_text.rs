//! Turns raw terminal output into the text a person would read on screen.

use vte::{Params, Parser, Perform};

const BACKSPACE: u8 = 0x08;
const ERASE_IN_LINE: char = 'K';
const ERASE_TO_LINE_END: u16 = 0;
const ERASE_WHOLE_LINE: u16 = 2;

/// Removes escape sequences and replays carriage returns, backspaces and line
/// erases, so a progress bar becomes its final frame instead of every frame.
pub(crate) fn visible_text(raw_output: &[u8]) -> String {
    let mut screen = Screen::default();
    Parser::new().advance(&mut screen, raw_output);
    screen.into_text()
}

#[derive(Default)]
struct Screen {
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
        match control {
            b'\n' => self.finish_line(),
            b'\r' => self.cursor_column = 0,
            b'\t' => self.print('\t'),
            BACKSPACE => self.cursor_column = self.cursor_column.saturating_sub(1),
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, action: char) {
        if action == ERASE_IN_LINE && intermediates.is_empty() {
            let mode = params
                .iter()
                .flatten()
                .next()
                .copied()
                .unwrap_or(ERASE_TO_LINE_END);
            self.erase_in_line(mode);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::visible_text;

    #[test]
    fn plain_lines_are_kept() {
        assert_eq!(visible_text(b"one\r\ntwo\r\n"), "one\ntwo");
    }

    #[test]
    fn colours_are_removed() {
        assert_eq!(
            visible_text(b"\x1b[1;31merror\x1b[0m: failed\r\n"),
            "error: failed"
        );
    }

    #[test]
    fn window_title_sequence_is_removed() {
        assert_eq!(visible_text(b"\x1b]0;my title\x07done"), "done");
    }

    #[test]
    fn progress_bar_collapses_to_its_last_frame() {
        assert_eq!(visible_text(b"10%\r50%\r100%\r\n"), "100%");
    }

    #[test]
    fn carriage_return_overwrites_from_the_line_start() {
        assert_eq!(visible_text(b"abcdef\rxy"), "xycdef");
    }

    #[test]
    fn erase_to_end_of_line_drops_the_old_tail() {
        assert_eq!(visible_text(b"downloading...\r\x1b[Kdone\r\n"), "done");
    }

    #[test]
    fn erase_whole_line_keeps_the_cursor_column() {
        assert_eq!(visible_text(b"abc\x1b[2Kd"), "   d");
    }

    #[test]
    fn backspace_overwrites_the_previous_character() {
        assert_eq!(visible_text(b"abc\x08\x08XY"), "aXY");
    }

    #[test]
    fn trailing_whitespace_and_blank_lines_are_trimmed() {
        assert_eq!(visible_text(b"\r\nline   \r\n\r\n\r\n"), "\nline");
    }

    #[test]
    fn unicode_is_kept() {
        assert_eq!(visible_text("café → ✓\r\n".as_bytes()), "café → ✓");
    }
}
