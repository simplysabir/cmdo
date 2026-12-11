use std::{
    io::{self, Write},
    process::{Command, Stdio},
};

const COPY_PROGRAM: &str = "pbcopy";

pub(crate) fn copy(text: &str) -> io::Result<()> {
    let mut copy_program = Command::new(COPY_PROGRAM)
        // Without a UTF-8 locale pbcopy garbles non-ASCII text.
        .env("LC_CTYPE", "UTF-8")
        .stdin(Stdio::piped())
        .spawn()?;

    let Some(mut input) = copy_program.stdin.take() else {
        return Err(io::Error::other(format!(
            "{COPY_PROGRAM} has no input pipe"
        )));
    };
    input.write_all(text.as_bytes())?;
    // Closing the pipe tells pbcopy the text is complete.
    drop(input);

    let status = copy_program.wait()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{COPY_PROGRAM} failed ({status})"
        )))
    }
}
