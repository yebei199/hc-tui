//! `[ui.sidebar.agents] wrap_rows`: a row too long for the panel takes a
//! second line, and heights, hits, tree lines and scrolling follow it.

use crate::chrome::ClientShellConfig;
use crate::chrome::agent_folds::AgentFolds;
use crate::chrome::agent_tree_fixture::{all_expanded, config, worker};
use crate::chrome::render::ShellHitMap;
use crate::chrome::snapshot::ClientShellSnapshot;
use crate::chrome::text::display_width;
use crate::config::AgentPanelSortConfig::Spaces;
use crate::project::project;
use crate::sidebar::fixture::{agent, view};
use hc_proto::terminal::Terminal;
use ratatui::{buffer::Buffer, layout::Rect};

/// The rows of the panel's own heading, above the list.
const HEADING: u16 = 3;
/// The first line of the list in `spaces` sort.
const SPACE: &str = " ▾ acme-shop";
/// Twelve wide characters: 24 cells.
const LONG: &str = "侧边栏长名字折成两行显示";

/// The panel with one `state_icon pane` row per agent and wrapping on.
fn wrapping() -> ClientShellConfig {
    with_agents("wrap_rows = true\nrows = [['state_icon', 'pane']]\n")
}

fn with_agents(text: &str) -> ClientShellConfig {
    let mut shell = config(Spaces);
    shell.agents = toml::from_str(text).unwrap();
    shell
}

/// A working agent whose pane was named `name` by hand.
fn named(address: &str, name: &str, created_ms: u64) -> Terminal {
    let mut term = agent(address, "working");
    term.created_ms = created_ms;
    term.labels.insert("herdr.space".into(), "acme-shop".into());
    term.labels.insert("herdr.title".into(), name.into());
    term
}

struct Panel {
    buffer: Buffer,
    hits: ShellHitMap,
    scroll: usize,
}

impl Panel {
    /// The list's lines, trailing blanks cut. The cell a wide character
    /// covers is skipped, so the text reads as it does on screen.
    fn lines(&self) -> Vec<String> {
        let mut lines = (HEADING..self.buffer.area.height)
            .map(|y| {
                let mut line = String::new();
                let mut x = 0;
                while x < self.buffer.area.width {
                    let symbol = self.buffer[(x, y)].symbol();
                    line.push_str(symbol);
                    x += display_width(symbol).max(1) as u16;
                }
                line.trim_end().to_owned()
            })
            .collect::<Vec<_>>();
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        lines
    }

    /// Each agent's first list line and height.
    fn rows(&self) -> Vec<(&str, u16, u16)> {
        self.hits
            .agents
            .iter()
            .map(|(rect, pane)| (pane.as_str(), rect.y - HEADING, rect.height))
            .collect()
    }
}

/// The panel drawn `width` cells wide with `body` list lines, `t1` focused.
fn panel(terms: Vec<Terminal>, shell: &ClientShellConfig, (width, body): (u16, u16)) -> Panel {
    scrolled(terms, shell, (width, body), "t1", (0, false))
}

/// `panel` with every worker helper unfolded.
fn expanded(terms: Vec<Terminal>, shell: &ClientShellConfig, size: (u16, u16)) -> Panel {
    let snapshot = project(&view(terms, vec![]), Some("t1")).snapshot;
    let helpers = all_expanded(&snapshot);
    let folds = AgentFolds {
        expanded_helpers_local: &helpers,
        ..AgentFolds::empty()
    };
    render(&snapshot, shell, size, &folds, (0, false))
}

fn scrolled(
    terms: Vec<Terminal>,
    shell: &ClientShellConfig,
    size: (u16, u16),
    focused: &str,
    scroll: (usize, bool),
) -> Panel {
    let snapshot = project(&view(terms, vec![]), Some(focused)).snapshot;
    render(&snapshot, shell, size, &AgentFolds::empty(), scroll)
}

fn render(
    snapshot: &ClientShellSnapshot,
    shell: &ClientShellConfig,
    (width, body): (u16, u16),
    folds: &AgentFolds<'_>,
    (mut scroll, mut reveal): (usize, bool),
) -> Panel {
    let area = Rect::new(0, 0, width, HEADING + body);
    let mut buffer = Buffer::empty(area);
    let mut hits = ShellHitMap::default();
    super::render_agent_panel_with_folds(
        &mut buffer,
        area,
        snapshot,
        shell,
        folds,
        &mut scroll,
        &mut reveal,
        None,
        &mut hits,
    );
    Panel {
        buffer,
        hits,
        scroll,
    }
}

#[test]
fn a_long_chinese_name_continues_under_its_first_character() {
    let drawn = panel(
        vec![named("t1", LONG, 0), named("t2", "短名", 1)],
        &wrapping(),
        (16, 6),
    );
    // 13 cells are left for the name: six characters, and no half of a seventh.
    assert_eq!(
        drawn.lines(),
        [SPACE, " ● 侧边栏长名字", "   折成两行显示", " ● 短名"]
    );
    assert_eq!(drawn.rows(), [("t1", 1, 2), ("t2", 3, 1)]);
    let active = wrapping().palette.active_row_bg;
    for x in 0..16 {
        for y in 1..3 {
            assert_eq!(drawn.buffer[(x, HEADING + y)].bg, active, "({x},{y})");
        }
        assert_ne!(drawn.buffer[(x, HEADING + 3)].bg, active, "({x},3)");
    }
}

#[test]
fn a_row_that_fits_exactly_stays_on_one_line() {
    let fits = panel(vec![named("t1", "侧边栏长名字x", 0)], &wrapping(), (16, 6));
    assert_eq!(fits.lines(), [SPACE, " ● 侧边栏长名字x"]);
    let over = panel(vec![named("t1", "侧边栏长名字xy", 0)], &wrapping(), (16, 6));
    // A Latin word moves down whole.
    assert_eq!(over.lines(), [SPACE, " ● 侧边栏长名字", "   xy"]);
}

#[test]
fn what_would_need_a_third_line_is_ellipsized() {
    let name = "给侧边栏的长会话名做折行并且第二行也放不下";
    let drawn = panel(vec![named("t1", name, 0)], &wrapping(), (16, 6));
    assert_eq!(
        drawn.lines(),
        [SPACE, " ● 给侧边栏的长", "   会话名做折行…"]
    );
    assert_eq!(drawn.rows(), [("t1", 1, 2)]);
}

#[test]
fn rows_keep_one_line_unless_asked() {
    let shell = with_agents("rows = [['state_icon', 'pane']]\n");
    let drawn = panel(vec![named("t1", LONG, 0)], &shell, (16, 6));
    assert_eq!(drawn.lines(), [SPACE, " ● 侧边栏长名字…"]);
    assert_eq!(drawn.rows(), [("t1", 1, 1)]);
}

#[test]
fn each_configured_row_wraps_on_its_own() {
    let shell =
        with_agents("wrap_rows = true\nrows = [['state_icon', 'pane'], ['status_message']]\n");
    let mut term = named("t1", "短名", 0);
    term.status.as_mut().unwrap().msg = "two shells still running".into();
    let drawn = panel(vec![term], &shell, (20, 6));
    assert_eq!(
        drawn.lines(),
        [SPACE, " ● 短名", "   two shells still", "   running"]
    );
    assert_eq!(drawn.rows(), [("t1", 1, 3)]);
}

#[test]
fn the_tree_lines_pass_a_wrapped_worker_and_start_below_a_wrapped_parent() {
    let terms = vec![
        named("t1", "给长名字的会话折成两行", 0),
        worker(
            ("t2", "修复侧边栏的连接线显示"),
            "t1",
            Some("working"),
            "codex",
            1,
        ),
        worker(("t3", "task-2"), "t1", Some("working"), "codex", 2),
    ];
    let drawn = expanded(terms, &wrapping(), (20, 8));
    assert_eq!(
        drawn.lines(),
        [
            SPACE,
            " ● 给长名字的会话  ▾",
            "   折成两行",
            " ├ ● 修复侧边栏的连",
            " │   接线显示",
            " └ ● task-2",
        ]
    );
    assert_eq!(drawn.rows(), [("t1", 1, 2), ("t2", 3, 2), ("t3", 5, 1)]);
}

#[test]
fn the_helper_chevron_stays_on_a_wrapped_parents_first_line() {
    let shell = wrapping();
    let parent = named("t1", "给长名字的会话折成两行", 0);
    let blocked = worker(("t2", "task-1"), "t1", Some("blocked"), "codex", 1);
    let drawn = panel(vec![parent.clone(), blocked], &shell, (20, 8));
    let lines = drawn.lines();
    // The chevron's two cells push one more character down.
    assert_eq!(lines[..3], [SPACE, " ● 给长名字的会话  ▸", "   折成两行"]);
    let toggles = drawn
        .hits
        .extra
        .agent_helper_toggles
        .iter()
        .map(|(rect, _, pane)| (*rect, pane.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(toggles, [(Rect::new(18, HEADING + 1, 2, 1), "t1")]);

    // A summary row follows the parent's second line.
    let hidden = worker(("t2", "task-1"), "t1", Some("working"), "codex", 1);
    let drawn = panel(vec![parent, hidden], &shell, (20, 8));
    assert!(drawn.lines()[3].ends_with("▸ +1 helper"));
    let summary = drawn.hits.extra.agent_helper_summaries[0].0;
    assert_eq!((summary.y, summary.height), (HEADING + 3, 1));
}

#[test]
fn a_list_of_mixed_heights_scrolls_to_its_end_and_reveals_the_focused_row() {
    let terms = || {
        vec![
            named("t1", LONG, 0),
            named("t2", "短名", 1),
            named("t3", LONG, 2),
            named("t4", "短名", 3),
        ]
    };
    // A header and six lines of rows in a list of four; a row that would be cut is not drawn.
    let top = panel(terms(), &wrapping(), (16, 4));
    assert_eq!(top.rows(), [("t1", 1, 2), ("t2", 3, 1)]);
    assert_eq!(top.hits.agent_max_scroll, 2);

    let end = [("t2", 0, 1), ("t3", 1, 2), ("t4", 3, 1)];
    let past = scrolled(terms(), &wrapping(), (16, 4), "t1", (99, false));
    assert_eq!((past.scroll, past.rows()), (2, end.to_vec()));
    let revealed = scrolled(terms(), &wrapping(), (16, 4), "t4", (0, true));
    assert_eq!((revealed.scroll, revealed.rows()), (2, end.to_vec()));
}

#[test]
fn the_scrollbars_column_counts_when_rows_are_measured() {
    let terms = (0..3)
        .map(|n| named(&format!("t{}", n + 1), "侧边栏长名字x", n))
        .collect();
    let drawn = panel(terms, &wrapping(), (16, 3));
    assert_eq!(drawn.rows(), [("t1", 1, 2)]);
    assert_eq!(drawn.hits.agents[0].0.width, 15);
    assert_eq!(drawn.hits.agent_scrollbar.x, 15);
    let lines = drawn.lines();
    assert!(lines[1].starts_with(" ● 侧边栏长名字"), "{lines:?}");
    assert!(lines[2].starts_with("   x"), "{lines:?}");
}
