//! Commands that run all day: programs that end by themselves, and many
//! commands at the same moment.
use super::fake::{Core, terminal};
use super::*;
use crate::structure::{BESIDE_LABEL, Tree};
use std::collections::BTreeSet;

const TAB: &str = "0:/space:4:work/tab:3:one";

/// The program of `address` ends by itself; the core removes the terminal.
fn ends(core: &Core, address: &str) {
    let mut state = core.state();
    state.terminals.retain(|t| t["address"] != address);
}

fn address(printed: &Value) -> &str {
    printed["terminal"].as_str().unwrap()
}

#[tokio::test]
async fn a_status_strip_can_come_and_go_any_number_of_times() {
    let core = Core::new(vec![terminal("t1", "one")]);
    for _ in 0..70 {
        let printed = core.run(&["run", "--split", "t1", "down", "--ratio", "0.9"]);
        ends(&core, address(&printed.await.unwrap()));
    }
    let last = core.run(&["run", "--split", "t1", "down", "--ratio", "0.9"]);
    let last = last.await.unwrap();
    assert_eq!(
        core.layout().tabs[TAB].root,
        Some(Tree::split(
            Tree::pane("t1"),
            Tree::pane(address(&last)),
            true,
            0.9
        ))
    );
}

#[tokio::test]
async fn scheduled_tabs_and_workspaces_leave_nothing_behind() {
    let core = Core::new(vec![terminal("t1", "one")]);
    core.run(&["rename", "--tab", "t1", "main"]).await.unwrap();
    for _ in 0..3 {
        for place in [
            &["run", "--space", "--name", "nightly"][..],
            &["run", "--tab", "t1"],
        ] {
            let printed = core.run(place).await.unwrap();
            ends(&core, address(&printed));
        }
    }
    core.run(&["rename", "--tab", "t1", "main"]).await.unwrap();
    let document = core.layout();
    assert_eq!(document.tabs.keys().collect::<Vec<_>>(), [TAB]);
    assert_eq!(document.tabs[TAB].name.as_deref(), Some("main"));
    assert_eq!(
        document.order["0:/space:4:work"],
        ["space:4:work/tab:3:one"]
    );
    assert_eq!(document.order.len(), 1);
    assert!(document.adoptions.is_empty());
    assert!(document.active.is_empty());
}

/// The stored tree still names a pane that ended, so it is not the tree the
/// client shows. The client's edit must keep the label's place all the same.
#[tokio::test]
async fn a_dead_pane_in_the_tree_does_not_undo_a_labelled_place() {
    let core = Core::new(vec![terminal("t1", "one"), terminal("t2", "one")]);
    let stored = Tree::split(
        Tree::split(Tree::pane("t1"), Tree::pane("t2"), false, 0.3),
        Tree::pane("t3"),
        true,
        0.5,
    );
    core.set_layout(json!({"schema": 1, "tabs": {TAB: {"root": stored}}}));
    let mut new = terminal("t4", "one");
    new["labels"][BESIDE_LABEL] = json!("t1 down 0.8");
    core.state().terminals.push(new);
    core.run(&["focus", "t2"]).await.unwrap();
    assert_eq!(
        core.layout().tabs[TAB].root,
        Some(Tree::split(
            Tree::split(Tree::pane("t1"), Tree::pane("t4"), true, 0.8),
            Tree::pane("t2"),
            false,
            0.3
        ))
    );
}

#[tokio::test]
async fn forty_commands_at_once_all_get_their_tab() {
    let core = Core::new(vec![terminal("t1", "one")]);
    let mut commands = tokio::task::JoinSet::new();
    for _ in 0..40 {
        let core = core.clone();
        commands.spawn(async move { core.run(&["run", "--tab", "t1", "--focus"]).await });
    }
    let printed = commands.join_all().await;
    let started = printed
        .iter()
        .map(|printed| address(printed.as_ref().unwrap()).to_owned())
        .collect::<BTreeSet<_>>();
    assert_eq!(started.len(), 40);
    let placed = core
        .layout()
        .tabs
        .values()
        .flat_map(|tab| tab.root.as_ref().unwrap().terminals())
        .collect::<BTreeSet<_>>();
    assert_eq!(placed, started);
}

#[tokio::test(start_paused = true)]
async fn a_program_without_a_saved_place_is_named_in_the_error() {
    let core = Core::new(vec![terminal("t1", "one")]);
    core.state().always_conflicts = true;
    let failure = core.run(&["run", "--tab", "t1"]).await.unwrap_err();
    assert_eq!(core.called("terminal.run").len(), 1);
    assert_eq!(failure.kind, "failed");
    let printed: Value = serde_json::from_str(&failure.to_json()).unwrap();
    assert_eq!(printed["error"]["terminal"], "t2");
    // Nothing started: nothing to name.
    let failure = core.run(&["run", "--tab", "t9"]).await.unwrap_err();
    let printed: Value = serde_json::from_str(&failure.to_json()).unwrap();
    assert!(printed["error"].get("terminal").is_none());
}
