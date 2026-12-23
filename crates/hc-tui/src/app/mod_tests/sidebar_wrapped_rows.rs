//! Agent rows on two lines (`[ui.sidebar.agents] wrap_rows`) through the
//! whole draw and mouse dispatch: every line of a row is the row.
use super::agent_fixtures::{grouped_app, press, spaced};
use super::*;
use crate::sidebar::fixture::machine;
use hc_proto::terminal::Terminal;
use ratatui::layout::Rect;

/// Twenty-four wide characters: more than one line of the default sidebar.
const LONG: &str = "给侧边栏的长会话名做折行并且点第二行也能切换过去";

fn named(address: &str, space: &str, created_ms: u64) -> Terminal {
    let mut term = spaced(address, space, created_ms);
    term.labels.insert("herdr.title".into(), LONG.into());
    term
}

fn wrapping(terms: Vec<Terminal>, machines: Vec<hc_proto::machine::MachineView>) -> App {
    let mut app = grouped_app(terms, machines);
    app.shell.agents =
        toml::from_str("wrap_rows = true\nrows = [['state_icon', 'pane']]\n").unwrap();
    app.focused = Some("t1".into());
    app.refresh_projection();
    app
}

/// The cell four columns into the second line of `rect`.
fn second_line(rect: Rect) -> Rect {
    assert_eq!(rect.height, 2, "the row wrapped");
    Rect::new(rect.x + 4, rect.y + 1, 1, 1)
}

#[tokio::test]
async fn a_click_on_the_second_line_focuses_that_agent() {
    let mut app = wrapping(vec![named("t1", "S", 0), named("t2", "S", 1)], vec![]);
    draw_to(&mut app, 120, 40);
    let rects = app.hit_map.agents.clone();
    assert_eq!(rects.len(), 2);
    assert_eq!(rects[1].0.y, rects[0].0.bottom(), "no gap, no overlap");
    press(&mut app, second_line(rects[1].0));
    assert_eq!(app.focused.as_deref(), Some("t2"));
    press(&mut app, second_line(rects[0].0));
    assert_eq!(app.focused.as_deref(), Some("t1"));
}

#[tokio::test]
async fn a_click_on_the_second_line_focuses_an_agent_of_another_machine() {
    let mut app = wrapping(
        vec![named("t1", "S", 0), named("host-a/t3", "S", 0)],
        vec![machine("host-a", "connected")],
    );
    draw_to(&mut app, 120, 40);
    let (rect, _, _) = app
        .hit_map
        .endpoint_agents
        .iter()
        .find(|(_, _, pane)| pane == "host-a/t3")
        .cloned()
        .expect("a row for host-a/t3");
    press(&mut app, second_line(rect));
    assert_eq!(app.focused.as_deref(), Some("host-a/t3"));
}

#[tokio::test]
async fn the_compact_sidebar_keeps_one_line_per_agent() {
    let mut app = wrapping(vec![named("t1", "S", 0), named("t2", "S", 1)], vec![]);
    app.shell.compact_sidebar = true;
    draw_to(&mut app, 120, 40);
    let heights = app
        .hit_map
        .agents
        .iter()
        .map(|(rect, _)| rect.height)
        .collect::<Vec<_>>();
    assert_eq!(heights, [1, 1]);
}
