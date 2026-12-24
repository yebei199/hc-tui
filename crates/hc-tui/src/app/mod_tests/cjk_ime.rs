//! Where the host cursor goes for an agent that hides its own cursor: the
//! bytes hc-tui writes are fed to a second terminal, which says where an
//! input method would open its candidate window.

use super::hyperlinks::FixedAnsi;
use super::*;

/// The program's cursor inside its pane, zero-based.
const CARET: (u16, u16) = (6, 2);

const REVEAL_CLAUDE: &str = "reveal_hidden_cursor_for_cjk_ime = true\n\
                             cjk_ime_agents = ['claude']\ncjk_ime_cursor_shape = 'steady_bar'\n";

/// A program that wrote a prompt, moved to `CARET` and hid the cursor.
fn hidden_cursor_vt() -> hc_vt::Vt {
    let mut vt = hc_vt::Vt::new(30, 10, 1 << 16);
    vt.feed(b"\x1b[?25lprompt\x1b[3;7H");
    vt
}

/// One tab split between Claude Code (`t1`) and Codex (`t2`), both hiding
/// their cursor, with `focused` focused.
pub(super) fn split_app(focused: &str, experimental: &str) -> App {
    let terms = [("t1", "claude-code"), ("t2", "codex")]
        .map(|(address, program)| {
            let mut term = crate::sidebar::fixture::agent(address, "idle");
            term.status.as_mut().unwrap().app = program.into();
            term.labels.insert("herdr.space".into(), "work".into());
            term.labels.insert("herdr.tab".into(), "tab".into());
            term
        })
        .to_vec();
    let mut app = app_with_terms(terms);
    app.open_attach = Arc::new(|_| Box::pin(std::future::pending()));
    app.pane = pane::Pane::new(app.pane_tx.clone(), app.open_attach.clone());
    app.area = (100, 24);
    app.shell.draw_host_cursor = false;
    app.shell.cjk_ime =
        crate::config::CjkImeReveal::from_config(&toml::from_str(experimental).unwrap());
    app.focused = Some(focused.into());
    app.refresh_projection();
    app.sync_target();
    app.pane.install_vt(hidden_cursor_vt());
    app.sync_observers();
    for observer in app.observers.values_mut() {
        observer.install_vt(hidden_cursor_vt());
    }
    app
}

/// Draws a frame and returns the cursor the host terminal ends up with.
fn host_cursor(app: &mut App) -> hc_vt::Cursor {
    let mut term = Terminal::new(FixedAnsi::new(100, 24)).unwrap();
    let now = Instant::now();
    app.sched.mark_dirty(now);
    app.maybe_draw(&mut term, now).unwrap();
    let mut host = hc_vt::Vt::new(100, 24, 0);
    host.feed(&term.backend_mut().take_bytes());
    host.frame(0).unwrap().cursor
}

/// `CARET` of pane `id` on the host screen.
fn caret_of(app: &App, id: &str) -> (u16, u16) {
    let rect = app
        .hit_map
        .panes
        .iter()
        .find(|pane| pane.pane_id == id)
        .expect("the pane is drawn")
        .inner_rect;
    (rect.x + CARET.0, rect.y + CARET.1)
}

#[tokio::test]
async fn the_focused_listed_agent_gets_a_visible_host_cursor_at_its_caret() {
    let mut app = split_app("t1", REVEAL_CLAUDE);
    let cursor = host_cursor(&mut app);
    assert!(cursor.visible);
    assert_eq!(cursor.position, Some(caret_of(&app, "t1")));
    assert_eq!(
        (cursor.shape, cursor.blinking),
        (hc_vt::CursorShape::Bar, false)
    );
}

#[tokio::test]
async fn an_agent_not_listed_keeps_its_cursor_hidden() {
    // Claude Code is on screen too, but the unlisted Codex has the focus.
    let mut app = split_app("t2", REVEAL_CLAUDE);
    assert!(!host_cursor(&mut app).visible);
}

#[tokio::test]
async fn without_a_list_every_focused_program_is_revealed() {
    let mut app = split_app("t2", "reveal_hidden_cursor_for_cjk_ime = true\n");
    let cursor = host_cursor(&mut app);
    assert!(cursor.visible);
    assert_eq!(cursor.position, Some(caret_of(&app, "t2")));
}

#[tokio::test]
async fn a_hidden_cursor_stays_hidden_by_default() {
    let mut app = split_app("t1", "");
    assert!(!host_cursor(&mut app).visible);
}

#[tokio::test]
async fn a_pane_scrolled_into_history_or_under_an_overlay_reveals_nothing() {
    let mut app = split_app("t1", REVEAL_CLAUDE);
    let vt = app.pane.vt().unwrap();
    vt.feed(&b"line\r\n".repeat(30));
    vt.scroll_delta(-5);
    assert!(!host_cursor(&mut app).visible, "scrolled back");

    let mut app = split_app("t1", REVEAL_CLAUDE);
    app.help = true;
    assert!(!host_cursor(&mut app).visible, "under the help overlay");
}
