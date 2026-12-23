//! Desktop notifications and sound files: what the programs on `PATH` get
//! to run, and what the outer terminal gets when they do not deliver.
use super::m4s2::{app_alerts, captured, publish_word};
use super::*;
use crate::alert_host::AlertHost;
use crate::config::{AgentSoundSetting, ToastDelivery};
use crate::terminal_notify::TerminalNotificationBackend;
use crate::test_support::TestDir;
use crate::testcore;
use std::sync::Mutex;

/// The player tried first on this platform.
const PLAYER: &str = if cfg!(target_os = "macos") {
    "afplay"
} else {
    "paplay"
};

/// What a host-control sink recorded.
type Written = Arc<Mutex<Vec<Vec<u8>>>>;

/// A directory of stand-in programs, used as the whole `PATH`.
struct Programs(TestDir);

impl Programs {
    fn new() -> Programs {
        Programs(TestDir::new("hctui-alerts"))
    }

    /// Adds a program that records its arguments, one line per run, and
    /// then does `body`. A child process writes the file: held open here, it
    /// could leak into a parallel test's fork and fail to run as busy.
    fn add(&self, name: &str, body: &str) {
        let script =
            format!("#!/bin/sh\n{{ printf '[%s]' \"$@\"; echo; }} >> \"$0.runs\"\n{body}\n");
        let written = std::process::Command::new("/bin/sh")
            .args([
                "-c",
                "printf '%s' \"$2\" > \"$1\" && chmod 755 \"$1\"",
                "sh",
            ])
            .arg(self.0.join(name))
            .arg(script)
            .status()
            .unwrap();
        assert!(written.success(), "cannot write the {name} stand-in");
    }

    fn runs(&self, name: &str) -> Vec<String> {
        std::fs::read_to_string(self.0.join(format!("{name}.runs")))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// `app_alerts` on a machine that has just these programs.
    fn app(&self, delivery: ToastDelivery) -> (App, Written) {
        let mut app = app_alerts();
        app.host_alerts.host = AlertHost {
            path: Some(self.0.path().into()),
            desktop: true,
            muted: false,
        };
        app.shell.toast_delivery = delivery;
        app.notify_backend = Some(TerminalNotificationBackend::Ghostty);
        app.in_tmux = false;
        let (written, sink) = captured();
        app.set_host_control(sink);
        (app, written)
    }

    /// The same with sound files configured and no notifications.
    fn sound_app(&self) -> (App, Written) {
        let (mut app, written) = self.app(ToastDelivery::Off);
        app.shell.local_config_path = "/home/user/config/config.toml".into();
        app.shell.sound.done_path = Some("sounds/done.mp3".into());
        app.shell.sound.request_path = Some("sounds/request.mp3".into());
        (app, written)
    }

    /// What the terminal got once the sound for a blocked agent is over.
    async fn after_a_request(&self) -> Written {
        let (mut app, written) = self.sound_app();
        publish_word(&mut app, "t1", "blocked", 1);
        finish_alert(&mut app).await;
        written
    }
}

/// Waits for the next program to end and applies the result, as the run
/// loop does.
async fn finish_alert(app: &mut App) {
    let outcome = tokio::time::timeout(testcore::DEADLINE, app.host_alerts.finished())
        .await
        .expect("an alert program finishes");
    app.on_alert_outcome(outcome);
}

fn bells(written: &Written) -> usize {
    let written = written.lock().unwrap();
    written.iter().filter(|bytes| *bytes == b"\x07").count()
}

#[cfg(not(target_os = "macos"))]
fn terminal_notifications(written: &Written) -> Vec<String> {
    let written = written.lock().unwrap();
    written
        .iter()
        .filter(|bytes| bytes.starts_with(b"\x1b]9;"))
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .collect()
}

/// `address` reports as `agent` and blocks.
fn block_as(app: &mut App, address: &str, agent: &str) {
    let mut terms: Vec<_> = app.view.inventory.terminals().values().cloned().collect();
    let term = terms.iter_mut().find(|t| t.address == address).unwrap();
    let mut status = crate::sidebar::fixture::status("blocked");
    status.app = agent.into();
    term.status = Some(status);
    let seq = app.view.inventory.seq() + 1;
    app.view.inventory_mut().replace(seq, terms);
    app.reconcile_published_view();
}

#[cfg(not(target_os = "macos"))]
#[tokio::test]
async fn a_blocked_agent_sends_one_desktop_notification() {
    let programs = Programs::new();
    programs.add("notify-send", "exit 0");
    let (mut app, written) = programs.app(ToastDelivery::System);
    publish_word(&mut app, "t1", "blocked", 1);
    finish_alert(&mut app).await;
    publish_word(&mut app, "t1", "blocked", 1);
    // The next alert ends the wait: a second notification for the block
    // would have been shown before it.
    publish_word(&mut app, "t1", "working", 1);
    publish_word(&mut app, "t1", "done", 2);
    finish_alert(&mut app).await;
    assert_eq!(
        programs.runs("notify-send"),
        [
            "[--app-name][Herdr][--][t1 needs attention][space-a · 1]",
            "[--app-name][Herdr][--][t1 finished][space-a · 1]",
        ]
    );
    assert!(terminal_notifications(&written).is_empty());
}

#[cfg(not(target_os = "macos"))]
#[tokio::test]
async fn a_failing_notification_program_falls_back_to_the_terminal() {
    let programs = Programs::new();
    programs.add("notify-send", "exit 1");
    let (mut app, written) = programs.app(ToastDelivery::System);
    publish_word(&mut app, "t1", "blocked", 1);
    finish_alert(&mut app).await;
    assert_eq!(programs.runs("notify-send").len(), 1);
    assert_eq!(
        terminal_notifications(&written),
        ["\x1b]9;t1 needs attention: space-a · 1\x1b\\"]
    );
}

/// Through the real loop: the fallback has to reach the terminal without
/// any input or view change waking the client.
#[cfg(not(target_os = "macos"))]
#[tokio::test]
async fn a_missing_notification_program_falls_back_while_the_client_runs() {
    let programs = Programs::new();
    let (mut app, _) = programs.app(ToastDelivery::System);
    let (written_tx, mut written) = mpsc::unbounded_channel();
    app.set_host_control(Box::new(move |bytes| {
        let _ = written_tx.send(bytes.to_vec());
        Ok(())
    }));
    publish_word(&mut app, "t1", "blocked", 1);
    let (_ui_tx, mut ui) = mpsc::channel(1);
    let (_reply_tx, mut replies) = mpsc::channel(1);
    let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let notification = async {
        loop {
            let bytes = written.recv().await.expect("the app holds the sink");
            if bytes.starts_with(b"\x1b]9;") {
                return bytes;
            }
        }
    };
    tokio::select! {
        _ = app.run(&mut term, &mut ui, &mut replies) => panic!("the client quit"),
        bytes = tokio::time::timeout(testcore::DEADLINE, notification) => assert_eq!(
            String::from_utf8(bytes.expect("the terminal notification")).unwrap(),
            "\x1b]9;t1 needs attention: space-a · 1\x1b\\"
        ),
    }
}

#[tokio::test]
async fn completions_and_requests_play_their_own_file() {
    let programs = Programs::new();
    programs.add(PLAYER, "exit 0");
    let (mut app, written) = programs.sound_app();
    publish_word(&mut app, "t1", "working", 1);
    publish_word(&mut app, "t1", "done", 2);
    finish_alert(&mut app).await;
    publish_word(&mut app, "t1", "blocked", 2);
    finish_alert(&mut app).await;
    assert_eq!(
        programs.runs(PLAYER),
        [
            "[/home/user/config/sounds/done.mp3]",
            "[/home/user/config/sounds/request.mp3]",
        ]
    );
    assert_eq!(bells(&written), 0);
}

/// A wrapper that decides to stay silent exits 0 without playing: nothing
/// else may make a sound in its place.
#[tokio::test]
async fn a_player_that_stays_silent_and_exits_0_is_not_replaced() {
    let programs = Programs::new();
    programs.add(PLAYER, "exit 0");
    programs.add("mpv", "exit 0");
    let written = programs.after_a_request().await;
    assert_eq!(programs.runs(PLAYER).len(), 1);
    assert!(programs.runs("mpv").is_empty());
    assert_eq!(bells(&written), 0);
}

#[cfg(not(target_os = "macos"))]
#[tokio::test]
async fn a_failing_player_passes_the_sound_to_the_next() {
    let programs = Programs::new();
    programs.add("paplay", "exit 1");
    programs.add("ffplay", "exit 0");
    let written = programs.after_a_request().await;
    assert_eq!(programs.runs("paplay").len(), 1);
    assert_eq!(
        programs.runs("ffplay"),
        ["[-nodisp][-autoexit][-loglevel][quiet][/home/user/config/sounds/request.mp3]"]
    );
    assert_eq!(bells(&written), 0);
}

#[tokio::test]
async fn the_bell_rings_once_when_no_player_plays_the_file() {
    let programs = Programs::new();
    programs.add(PLAYER, "exit 1");
    let written = programs.after_a_request().await;
    assert_eq!(programs.runs(PLAYER).len(), 1);
    assert_eq!(bells(&written), 1);
}

/// The player stops itself and never ends. The paused clock jumps to the
/// time limit, so the outcome arrives only if the player was killed and
/// reaped.
#[tokio::test(start_paused = true)]
async fn a_hanging_player_is_killed_and_the_bell_rings() {
    let programs = Programs::new();
    programs.add(PLAYER, "kill -STOP $$");
    let (mut app, written) = programs.sound_app();
    publish_word(&mut app, "t1", "blocked", 1);
    let outcome = app.host_alerts.finished().await;
    app.on_alert_outcome(outcome);
    assert_eq!(bells(&written), 1);
}

#[tokio::test]
async fn an_agent_switched_off_makes_no_sound() {
    let programs = Programs::new();
    programs.add(PLAYER, "exit 0");
    let (mut app, written) = programs.sound_app();
    app.shell.sound.agents.claude = AgentSoundSetting::Off;
    block_as(&mut app, "t1", "claude");
    block_as(&mut app, "t2", "codex");
    finish_alert(&mut app).await;
    assert_eq!(programs.runs(PLAYER).len(), 1, "only codex may sound");
    assert_eq!(bells(&written), 0);
}

#[tokio::test]
async fn the_kill_switch_silences_files_and_the_bell() {
    let programs = Programs::new();
    programs.add(PLAYER, "exit 0");
    let (mut app, written) = programs.sound_app();
    // Without a file for it, a completion would ring the bell.
    app.shell.sound.done_path = None;
    app.host_alerts.host.muted = true;
    publish_word(&mut app, "t1", "working", 1);
    publish_word(&mut app, "t1", "done", 2);
    publish_word(&mut app, "t1", "blocked", 2);
    app.host_alerts.host.muted = false;
    publish_word(&mut app, "t1", "working", 3);
    publish_word(&mut app, "t1", "blocked", 3);
    finish_alert(&mut app).await;
    assert_eq!(programs.runs(PLAYER).len(), 1, "only the last was audible");
    assert_eq!(bells(&written), 0);
}
