//! `layout show`: the workspaces, tabs and splits a running client shows for
//! the core's own machine.
use super::session::Session;
use crate::app::branch_probe::overlay_answers;
use crate::app::branch_probe_wire::{Ran, checkout};
use crate::chrome::snapshot::{ClientShellSnapshot, ClientShellTab, ClientShellWorkspace};
use crate::project::Projection;
use crate::structure::{TabLayout, Tree};
use crate::workspace_branch;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::Duration;
use tokio::task::JoinSet;

/// How long asking git may take before linked worktrees are listed where
/// their first terminal puts them.
const PROBE: Duration = Duration::from_secs(2);
/// Folders asked about at once.
const PROBES: usize = 16;

pub(super) async fn show(session: &Session) -> Value {
    let Projection {
        mut snapshot,
        layouts,
        ..
    } = session.project(None);
    group_worktrees(session, &mut snapshot).await;
    let focus = crate::project::layout_document(&session.view)
        .unwrap_or_default()
        .focus
        .filter(|id| snapshot.panes.iter().any(|pane| pane.pane_id == *id));
    let spaces = crate::chrome::sidebar_render::workspace_entries(&snapshot, &HashSet::new())
        .iter()
        .map(|entry| space(&snapshot, &snapshot.workspaces[entry.index], &layouts))
        .collect::<Vec<_>>();
    json!({"focus": focus, "spaces": spaces})
}

/// The sidebar lists a linked worktree under its repository. A core without
/// repository facts leaves finding that out to the client, which asks git
/// through the core, as here. Without an answer the order stays ungrouped,
/// as it does there.
async fn group_worktrees(session: &Session, snapshot: &mut ClientShellSnapshot) {
    if !workspace_branch::enabled(&session.view.features) || snapshot.workspaces.len() < 2 {
        return;
    }
    let home = session
        .settings
        .local
        .as_ref()
        .and_then(|local| local.home.as_deref());
    // One terminal answers for its workspace: the first one asked about.
    let mut asks = BTreeMap::<String, String>::new();
    for workspace in &snapshot.workspaces {
        let ask = snapshot
            .panes
            .iter()
            .filter(|pane| pane.workspace_id == workspace.workspace_id)
            .find_map(|pane| {
                let term = session.view.inventory.get(&pane.pane_id)?;
                let folder = workspace_branch::folder(term)
                    .filter(|_| workspace_branch::eligible(term))
                    .filter(|cwd| !home.is_some_and(|home| workspace_branch::at_home(cwd, home)))?;
                Some((pane.pane_id.clone(), folder.to_owned()))
            });
        asks.extend(ask);
    }
    let mut folders = asks.values().cloned().collect::<BTreeSet<_>>().into_iter();
    let mut running = JoinSet::new();
    let mut found = HashMap::new();
    let deadline = tokio::time::Instant::now() + PROBE;
    loop {
        while running.len() < PROBES
            && let Some(folder) = folders.next()
        {
            let client = session.client.clone();
            running.spawn(async move {
                let ran = checkout(&client, &None, &folder).await;
                (folder, ran)
            });
        }
        match tokio::time::timeout_at(deadline, running.join_next()).await {
            Ok(Some(Ok((folder, Ran::Answered(answer))))) => {
                found.insert(folder, answer);
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => break,
        }
    }
    let answers = asks
        .into_iter()
        .filter_map(|(terminal, folder)| Some((terminal, found.get(&folder)?.clone())))
        .collect::<HashMap<_, _>>();
    overlay_answers(&session.view, ("", snapshot), None, &answers);
}

fn space(
    snapshot: &ClientShellSnapshot,
    workspace: &ClientShellWorkspace,
    layouts: &BTreeMap<String, TabLayout>,
) -> Value {
    let tabs = snapshot
        .tabs
        .iter()
        .filter(|tab| tab.workspace_id == workspace.workspace_id)
        .filter_map(|tab| Some(tab_value(tab, workspace, layouts.get(&tab.tab_id)?)))
        .collect::<Vec<_>>();
    json!({
        "id": workspace.workspace_id,
        "name": workspace.label,
        "folder": workspace.new_workspace_cwd,
        "tabs": tabs,
    })
}

fn tab_value(tab: &ClientShellTab, workspace: &ClientShellWorkspace, layout: &TabLayout) -> Value {
    json!({
        "id": tab.tab_id,
        "name": tab.custom_label.then_some(&tab.label),
        "active": tab.tab_id == workspace.active_tab_id,
        "zoomed": layout.zoomed,
        "root": layout.root.as_ref().map(tree),
    })
}

fn tree(root: &Tree) -> Value {
    match root {
        Tree::Pane { terminal } => json!({ "terminal": terminal }),
        Tree::Split {
            vertical,
            ratio,
            first,
            second,
        } => json!({
            "split": if *vertical { "down" } else { "right" },
            "ratio": decimal(*ratio),
            "first": tree(first),
            "second": tree(second),
        }),
    }
}

/// The stored ratio is single precision; `0.8` must not print as
/// `0.800000011920929`.
fn decimal(ratio: f32) -> f64 {
    (f64::from(ratio) * 1e6).round() / 1e6
}
