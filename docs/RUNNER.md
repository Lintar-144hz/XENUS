# XENUS Universal Application Runner

The runner is XENUS's single entry point for starting applications, whether
they are graphical or terminal programs. It is implemented in Rust
(`rust/ucore/src/runner.rs`, exported through `include/xenus/runner.h`) and uses
direct process execution.

## Command line

```sh
xenus run <application> [arguments...]
xenus run --detach <application> [arguments...]
xenus run --shell '<command line>'
```

| Option | Meaning |
|---|---|
| `-d`, `--detach` | `setsid()`, redirect stdio to `/dev/null`, print the child PID |
| `-s`, `--shell` | deliberately execute through `/bin/sh -c` |
| `--` | stop parsing runner options; the next word is the program |

Examples:

```sh
xenus run firefox
xenus run mpv --fullscreen video.mkv
xenus run ./build/my-tool --verbose
xenus run /opt/app/bin/app --profile work
xenus run --shell 'echo $HOME && date'
```

Without `--shell`, the line typed in the GUI Run Dialog (`Alt+F2`) is split into
an argv vector. Quotes and backslash escapes are honoured; variables, globs,
pipes, redirection and `&&` are **not** interpreted. To request the shell
explicitly from the dialog, prefix the line with `!`:

```text
!echo $HOME | wc -c
```

## Resolution rules

1. A program containing `/` is used as an absolute or relative path.
2. Otherwise each `PATH` entry is tried in order (an empty entry means the
   current directory).
3. If `PATH` has no match, XENUS tries its small platform fallback list
   (Termux, `/system/bin`, `/usr/local/bin`, `/usr/bin`, `/bin`).
4. The first executable (`X_OK`) is passed to `execv()`.

No globbing or alias expansion is performed.

## Process model

- One `fork()` + `execv()`; no helper daemon and no background thread.
- An `O_CLOEXEC` pipe reports `exec` failures back to the parent, so a missing
  interpreter or permission error is a real error instead of a silent success.
- Foreground mode (`xenus run`) waits and propagates the exit status
  (a signal death becomes `128 + signal`).
- Detached mode is a session leader with stdio on `/dev/null`, suitable for GUI
  applications started from the panel.
- Stack buffers are used for parsing and path resolution; the normal launch
  path does not allocate.

## UCore and process-manager integration

Every successful launch:

- is stored in UCore's bounded launched-child registry
  (`xenus_core_process_launched()`; 16 entries in `rust/ucore/src/process.rs`);
- writes a UCore log record;
- emits `XENUS_CORE_EV_PROCESS` with source `runner`.

`xenus run` initializes UCore for the duration of the command, so launches made
from a plain terminal are recorded too. The desktop's existing `poll()` loop
does not change; the registry is passive and never polls.

## Graphical Run Dialog

`Alt+F2` opens the native Xlib dialog. On `Enter`:

- a URL-looking input opens in the configured browser;
- a leading `!` runs the rest through the shell explicitly;
- everything else is passed to the runner and executed directly.

The dialog stays a thin presentation layer: all process work belongs to the
Rust runner. Before launching, it passes through the same
`xenus_security_gate_exec()` policy used by the old command path. Only an
`ALLOW` decision uses the direct runner; `RESTRICT`/`SANDBOX` targets keep the
existing restricted compatibility path, and `DENY` is refused with a dialog.
The `xenus run` CLI is an explicit terminal action comparable to invoking the
program directly, so it is not sandboxed by the desktop policy.

## Error codes

| Code | Value | Meaning |
|---|---:|---|
| `XENUS_RUN_ERR_ARG` | -1 | invalid argv/capacity |
| `XENUS_RUN_ERR_EMPTY` | -2 | empty command |
| `XENUS_RUN_ERR_NOT_FOUND` | -3 | executable not found in PATH or at the path |
| `XENUS_RUN_ERR_EXEC` | -4 | `execv()` failed (errno is in the message) |
| `XENUS_RUN_ERR_FORK` | -5 | `fork()` failed |
| `XENUS_RUN_ERR_WAIT` | -6 | `waitpid()` failed |
| `XENUS_RUN_ERR_INTERNAL` | -7 | internal parse/state failure |

`xenus_runner_last_error()` returns a human-readable reason for the most recent
negative result.
