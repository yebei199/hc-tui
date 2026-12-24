//! `↵ restart`: `exec` the installed binary with the arguments this
//! process started with. The caller runs it only after the run loop has
//! unwound and the terminal guard has restored the terminal.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

use hc_proto::endpoint::Env;

/// Holds the pid of a process that restarted itself. `exec` keeps the pid, so
/// a child that inherits the variable does not read as restarted.
const RESTARTED: &str = "HC_TUI_RESTARTED";

/// Whether process `pid` with `env` came from [`exec_installed`].
pub fn is_restart(env: &Env, pid: u32) -> bool {
    env.get(OsStr::new(RESTARTED))
        .is_some_and(|value| value.to_str() == Some(pid.to_string().as_str()))
}

fn restart_command(program: &Path, argv: Vec<OsString>) -> Command {
    let mut command = Command::new(program);
    command
        .args(argv)
        .env(RESTARTED, std::process::id().to_string());
    command
}

/// Replaces this process with `program`; returns only when `exec` fails.
pub fn exec_installed(program: &Path, argv: impl IntoIterator<Item = OsString>) -> io::Error {
    restart_with(program, argv, |program, argv| {
        restart_command(program, argv).exec()
    })
}

/// `exec_installed` with the `exec` call injected, so tests observe the
/// path and the arguments without replacing the test process.
pub fn restart_with(
    program: &Path,
    argv: impl IntoIterator<Item = OsString>,
    exec: impl FnOnce(&Path, Vec<OsString>) -> io::Error,
) -> io::Error {
    exec(program, argv.into_iter().collect())
}

#[cfg(test)]
#[path = "restart_tests.rs"]
mod tests;
