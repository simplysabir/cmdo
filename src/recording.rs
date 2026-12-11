//! The command's raw output, kept within a fixed amount of memory.

const DEFAULT_START_LIMIT: usize = 1024 * 1024;
const DEFAULT_END_LIMIT: usize = 1024 * 1024;

/// Keeps the start and the end of the output and drops the middle once the
/// limits are reached, because the first and last lines are the useful ones.
pub(crate) struct Recording {
    start: Vec<u8>,
    start_limit: usize,
    /// Grows to twice `end_limit` before old bytes are dropped, so dropping is rare.
    end: Vec<u8>,
    end_limit: usize,
    total_bytes: usize,
}

pub(crate) struct KeptOutput<'recording> {
    pub(crate) start: &'recording [u8],
    pub(crate) omitted_bytes: usize,
    pub(crate) end: &'recording [u8],
}

impl Default for Recording {
    fn default() -> Self {
        Self::with_limits(DEFAULT_START_LIMIT, DEFAULT_END_LIMIT)
    }
}

impl Recording {
    pub(crate) fn with_limits(start_limit: usize, end_limit: usize) -> Self {
        Self {
            start: Vec::new(),
            start_limit,
            end: Vec::new(),
            end_limit,
            total_bytes: 0,
        }
    }

    pub(crate) fn push(&mut self, bytes: &[u8]) {
        self.total_bytes += bytes.len();

        let room_at_start = self.start_limit - self.start.len();
        let (for_start, for_end) = bytes.split_at(bytes.len().min(room_at_start));
        self.start.extend_from_slice(for_start);
        self.end.extend_from_slice(for_end);

        if self.end.len() > self.end_limit * 2 {
            self.end.drain(..self.end.len() - self.end_limit);
        }
    }

    pub(crate) fn kept(&self) -> KeptOutput<'_> {
        let newest = &self.end[self.end.len().saturating_sub(self.end_limit)..];
        let nothing_was_dropped = self.start.len() + newest.len() == self.total_bytes;
        let end = if nothing_was_dropped {
            newest
        } else {
            from_next_line(newest)
        };

        KeptOutput {
            start: &self.start,
            omitted_bytes: self.total_bytes - self.start.len() - end.len(),
            end,
        }
    }
}

/// Skips the cut-off line (and any cut-off escape sequence in it) at the front.
fn from_next_line(bytes: &[u8]) -> &[u8] {
    bytes
        .iter()
        .position(|&byte| byte == b'\n')
        .map_or(bytes, |newline| &bytes[newline + 1..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept_after(pushes: &[&str]) -> (String, usize, String) {
        let mut recording = Recording::with_limits(4, 6);
        for bytes in pushes {
            recording.push(bytes.as_bytes());
        }
        let kept = recording.kept();
        (
            String::from_utf8_lossy(kept.start).into_owned(),
            kept.omitted_bytes,
            String::from_utf8_lossy(kept.end).into_owned(),
        )
    }

    #[test]
    fn short_output_is_kept_whole() {
        assert_eq!(
            kept_after(&["ab", "cdef", "ghij"]),
            ("abcd".into(), 0, "efghij".into())
        );
    }

    #[test]
    fn long_output_loses_its_middle() {
        let (start, omitted_bytes, end) = kept_after(&["abcdefgh", "ij\nklm", "\nnop"]);
        assert_eq!(start, "abcd");
        assert_eq!(end, "nop");
        assert_eq!(omitted_bytes, "efghij\nklm\n".len());
    }

    #[test]
    fn end_without_a_line_break_is_kept_as_it_is() {
        let (_, omitted_bytes, end) = kept_after(&["abcdefghijklmnopqrstuvwxyz"]);
        assert_eq!(end, "uvwxyz");
        assert_eq!(omitted_bytes, 16);
    }
}
