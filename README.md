![cmdo: copy the command and its output](https://raw.githubusercontent.com/simplysabir/cmdo/master/assets/banner.png)

# cmdo

Put `cmdo` in front of a command. The command runs as usual, and when it
finishes, the command and everything it printed are on your clipboard.

```
$ cmdo cargo test
test reads_config ... FAILED
test result: FAILED. 2 passed; 1 failed
cmdo: copied 4 lines
```

Your clipboard now holds:

```
$ cargo test
test reads_config ... FAILED
test result: FAILED. 2 passed; 1 failed
[exit 101]
```

Like `pbcopy`, it does nothing unless you type it. A command run without
`cmdo` is not copied, recorded or changed in any way.

## Install

```
cargo install cmdo
cmdo setup
```

`cmdo setup` is optional and only needed once. It adds `alias cmdo='cmdo '` to
your `.zshrc`, which lets zsh expand your own aliases after `cmdo`, so
`cmdo gs` works when `gs` is your alias for `git status`.

cmdo needs macOS, because it copies with `pbcopy`.

## Usage

```
cmdo git status            # run a program with arguments
cmdo 'git log | head'      # quote a pipeline to copy the piped result
cmdo --help
```

- Output appears live, with colours and prompts working as they normally do.
- The copy happens when the command exits, including when it fails or you stop
  it with Ctrl-C.
- `cmdo` exits with the command's own exit code.

## What gets copied

- The first line is `$ ` followed by the command.
- The output follows as plain text. Colours are removed, and a progress bar is
  copied as its final state instead of every frame.
- `[exit N]` is added when the command failed.
- A full-screen program such as vim or htop is copied as
  `[interactive program]`.
- Output over 2 MB keeps its first and last megabyte, with a line saying how
  much was left out.

## Good to know

- **Pagers.** `cmdo git log` opens the pager as usual, and the copy then
  contains what the pager drew. Use `cmdo 'git --no-pager log'` or pipe
  through `cat` inside the quotes.
- **Pipelines.** `cmdo git log | head` copies all of `git log`, because the
  shell gives the pipe to `head`. Quote the whole pipeline instead.
- **Shell functions and builtins** are not visible to `cmdo`, since it is a
  separate program. Aliases work after `cmdo setup`.
- **The copied command is the expanded one.** `cmdo ls *.rs` is copied as
  `$ ls a.rs b.rs`.
- **Background processes.** A command that leaves a process running in the
  background keeps `cmdo` waiting until that process closes the terminal.
- **`kill -9` on cmdo** can leave the terminal in raw mode. Type `reset` and
  press Enter to fix it.

## How it works

`cmdo` runs the command inside a pseudo-terminal, so the command still sees a
real terminal. It passes your keystrokes in and the output out, keeps a copy
of the output in memory, and when the command exits it cleans that copy up and
pipes it to `pbcopy`. Nothing is written to disk and nothing keeps running
afterwards.

## License

MIT
