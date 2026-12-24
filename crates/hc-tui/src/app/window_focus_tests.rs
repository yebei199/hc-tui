//! The outer window that has the focus decides the size of what it shows.
use super::*;
use std::time::Duration;

type Requests = mpsc::Receiver<(testcore::FakeCore, AttachParams)>;

/// Two terminals side by side in the shown tab and one in another tab, all
/// sized by another client. The fake cores answer every attach.
struct Desk {
    app: App,
    term: Terminal<TestBackend>,
    requests: Requests,
    /// The typing viewer wires that were opened, newest last.
    wires: Vec<(testcore::FakeCore, AttachParams)>,
}

impl Desk {
    async fn new() -> Desk {
        let (app, requests) = test_app(vec![
            make_term("t1", "tab1", 1, 150, 45),
            make_term("t2", "tab1", 2, 150, 45),
            make_term("t3", "tab3", 3, 150, 45),
        ]);
        let mut desk = Desk {
            app,
            term: Terminal::new(TestBackend::new(120, 40)).expect("a test terminal"),
            requests,
            wires: Vec::new(),
        };
        desk.app.focused = Some("t1".into());
        desk.app.refresh_projection();
        desk.app.sync_target();
        desk
    }

    /// Draws and serves until nothing more is opened.
    async fn turn(&mut self) {
        loop {
            draw_now(&mut self.app, &mut self.term);
            let next = timeout(Duration::from_millis(60), self.requests.recv()).await;
            let Ok(Some((mut core, params))) = next else {
                break;
            };
            let known = self
                .app
                .view
                .inventory
                .get(&params.terminal)
                .expect("listed");
            let known = serde_json::to_value(known).expect("a plain record");
            core.serve_attach(testcore::attach_result(CH, known, true))
                .await;
            core.send_stream(CH, Kind::Data, b"\x1b[?9001l").await;
            if !params.observe {
                self.wires.push((core, params));
            }
            timeout(testcore::DEADLINE, async {
                while self.app.pane_rx.is_empty() {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .expect("the client reacts to the reply");
            drain_events(&mut self.app).await;
        }
        drain_events(&mut self.app).await;
    }

    fn input(&mut self, event: UiEvent) {
        self.app.on_input(event, 120);
    }

    /// The claims sent since the last call: the terminal and the size asked
    /// for, once each however many wires asked. The core grants them.
    async fn claims(&mut self) -> std::collections::BTreeSet<(String, u16, u16)> {
        let mut claims = std::collections::BTreeSet::new();
        for (core, params) in &mut self.wires {
            while let Ok(Some(frame)) =
                timeout(Duration::from_millis(20), core.try_read_frame()).await
            {
                if frame.kind == Kind::Resize {
                    core.send_stream(CH, Kind::Resize, &frame.payload).await;
                    let at =
                        |i: usize| u16::from_le_bytes([frame.payload[i], frame.payload[i + 1]]);
                    claims.insert((params.terminal.clone(), at(0), at(2)));
                }
            }
        }
        claims
    }

    async fn claimed(&mut self) -> Vec<String> {
        self.turn().await;
        let mut ids: Vec<_> = self
            .claims()
            .await
            .into_iter()
            .map(|claim| claim.0)
            .collect();
        ids.dedup();
        ids
    }

    /// The core reports that another client gave `terminal` its size.
    async fn taken_away(&mut self, terminal: &str, (cols, rows): (u16, u16)) {
        let payload = [cols.to_le_bytes(), rows.to_le_bytes()].concat();
        for (core, params) in &mut self.wires {
            if params.terminal == terminal {
                core.send_stream(CH, Kind::Resize, &payload).await;
            }
        }
        let given_up = async {
            while self.app.sizing.owns(terminal) {
                self.turn().await;
            }
        };
        timeout(testcore::DEADLINE, given_up)
            .await
            .expect("the size is somebody else's now");
    }
}

#[tokio::test]
async fn a_window_that_gains_the_focus_sizes_every_pane_it_shows_once() {
    let mut desk = Desk::new().await;
    assert!(desk.claimed().await.is_empty(), "opening claims nothing");
    assert!(desk.app.pane.notice().is_some_and(|n| n.take_control));

    desk.input(UiEvent::Focus(true));
    assert_eq!(
        desk.claimed().await,
        ["t1", "t2"],
        "the hidden tab is not shown"
    );
    assert!(desk.app.sizing.owns("t1") && desk.app.sizing.owns("t2"));

    // One event, one claim, and losing the focus gives nothing back.
    assert!(desk.claimed().await.is_empty());
    desk.input(UiEvent::Focus(false));
    assert!(desk.claimed().await.is_empty());
    assert!(desk.app.sizing.owns("t1"));
}

#[tokio::test]
async fn a_focused_window_does_not_take_a_size_back_by_itself() {
    let mut desk = Desk::new().await;
    desk.input(UiEvent::Focus(true));
    desk.claimed().await;
    // Another computer's window got the focus. This one never lost its own.
    desk.taken_away("t1", (90, 20)).await;
    for _ in 0..3 {
        desk.app.reconcile_published_view();
        let claims = desk.claimed().await;
        assert!(!claims.contains(&"t1".to_string()), "{claims:?}");
    }
    assert!(desk.app.pane.notice().is_some_and(|n| n.take_control));
    // Going back to it is an event again.
    desk.input(UiEvent::Focus(false));
    desk.input(UiEvent::Focus(true));
    assert!(desk.claimed().await.contains(&"t1".to_string()));
}

#[tokio::test]
async fn resizing_or_switching_tabs_claims_only_in_a_window_known_to_have_the_focus() {
    // `None`: this terminal never reported its focus.
    for (focus, claims) in [(None, false), (Some(false), false), (Some(true), true)] {
        let mut desk = Desk::new().await;
        if let Some(focused) = focus {
            desk.input(UiEvent::Focus(focused));
        }
        desk.claimed().await;
        desk.taken_away("t1", (90, 20)).await;
        desk.taken_away("t2", (90, 20)).await;

        desk.term = Terminal::new(TestBackend::new(100, 30)).expect("a test terminal");
        desk.input(UiEvent::Resize {
            cols: 100,
            rows: 30,
        });
        let resized = desk.claimed().await;
        assert_eq!(!resized.is_empty(), claims, "{focus:?}: {resized:?}");

        desk.app.focus_pane("t3".into());
        desk.claimed().await;
        assert_eq!(desk.app.sizing.owns("t3"), claims, "{focus:?}");
    }
}

#[tokio::test]
async fn a_window_that_reports_its_focus_before_the_terminals_arrive_sizes_them() {
    let mut active = claims_on_arrival(|app| {
        app.on_input(UiEvent::Focus(true), 120);
    })
    .await;
    // The program hears about the focus the window already had.
    assert_eq!(read_kind(&mut active, Kind::Focus).await.payload, [1]);
}

/// Draws a client without terminals, after `before`, then lets one arrive and
/// expects its size to be claimed. Returns the typing wire of that terminal.
async fn claims_on_arrival(before: impl FnOnce(&mut App)) -> testcore::FakeCore {
    let (mut app, mut requests) = test_app(vec![]);
    let mut term = Terminal::new(TestBackend::new(120, 40)).expect("a test terminal");
    app.reconcile_published_view();
    before(&mut app);
    draw_now(&mut app, &mut term);
    app.view
        .inventory_mut()
        .replace(2, vec![make_term("t1", "tab1", 1, 150, 45)]);
    app.reconcile_published_view();
    draw_now(&mut app, &mut term);
    assert!(app.sizing.owns("t1"));
    let (mut active, _) = serve_until(&mut requests, &app, "t1", false).await;
    while app.pane.size_owned_grid().is_none() || app.pane.is_passive_size().is_some() {
        drive_one(&mut app).await;
    }
    drain_events(&mut app).await;
    let (cols, rows) = app.pane.allocated_size();
    let asked = read_kind(&mut active, Kind::Resize).await;
    assert_eq!(
        asked.payload,
        [cols.to_le_bytes(), rows.to_le_bytes()].concat()
    );
    active
}

#[tokio::test]
async fn losing_the_focus_ends_a_press_and_gaining_it_or_a_resize_claims_the_sizes() {
    let mut desk = Desk::new().await;
    desk.claimed().await;
    let press = |desk: &mut Desk| {
        let row = desk.app.hit_map.workspaces[0].rect;
        desk.app.on_mouse(input::MouseInput {
            kind: input::MouseEventKind::Down(input::MouseButton::Left),
            col: row.x + 3,
            row: row.y,
            mods: hc_vt::Mods::NONE,
            sgr_position: None,
        });
        assert!(desk.app.workspace_press.is_some());
    };
    press(&mut desk);
    desk.input(UiEvent::Focus(false));
    assert!(desk.app.workspace_press.is_none());
    assert!(
        desk.claimed().await.is_empty(),
        "a lost focus claims nothing"
    );

    desk.input(UiEvent::Focus(true));
    assert_eq!(desk.claimed().await, ["t1", "t2"]);

    desk.taken_away("t1", (90, 20)).await;
    desk.taken_away("t2", (90, 20)).await;
    press(&mut desk);
    desk.term = Terminal::new(TestBackend::new(100, 30)).expect("a test terminal");
    desk.input(UiEvent::Resize {
        cols: 100,
        rows: 30,
    });
    assert!(desk.app.workspace_press.is_none());
    assert_eq!(desk.claimed().await, ["t1", "t2"]);
}

const PID: u32 = 4242;

/// The environment of a process that `restarted` says restarted itself.
fn launched(restarted: Option<u32>) -> hc_proto::endpoint::Env {
    restarted
        .map(|pid| ("HC_TUI_RESTARTED".into(), pid.to_string().into()))
        .into_iter()
        .collect()
}

/// A desk whose window a person just opened.
async fn opened() -> Desk {
    let mut desk = Desk::new().await;
    desk.app.note_launch(&launched(None), PID);
    desk
}

/// Resizes the window: the next event that would claim in a focused one.
fn resize(desk: &mut Desk) {
    desk.term = Terminal::new(TestBackend::new(100, 30)).expect("a test terminal");
    desk.input(UiEvent::Resize {
        cols: 100,
        rows: 30,
    });
}

#[tokio::test]
async fn a_window_just_opened_claims_what_it_first_shows_once() {
    let mut desk = opened().await;
    assert_eq!(desk.claimed().await, ["t1", "t2"]);
    // Somebody else takes over, and this window never heard of its focus.
    desk.taken_away("t1", (90, 20)).await;
    desk.taken_away("t2", (90, 20)).await;
    resize(&mut desk);
    assert!(desk.claimed().await.is_empty());
}

#[tokio::test]
async fn a_window_that_reported_no_focus_before_showing_anything_claims_nothing() {
    let mut desk = opened().await;
    desk.input(UiEvent::Focus(false));
    assert!(desk.claimed().await.is_empty());
}

#[tokio::test]
async fn a_client_that_restarted_itself_claims_nothing() {
    let mut desk = Desk::new().await;
    desk.app.note_launch(&launched(Some(PID)), PID);
    assert!(desk.claimed().await.is_empty());
    resize(&mut desk);
    assert!(desk.claimed().await.is_empty());
}

#[tokio::test]
async fn a_client_started_from_a_restarted_one_counts_as_opened() {
    let mut desk = Desk::new().await;
    desk.app.note_launch(&launched(Some(PID - 1)), PID);
    assert_eq!(desk.claimed().await, ["t1", "t2"]);
}

#[tokio::test]
async fn a_core_that_restarted_is_not_claimed_again() {
    let mut desk = opened().await;
    desk.claimed().await;
    desk.taken_away("t1", (90, 20)).await;
    desk.taken_away("t2", (90, 20)).await;
    desk.app.view.core.as_mut().expect("a core").id = "id-host-b".into();
    desk.app.reconcile_published_view();
    resize(&mut desk);
    let claims = desk.claimed().await;
    assert!(claims.is_empty(), "{claims:?}");
}

#[tokio::test]
async fn a_window_opened_before_its_terminals_arrive_claims_them() {
    claims_on_arrival(|app| app.note_launch(&launched(None), PID)).await;
}
