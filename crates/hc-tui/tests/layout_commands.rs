//! `hc-tui layout …` as other programs call it: the compiled binary without
//! a terminal, against a scratch endpoint where no core runs. A fake `hc` and
//! a fake `ssh` lead `PATH` and record every start.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

mod support;

use support::TestDir;

struct Scratch {
    root: TestDir,
}

impl Scratch {
    fn new() -> Self {
        // Short, so the socket path fits `sun_path` on macOS too.
        let parent = if cfg!(target_os = "macos") {
            PathBuf::from("/tmp")
        } else {
            std::env::temp_dir()
        };
        let root = TestDir::new_in(&parent, "hctui-lay");
        for dir in ["home", "bin", "run"] {
            fs::create_dir(root.join(dir)).expect("the test directory is new and writable");
        }
        for program in ["hc", "ssh"] {
            let path = root.join("bin").join(program);
            let record = root.join("started");
            let script = format!(
                "#!/bin/sh\necho \"{program} $*\" >> \"{}\"\nexit 1\n",
                record.display()
            );
            fs::write(&path, script).expect("the scratch bin directory is writable");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
                .expect("the script was just written by this user");
        }
        Self { root }
    }

    fn socket(&self) -> PathBuf {
        self.root.join("s.sock")
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hc-tui"));
        command
            .args(args)
            .env_clear()
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.root.join("bin").display()),
            )
            .env("HOME", self.root.join("home"))
            .env("XDG_RUNTIME_DIR", self.root.join("run"))
            .env("HC_SESSION", "hctui-test-scratch")
            .env("HC_SOCKET", self.socket())
            .stdin(Stdio::null())
            .current_dir(&self.root);
        // Coverage of the binary goes where the tool that measures it says.
        if let Some(file) = std::env::var_os("LLVM_PROFILE_FILE") {
            command.env("LLVM_PROFILE_FILE", file);
        }
        command
    }

    /// Nothing ran `hc` or `ssh`.
    fn nothing_started(&self) -> bool {
        !self.root.join("started").exists()
    }
}

/// The failure object: exactly one JSON line on stderr, nothing on stdout.
fn failure(output: &Output) -> (String, String) {
    assert!(output.stdout.is_empty(), "stdout: {:?}", output.stdout);
    let stderr = String::from_utf8(output.stderr.clone()).expect("messages are UTF-8");
    assert_eq!(stderr.lines().count(), 1, "stderr: {stderr}");
    let value: serde_json::Value =
        serde_json::from_str(&stderr).expect("a failure is a JSON object");
    let text = |key: &str| {
        let text = value["error"][key].as_str();
        text.expect("a failure has a kind and a message").to_owned()
    };
    (text("kind"), text("message"))
}

const COMMANDS: &[&[&str]] = &[
    &["layout", "show"],
    &["layout", "run", "--space"],
    &["layout", "run", "--split", "t1", "right"],
    &["layout", "rename", "--tab", "t1", "name"],
    &["layout", "close", "t1"],
    &["layout", "focus", "t1"],
];

#[test]
fn a_stopped_core_exits_3_and_is_not_started() {
    let scratch = Scratch::new();
    for args in COMMANDS {
        let output = scratch.command(args).output().unwrap();
        assert_eq!(output.status.code(), Some(3), "{args:?}");
        assert_eq!(failure(&output).0, "core_stopped", "{args:?}");
    }
    assert!(!scratch.socket().exists());
    assert!(scratch.nothing_started());
}

/// A crashed core leaves its socket file behind; nobody accepts on it.
#[test]
fn a_refused_socket_is_a_stopped_core_too() {
    let scratch = Scratch::new();
    drop(std::os::unix::net::UnixListener::bind(scratch.socket()).unwrap());
    // A sibling test's fork can hold the listener for a moment, until it execs.
    for _ in 0..200 {
        if std::os::unix::net::UnixStream::connect(scratch.socket()).is_err() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let output = scratch.command(&["layout", "show"]).output().unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(failure(&output).0, "core_stopped");
    assert!(scratch.nothing_started());
}

/// Something listens and never answers: not a stopped core, and the command
/// still ends.
#[test]
fn a_silent_core_times_out() {
    let scratch = Scratch::new();
    let _listener = std::os::unix::net::UnixListener::bind(scratch.socket()).unwrap();
    let output = scratch.command(&["layout", "show"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(failure(&output).0, "timeout");
    assert!(scratch.nothing_started());
}

/// Inside a terminal of the same core the client refuses to start; the
/// commands are made for that place.
#[test]
fn the_nesting_check_does_not_apply() {
    let scratch = Scratch::new();
    let output = scratch
        .command(&["layout", "show"])
        .env("HC_TERMINAL_ID", "t1")
        .env("HC_TERMINAL_SOCKET", scratch.socket())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(failure(&output).0, "core_stopped");
}

#[test]
fn an_unreachable_machine_is_not_a_stopped_core() {
    let scratch = Scratch::new();
    let output = scratch
        .command(&["--remote", "host-a", "layout", "show"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(failure(&output).0, "unavailable");
}

#[test]
fn a_wrong_command_line_fails_before_connecting() {
    let scratch = Scratch::new();
    let output = scratch.command(&["layout", "bogus"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let (kind, message) = failure(&output);
    assert_eq!(kind, "usage");
    assert!(message.contains("bogus"), "{message}");
}

#[test]
fn help_lists_the_commands_without_a_core() {
    let scratch = Scratch::new();
    for args in [&["layout", "--help"][..], &["layout"]] {
        let output = scratch.command(args).output().unwrap();
        assert!(output.status.success());
        let help = String::from_utf8(output.stdout).unwrap();
        for word in ["show", "run", "--split", "rename", "close", "focus"] {
            assert!(help.contains(word), "{word}");
        }
    }
    let output = scratch.command(&["--help"]).output().unwrap();
    assert!(String::from_utf8(output.stdout).unwrap().contains("layout"));
}
