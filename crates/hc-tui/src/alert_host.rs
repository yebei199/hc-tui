// Derived in part from herdr src/platform/linux.rs (`run_notification_command`,
// the display check) and src/sound.rs (the player time limit) (Apache-2.0).
//! The machine alerts are delivered on — where this client runs, also with
//! `--remote` — and the one way alerts run a program there.

use std::ffi::OsString;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

/// herdr's bound on one audio player. It holds for the notification
/// program too, which herdr waits for without a limit.
const PROGRAM_LIMIT: Duration = Duration::from_secs(15);

/// What the client's machine offers to alerts.
#[derive(Clone, Debug)]
pub(crate) struct AlertHost {
    /// The `PATH` programs are looked up in; `None` is this process's own.
    pub path: Option<OsString>,
    /// A desktop session is there to show a notification.
    pub desktop: bool,
    /// `HERDR_DISABLE_SOUND`/`NEXTEST` — the reference playback kill-switch.
    pub muted: bool,
}

impl AlertHost {
    pub(crate) fn detect() -> AlertHost {
        let set = |name: &str| std::env::var_os(name).is_some();
        let muted = set("HERDR_DISABLE_SOUND") || set("NEXTEST");
        if cfg!(test) {
            // A test that brings no programs of its own finds none, so it
            // can never reach a real desktop or speaker.
            return AlertHost {
                path: Some("/nonexistent".into()),
                desktop: false,
                muted,
            };
        }
        AlertHost {
            path: None,
            desktop: cfg!(target_os = "macos") || set("DISPLAY") || set("WAYLAND_DISPLAY"),
            muted,
        }
    }

    /// `program`, looked up by name when it runs, so that a wrapper earlier
    /// in `PATH` decides what happens.
    pub(crate) fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        if let Some(path) = &self.path {
            command.env("PATH", path);
        }
        command
    }
}

/// Runs `command` and waits for it off the event loop. `true` when it exits
/// 0; `false` when it is missing, fails or runs into the limit, where it is
/// killed with everything it started.
///
/// It gets no stdio and its own process group: a player that would read
/// keys from the terminal itself (mpv) does not when in the background.
pub(crate) async fn succeeds(mut command: Command) -> bool {
    command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let exited = tokio::time::timeout(PROGRAM_LIMIT, child.wait()).await;
    if let Ok(status) = exited {
        return status.is_ok_and(|status| status.success());
    }
    if let Some(pid) = child.id() {
        crate::update_run::signal_group(pid as i32, libc::SIGKILL);
    }
    let _ = child.wait().await;
    false
}
