//! A window a person just opened sizes nothing before its first use.
use super::*;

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

/// The host window gets another size.
fn resize(desk: &mut Desk, cols: u16, rows: u16) {
    desk.term = Terminal::new(TestBackend::new(cols, rows)).expect("a test terminal");
    desk.input(UiEvent::Resize { cols, rows });
}

fn mouse(kind: input::MouseEventKind) -> UiEvent {
    UiEvent::Mouse(input::MouseInput {
        kind,
        col: 40,
        row: 10,
        mods: Mods::NONE,
        sgr_position: None,
    })
}

fn key(key: Key, action: Action) -> UiEvent {
    UiEvent::Key(input::TerminalKey::new(KeyInput {
        key,
        mods: Mods::NONE,
        action,
    }))
}

impl Desk {
    /// The sizes asked for, one entry per terminal and size.
    async fn sizes(&mut self) -> Vec<(String, u16, u16)> {
        self.turn().await;
        self.claims().await.into_iter().collect()
    }

    /// Another client gave `terminal` its size, and nothing was opened since.
    async fn taken_away_without_drawing(&mut self, terminal: &str, size: (u16, u16)) {
        self.report_size(terminal, size).await;
        while self.app.pane.is_passive_size().is_none() {
            drive_one(&mut self.app).await;
        }
        drain_events(&mut self.app).await;
    }

    async fn waits_for_the_focus(&mut self) {
        assert!(self.sizes().await.is_empty());
        self.input(UiEvent::Focus(true));
        assert_eq!(self.sizes().await, self.drawn());
    }

    /// The size of the focused pane and its neighbour in the drawn layout.
    fn drawn(&self) -> Vec<(String, u16, u16)> {
        ["t1", "t2"]
            .map(|id| {
                let (cols, rows) = self.app.size_leases[id].allocated_size();
                (id.to_string(), cols, rows)
            })
            .to_vec()
    }
}

#[tokio::test]
async fn a_window_opened_narrow_and_widened_sizes_each_pane_once() {
    let mut desk = opened().await;
    assert!(desk.sizes().await.is_empty(), "opening is no use");
    assert!(desk.wires.iter().all(|(_, params)| params.resumed));
    assert!(desk.app.pane.notice().is_some_and(|n| n.take_control));

    resize(&mut desk, 200, 50);
    let sizes = desk.sizes().await;
    assert_eq!(sizes, desk.drawn(), "once, at the size of the wide window");
    assert!(sizes[0].1 > 60, "{sizes:?}");
    assert!(desk.sizes().await.is_empty());
}

#[tokio::test]
async fn typing_clicking_scrolling_and_pasting_take_the_window_over() {
    use input::MouseEventKind::{Down, ScrollUp};
    for event in [
        key(Key::Char('x'), Action::Press),
        // The menu key.
        key(Key::Functional(57363), Action::Press),
        UiEvent::Text("x".into()),
        UiEvent::Paste(b"x".to_vec()),
        mouse(Down(input::MouseButton::Left)),
        mouse(ScrollUp),
    ] {
        let mut desk = opened().await;
        assert!(desk.sizes().await.is_empty());
        let name = format!("{event:?}");
        desk.input(event);
        assert_eq!(desk.sizes().await, desk.drawn(), "{name}");
    }
}

#[tokio::test]
async fn crossing_the_window_or_letting_a_key_go_is_no_use() {
    let mut desk = Desk::new().await;
    // The program asks for every mouse move and for key releases.
    desk.paint = b"\x1b[?9001l\x1b[?1003h\x1b[?1006h\x1b[=31u";
    desk.app.note_launch(&launched(None), PID);
    desk.turn().await;
    desk.input(mouse(input::MouseEventKind::Moved));
    desk.input(key(Key::Enter, Action::Release));
    // Num Lock and volume up.
    desk.input(key(Key::Functional(57360), Action::Press));
    desk.input(key(Key::Functional(57439), Action::Press));
    desk.turn().await;
    for (core, params) in &mut desk.wires {
        while let Ok(Some(frame)) = timeout(Duration::from_millis(20), core.try_read_frame()).await
        {
            let sent = frame.kind;
            assert!(
                !matches!(sent, Kind::Data | Kind::Resize | Kind::Focus),
                "{sent:?} to {}",
                params.terminal
            );
        }
    }
}

#[tokio::test]
async fn the_focus_takes_a_window_over_only_after_its_first_use() {
    let mut desk = opened().await;
    desk.input(UiEvent::Focus(true));
    assert!(desk.sizes().await.is_empty());
    // Left untouched, and back again.
    desk.input(UiEvent::Focus(false));
    desk.input(UiEvent::Focus(true));
    assert!(desk.sizes().await.is_empty());

    desk.input(key(Key::Char('x'), Action::Press));
    assert_eq!(desk.sizes().await, desk.drawn());
    desk.taken_away("t1", (90, 20)).await;
    desk.taken_away("t2", (90, 20)).await;
    desk.input(UiEvent::Focus(false));
    desk.input(UiEvent::Focus(true));
    assert_eq!(desk.sizes().await, desk.drawn());
}

#[tokio::test]
async fn resizing_an_unused_window_that_lost_the_focus_is_no_use() {
    let mut desk = opened().await;
    desk.input(UiEvent::Focus(false));
    resize(&mut desk, 200, 50);
    assert!(desk.sizes().await.is_empty());
    // It has the focus again, and still nobody used it.
    desk.input(UiEvent::Focus(true));
    assert!(desk.sizes().await.is_empty());
}

/// The frame reads the size of the window itself, so it can be first.
#[tokio::test]
async fn a_resize_drawn_before_its_event_comes_is_a_use() {
    let mut desk = opened().await;
    desk.input(UiEvent::Focus(true));
    assert!(desk.sizes().await.is_empty());
    desk.term = Terminal::new(TestBackend::new(200, 50)).expect("a test terminal");
    assert_eq!(desk.sizes().await, desk.drawn());
    // The event that comes late takes nothing back from somebody else.
    desk.taken_away("t1", (90, 20)).await;
    desk.taken_away("t2", (90, 20)).await;
    desk.input(UiEvent::Resize {
        cols: 200,
        rows: 50,
    });
    assert!(desk.sizes().await.is_empty());
}

#[tokio::test]
async fn scrolling_in_an_unused_window_without_the_focus_takes_it_over() {
    let mut desk = opened().await;
    desk.input(UiEvent::Focus(false));
    desk.turn().await;
    desk.input(mouse(input::MouseEventKind::ScrollUp));
    assert_eq!(desk.sizes().await, desk.drawn());
}

/// Used, and left for another window before its terminals arrived.
#[tokio::test]
async fn a_window_left_before_its_terminals_arrive_waits_for_the_focus() {
    let mut desk = opened().await;
    let terms = desk.app.view.inventory.terminals().clone();
    desk.app.view.inventory_mut().replace(2, vec![]);
    desk.app.reconcile_published_view();
    resize(&mut desk, 200, 50);
    desk.input(UiEvent::Focus(false));
    let terms = terms.into_values().collect();
    desk.app.view.inventory_mut().replace(3, terms);
    desk.app.focused = Some("t1".into());
    desk.app.reconcile_published_view();
    desk.app.sync_target();
    desk.waits_for_the_focus().await;
}

#[tokio::test]
async fn a_repeated_size_is_no_use() {
    let mut desk = opened().await;
    desk.turn().await;
    resize(&mut desk, 120, 40);
    assert!(desk.sizes().await.is_empty());
}

/// Whoever takes over later wins, as in any window that never told its focus.
/// A core that restarted meanwhile is no reason to claim again either.
#[tokio::test]
async fn the_first_use_counts_once() {
    for restarted in [false, true] {
        let mut desk = opened().await;
        desk.turn().await;
        resize(&mut desk, 200, 50);
        desk.sizes().await;
        desk.taken_away("t1", (90, 20)).await;
        desk.taken_away("t2", (90, 20)).await;
        if restarted {
            desk.app.view.core.as_mut().expect("a core").id = "id-host-b".into();
            desk.app.reconcile_published_view();
        }
        resize(&mut desk, 100, 30);
        assert!(desk.sizes().await.is_empty(), "restarted: {restarted}");
    }
}

/// A pane of a full-screen program is one column wider, for it has no
/// scrollbar. The client knows that once the screen arrived.
#[tokio::test]
async fn typing_before_the_screen_arrives_waits_for_the_final_size() {
    typed_before_the_screen(b"\x1b[?9001l\x1b[?1049h").await;
    // The attach stated the final size already.
    typed_before_the_screen(b"\x1b[?9001l").await;
}

async fn typed_before_the_screen(screen: &'static [u8]) {
    let mut desk = Desk::new().await;
    desk.paint = screen;
    desk.app.note_launch(&launched(None), PID);
    draw_now(&mut desk.app, &mut desk.term);
    desk.input(key(Key::Char('x'), Action::Press));
    desk.turn().await;
    let mut asked = std::collections::BTreeSet::new();
    let mut typed = false;
    for (core, params) in &mut desk.wires {
        let mut sized = false;
        while let Ok(Some(frame)) = timeout(Duration::from_millis(20), core.try_read_frame()).await
        {
            match frame.kind {
                Kind::Resize => {
                    sized = true;
                    asked.insert((params.terminal.clone(), frame.payload.to_vec()));
                }
                Kind::Data => {
                    assert!(sized, "the size comes before the key");
                    typed = true;
                }
                _ => {}
            }
        }
    }
    let drawn = desk
        .drawn()
        .into_iter()
        .map(|(id, cols, rows)| (id, [cols.to_le_bytes(), rows.to_le_bytes()].concat()))
        .collect();
    assert_eq!(asked, drawn);
    assert!(typed);
}

#[tokio::test]
async fn a_window_used_before_its_terminals_arrive_claims_them() {
    claims_on_arrival(|app| {
        app.note_launch(&launched(None), PID);
        app.area = (60, 40);
        app.on_input(
            UiEvent::Resize {
                cols: 120,
                rows: 40,
            },
            120,
        );
    })
    .await;
}

#[tokio::test]
async fn a_client_that_restarted_itself_claims_nothing_until_it_gets_the_focus() {
    let mut desk = Desk::new().await;
    desk.app.note_launch(&launched(Some(PID)), PID);
    assert!(desk.sizes().await.is_empty());
    resize(&mut desk, 100, 30);
    desk.waits_for_the_focus().await;
}

#[tokio::test]
async fn a_client_started_from_a_restarted_one_counts_as_opened() {
    let mut desk = Desk::new().await;
    desk.app.note_launch(&launched(Some(PID - 1)), PID);
    desk.input(UiEvent::Focus(true));
    assert!(desk.sizes().await.is_empty());
}

/// A pane whose screen is late is claimed when it comes, and the others are not
/// claimed again meanwhile: two windows would take them from each other forever.
#[tokio::test]
async fn waiting_for_a_late_screen_claims_no_other_pane_twice() {
    let mut desk = opened().await;
    desk.turn().await;
    let late = desk.app.observers.remove("t2");
    resize(&mut desk, 200, 50);
    draw_now(&mut desk.app, &mut desk.term);
    let first: Vec<_> = desk.claims().await.into_iter().map(|c| c.0).collect();
    assert_eq!(first, ["t1"]);
    desk.taken_away_without_drawing("t1", (90, 20)).await;
    for _ in 0..3 {
        draw_now(&mut desk.app, &mut desk.term);
    }
    assert!(desk.claims().await.is_empty());

    desk.app.observers.insert("t2".into(), late.expect("shown"));
    draw_now(&mut desk.app, &mut desk.term);
    let last: Vec<_> = desk.claims().await.into_iter().map(|c| c.0).collect();
    assert_eq!(last, ["t2"]);
}
