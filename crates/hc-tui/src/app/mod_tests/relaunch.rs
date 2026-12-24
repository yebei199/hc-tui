//! `HC_TUI_RELAUNCH`: restart into a newly installed version when quiet.
use super::cjk_ime::split_app;
use super::focus_request_gates::popup;
use super::*;
use crate::app::mouse::WorkspacePress;
use crate::app::wake::WakeKind;
use crate::input::KeybindAction as A;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const COMMAND: &str = "/opt/bin/hc-tui";
const SECOND: Duration = Duration::from_secs(1);

/// What the watched command leads to; `None` while it cannot be resolved.
type Installed = Arc<Mutex<Option<PathBuf>>>;

fn install(installed: &Installed, version: Option<&str>) {
    *installed.lock().unwrap() = version.map(PathBuf::from);
}

/// An app with a focused pane that began to watch `version` at `start`.
fn watching(version: Option<&str>, start: Instant) -> (App, Installed) {
    let mut app = split_app("t1", "");
    let installed = Installed::default();
    install(&installed, version);
    let seen = Arc::clone(&installed);
    let resolve = move |command: &std::path::Path| {
        assert_eq!(command, std::path::Path::new(COMMAND));
        seen.lock().unwrap().clone()
    };
    app.watch_installed(COMMAND.into(), Box::new(resolve), start);
    (app, installed)
}

/// A new version is installed; the time of the first check after it.
fn replaced() -> (App, Installed, Instant) {
    let start = Instant::now();
    let (app, installed) = watching(Some("/store/one"), start);
    install(&installed, Some("/store/two"));
    (app, installed, start + 20 * SECOND)
}

/// A new version is installed and the check for it is due by the real clock.
fn overdue() -> App {
    let start = Instant::now().checked_sub(20 * SECOND).unwrap();
    let (app, installed) = watching(Some("/store/one"), start);
    install(&installed, Some("/store/two"));
    app
}

fn assert_relaunches(app: &mut App) {
    assert!(app.quitting);
    assert_eq!(app.take_restart(), Some(PathBuf::from(COMMAND)));
}

fn assert_stays(app: &mut App) {
    assert!(!app.quitting);
    assert_eq!(app.take_restart(), None);
}

#[tokio::test]
async fn it_is_off_without_the_variable() {
    for value in [None, Some(""), Some("hc-tui"), Some("/no/such/hc-tui")] {
        let mut app = split_app("t1", "");
        let env = value
            .map(|value| ("HC_TUI_RELAUNCH".into(), value.into()))
            .into_iter()
            .collect();
        app.set_relaunch(&env);
        assert_eq!(app.relaunch_deadline(), None, "{value:?}");
    }
    let mut app = split_app("t1", "");
    let here = std::env::current_exe().unwrap();
    app.set_relaunch(
        &[("HC_TUI_RELAUNCH".into(), here.into())]
            .into_iter()
            .collect(),
    );
    let due = app
        .relaunch_deadline()
        .expect("an installed command is watched");
    assert!(app.wake_deadline().is_some_and(|wake| wake <= due));
}

#[tokio::test]
async fn the_same_or_an_unresolvable_version_changes_nothing() {
    let start = Instant::now();
    let (mut app, installed) = watching(Some("/store/one"), start);
    app.tick_relaunch(start + 20 * SECOND);
    assert_stays(&mut app);
    install(&installed, None);
    app.tick_relaunch(start + 40 * SECOND);
    assert_stays(&mut app);

    let (mut never, installed) = watching(None, start);
    install(&installed, Some("/store/two"));
    never.tick_relaunch(start + 20 * SECOND);
    assert_eq!(never.relaunch_deadline(), None);
    assert_stays(&mut never);
}

#[tokio::test]
async fn a_new_version_is_taken_at_the_next_check() {
    let (mut app, _, due) = replaced();
    app.tick_relaunch(due - 10 * SECOND);
    assert_stays(&mut app);
    app.tick_relaunch(due);
    assert_relaunches(&mut app);
}

#[tokio::test]
async fn the_loop_checks_when_the_deadline_passed() {
    let mut app = overdue();
    app.housekeeping(WakeKind::Deadline, None, false, false);
    assert_relaunches(&mut app);
}

#[tokio::test]
async fn recent_input_holds_it_back() {
    let mut app = overdue();
    let pointer = input::MouseInput {
        kind: crate::app::input::MouseEventKind::Moved,
        col: 50,
        row: 10,
        mods: hc_vt::Mods::NONE,
        sgr_position: None,
    };
    app.on_input(UiEvent::Mouse(pointer), 100);
    app.tick_relaunch(Instant::now());
    assert_stays(&mut app);
    app.tick_relaunch(Instant::now() + 4 * SECOND);
    assert_relaunches(&mut app);
}

#[tokio::test]
async fn input_not_yet_delivered_holds_it_back() {
    let (mut app, _, due) = replaced();
    app.on_input(UiEvent::Text("a".into()), 100);
    assert!(app.pane.input_backlog().0 > 0, "the attach never opens");
    app.tick_relaunch(due);
    assert_stays(&mut app);
}

/// Something open or in progress, and how it ends.
type Blocker = (&'static str, fn(&mut App), fn(&mut App));

const BLOCKERS: [Blocker; 6] = [
    ("popup", popup, |app| app.popup = None),
    (
        "dialog",
        |app| app.on_action(A::RenameTab, 100),
        |app| app.dialog = None,
    ),
    (
        "copy mode",
        |app| {
            draw_to(app, 100, 24);
            app.on_action(A::CopyMode, 100);
            assert_eq!(app.mode, Mode::Copy);
        },
        |app| app.exit_copy_mode(false),
    ),
    (
        "scrolled back",
        |app| {
            let vt = app.pane.vt().unwrap();
            vt.feed(&b"line\r\n".repeat(60));
            vt.scroll_delta(-5);
        },
        |app| app.pane.vt().unwrap().scroll_to_bottom(),
    ),
    (
        "pressed row",
        |app| {
            app.workspace_press = Some(WorkspacePress {
                endpoint_id: ClientEndpointId::Local,
                workspace_id: "w".into(),
                start_column: 0,
                start_row: 0,
            });
        },
        |app| app.workspace_press = None,
    ),
    (
        "pending action",
        |app| app.pending_actions = 1,
        |app| app.pending_actions = 0,
    ),
];

#[tokio::test]
async fn whatever_is_open_or_in_progress_holds_it_back_without_a_redraw() {
    for (name, open, close) in BLOCKERS {
        let (mut app, _, due) = replaced();
        open(&mut app);
        let marks = app.sched.marks();
        app.tick_relaunch(due);
        app.tick_relaunch(due + SECOND);
        assert_eq!(app.sched.marks(), marks, "{name}: no redraw");
        assert!(!app.quitting, "{name}");
        close(&mut app);
        app.tick_relaunch(due + 2 * SECOND);
        assert!(app.quitting, "{name}: cleared");
        assert_relaunches(&mut app);
    }
}
