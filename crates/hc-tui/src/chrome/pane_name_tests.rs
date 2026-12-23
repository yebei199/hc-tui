//! A label given by hand names a pane before the title its program reports,
//! wherever hc-tui shows the pane's name.

use crate::chrome::agent_tree_fixture::{agent_rows, config_with_row, lines, row, worker};
use crate::chrome::navigator::{NavigatorState, NavigatorTarget, navigator_rows};
use crate::chrome::snapshot::ClientEndpointId;
use crate::config::AgentPanelSortConfig::Spaces;
use crate::config::AgentSidebarToken::{Pane, StateIcon};
use crate::project::{Projection, project};
use crate::sidebar::fixture::{agent, view};
use hc_proto::terminal::Terminal;

/// `t1` reports the title `reported`; `label` is its label, if any.
fn titled(label: Option<&str>) -> Terminal {
    let mut term = agent("t1", "working");
    term.status.as_mut().unwrap().title = "reported".into();
    term.labels.insert("herdr.space".into(), "acme-shop".into());
    if let Some(label) = label {
        term.labels.insert("herdr.title".into(), label.into());
    }
    term
}

fn projected(terms: Vec<Terminal>) -> Projection {
    project(&view(terms, vec![]), Some("t1"))
}

/// The first line of `pane`'s agent row with the rows `state_icon pane`.
fn sidebar(terms: Vec<Terminal>, pane: &str) -> String {
    let shell = config_with_row(Spaces, vec![StateIcon, Pane]);
    let snapshot = projected(terms).snapshot;
    let rows = agent_rows(&snapshot, &shell);
    lines(row(&rows, pane), &shell, 40).remove(0)
}

#[test]
fn the_sidebar_pane_token_reads_the_label_then_the_reported_title() {
    assert_eq!(sidebar(vec![titled(Some("by-hand"))], "t1"), " ● by-hand");
    assert_eq!(sidebar(vec![titled(None)], "t1"), " ● reported");
    assert_eq!(sidebar(vec![titled(Some("  "))], "t1"), " ● reported");
}

#[test]
fn a_worker_keeps_its_own_name_whatever_its_label() {
    let mut child = worker(("t2", "task-1"), "t1", Some("working"), "codex", 1);
    child.labels.insert("herdr.title".into(), "by-hand".into());
    let line = sidebar(vec![titled(None), child], "t2");
    assert!(line.ends_with("task-1"), "{line:?}");
}

#[test]
fn the_navigator_reads_the_label_then_the_reported_title() {
    for (label, shown) in [(Some("by-hand"), "by-hand"), (None, "reported")] {
        let endpoints = projected(vec![titled(label)]).endpoints;
        let rows = navigator_rows(
            &endpoints,
            &ClientEndpointId::Local,
            &NavigatorState::default(),
        );
        let pane = rows
            .iter()
            .find(|row| matches!(row.target, NavigatorTarget::Pane { .. }))
            .unwrap();
        assert_eq!(pane.label, shown);
    }
}
