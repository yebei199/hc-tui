use super::fake::{Core, terminal};
use super::*;
use crate::structure::{BESIDE_LABEL, Tree};

const SPACE: &str = "space:4:work";
const ONE: &str = "space:4:work/tab:3:one";
const TWO: &str = "space:4:work/tab:3:two";

fn key(id: &str) -> String {
    crate::project::layout_key(None, id)
}

/// t1 and t2 in tab `one`, t3 in tab `two`.
fn core() -> Core {
    Core::new(vec![
        terminal("t1", "one"),
        terminal("t2", "one"),
        terminal("t3", "two"),
    ])
}

/// The same with t1 and t2 side by side in the stored layout.
fn core_with_a_split() -> Core {
    let core = core();
    core.set_layout(json!({"schema": 1, "tabs": {
        key(ONE): {"root": Tree::split(pane("t1"), pane("t2"), false, 0.3)}
    }}));
    core
}

/// The tree of `core_with_a_split` once t4 opened below t1, which keeps
/// `ratio`.
fn t4_below_t1(ratio: f32) -> Tree {
    Tree::split(
        Tree::split(pane("t1"), pane("t4"), true, ratio),
        pane("t2"),
        false,
        0.3,
    )
}

fn pane(terminal: &str) -> Tree {
    Tree::pane(terminal)
}

fn stored(core: &Core, tab: &str) -> Tree {
    core.layout().tabs[&key(tab)].root.clone().unwrap()
}

#[tokio::test]
async fn show_prints_spaces_tabs_and_a_nested_tree_like_the_sidebar() {
    let mut terms = vec![
        terminal("t1", "one"),
        terminal("t2", "one"),
        terminal("t3", "one"),
        terminal("t4", "0123456789abcdef0123456789abcdef"),
    ];
    // A popup and a worker without a place are no panes; neither is a
    // terminal of another machine, nor one another client just closed.
    let mut popup = terminal("t5", "one");
    popup["labels"]["hc-tui.popup"] = json!("1");
    let mut worker = terminal("t6", "one");
    worker["labels"] = json!({});
    worker["parent"] = json!("t1");
    terms.extend([popup, worker, terminal("host-a/t1", "one")]);
    terms.push(terminal("t7", "one"));
    let core = Core::new(terms);
    let opaque = "space:4:work/tab:32:0123456789abcdef0123456789abcdef";
    let nested = Tree::split(
        pane("t1"),
        Tree::split(pane("t2"), pane("t3"), true, 0.8),
        false,
        0.25,
    );
    core.set_layout(json!({
        "schema": 1,
        "focus": "t2",
        "tabs": {key(ONE): {"root": nested, "focused": "t2", "zoomed": "t2"}},
        "order": {key(SPACE): [opaque, ONE]},
        "active": {key(SPACE): key(ONE)},
        "closed": {"t7": 7},
        "adoptions": {key(SPACE): {"machine": null, "space": "work", "tabs": {},
            "name": "acme shop", "custom_label": true}},
    }));
    assert_eq!(
        core.run(&["show"]).await.unwrap(),
        json!({"focus": "t2", "spaces": [{
            "id": SPACE, "name": "acme shop", "folder": "/home/user",
            "tabs": [
                {"id": opaque, "name": null, "active": false, "zoomed": null,
                 "root": {"terminal": "t4"}},
                {"id": ONE, "name": "one", "active": true, "zoomed": "t2",
                 "root": {"split": "right", "ratio": 0.25,
                    "first": {"terminal": "t1"},
                    "second": {"split": "down", "ratio": 0.8,
                        "first": {"terminal": "t2"}, "second": {"terminal": "t3"}}}},
            ],
        }]})
    );
    assert!(core.called("doc.set").is_empty(), "show writes nothing");
}

#[tokio::test]
async fn show_of_an_empty_core_has_no_focus_and_no_spaces() {
    let shown = Core::default().run(&["show"]).await.unwrap();
    assert_eq!(shown, json!({"focus": null, "spaces": []}));
}

#[tokio::test]
async fn a_split_lands_beside_its_target_and_moves_nobodys_focus() {
    let core = core();
    core.set_layout(json!({"schema": 1, "focus": "t3", "future": [1], "tabs": {
        key(ONE): {"root": Tree::split(pane("t1"), pane("t2"), false, 0.3), "focused": "t2"}
    }}));
    let printed = core
        .run(&[
            "run", "--split", "t1", "down", "--ratio", "0.93", "--title", "status", "--env", "A=b",
            "--", "top", "-d", "1",
        ])
        .await
        .unwrap();
    assert_eq!(
        printed,
        json!({"terminal": "t4", "space": SPACE, "tab": ONE})
    );
    let started = core.called("terminal.run").remove(0);
    assert_eq!(started["argv"], json!(["top", "-d", "1"]));
    assert_eq!(started["cwd"], "/home/user");
    assert_eq!(started["env"], json!({"HERDR_ENV": "1", "A": "b"}));
    for flag in ["keep", "rm", "no_parent", "no_notify"] {
        assert_eq!(started[flag], true, "{flag}");
    }
    assert_eq!(
        started["labels"],
        json!({"herdr.space": "work", "herdr.tab": "one", "herdr.seen": "0",
            "herdr.title": "status", BESIDE_LABEL: "t1 down 0.93"})
    );
    let expected = t4_below_t1(0.93);
    assert_eq!(stored(&core, ONE), expected);
    let document = core.layout();
    assert_eq!(document.focus.as_deref(), Some("t3"));
    assert_eq!(document.tabs[&key(ONE)].focused.as_deref(), Some("t2"));
    assert!(document.active.is_empty());
    assert_eq!(document.extra["future"], json!([1]));
    assert!(
        core.called("doc.set")
            .iter()
            .all(|set| set["name"] == "hc-tui")
    );
    // The label did its work and is off again.
    assert!(
        core.state().terminals[3]["labels"]
            .get(BESIDE_LABEL)
            .is_none()
    );
}

/// The core announces the new terminal before its place is stored. A client
/// that reads it then must already show it in the right place, and an edit
/// that client makes then must neither lose nor duplicate it.
#[tokio::test]
async fn the_new_pane_is_in_place_before_the_document_names_it() {
    let core = core_with_a_split();
    let mut new = terminal("t4", "one");
    new["labels"][BESIDE_LABEL] = json!("t1 down 0.8");
    core.state().terminals.push(new);
    let expected = t4_below_t1(0.8);
    let session = core.open(None).await.ok().unwrap();
    let shown = session.project(None);
    assert_eq!(shown.layouts[ONE].root.as_ref(), Some(&expected));
    // That client's own edit stores the pane where it shows it.
    core.run(&["focus", "t2"]).await.unwrap();
    assert_eq!(stored(&core, ONE), expected);
}

#[tokio::test]
async fn a_pane_adopted_elsewhere_meanwhile_still_ends_beside_its_target() {
    let core = core_with_a_split();
    // A client that does not know the label saves the member it lacks at the
    // default place.
    core.state().after_run = Some(Box::new(|document: &mut Value| {
        let root = Tree::split(
            Tree::split(pane("t1"), pane("t2"), false, 0.3),
            pane("t4"),
            false,
            0.5,
        );
        document["tabs"][key(ONE)]["root"] = json!(root);
    }));
    core.run(&["run", "--split", "t2", "right", "--ratio", "0.6"])
        .await
        .unwrap();
    assert_eq!(
        stored(&core, ONE),
        Tree::split(
            pane("t1"),
            Tree::split(pane("t2"), pane("t4"), false, 0.6),
            false,
            0.3
        )
    );
}

#[tokio::test]
async fn a_concurrent_document_change_is_kept_and_the_program_starts_once() {
    let core = core();
    core.state().before_write = Some(Box::new(|document: &mut Value| {
        document["tabs"][key(TWO)] = json!({"name": "renamed elsewhere"});
        document["focus"] = json!("t3");
    }));
    core.run(&["run", "--split", "t1", "right"]).await.unwrap();
    assert_eq!(core.called("terminal.run").len(), 1);
    let document = core.layout();
    assert_eq!(
        document.tabs[&key(TWO)].name.as_deref(),
        Some("renamed elsewhere")
    );
    assert_eq!(document.focus.as_deref(), Some("t3"));
    assert_eq!(stored(&core, ONE).terminals(), ["t1", "t4", "t2"]);
}

#[tokio::test]
async fn a_new_tab_joins_the_workspace_and_focus_is_asked_for_explicitly() {
    let core = core();
    let printed = core
        .run(&["run", "--tab", "t1", "--name", "logs", "--focus"])
        .await
        .unwrap();
    assert_eq!(printed["terminal"], "t4");
    assert_eq!(printed["space"], SPACE);
    let tab = printed["tab"].as_str().unwrap();
    assert!(tab.starts_with("space:4:work/tab:32:"), "{tab}");
    let document = core.layout();
    assert_eq!(document.tabs[&key(tab)].name.as_deref(), Some("logs"));
    assert_eq!(document.order[&key(SPACE)], [ONE, TWO, tab]);
    assert_eq!(document.focus.as_deref(), Some("t4"));
    let (request, _) = core.state().docs["hc-tui-focus"].clone();
    assert_eq!(request["schema"], 1);
    assert_eq!(request["target"], json!({"terminal": "t4"}));
    assert_eq!(request["id"].as_str().unwrap().len(), 32);
    // What it prints is what `show` lists.
    let shown = core.run(&["show"]).await.unwrap();
    assert_eq!(shown["spaces"][0]["tabs"][2]["id"], printed["tab"]);
    assert_eq!(shown["spaces"][0]["tabs"][2]["active"], true);
}

/// A background job is a worker without a tab: its workspace is the one of
/// the pane that started it.
#[tokio::test]
async fn a_worker_without_a_tab_opens_tabs_in_its_parents_workspace() {
    let mut worker = terminal("t2", "one");
    worker["labels"] = json!({});
    worker["parent"] = json!("t1");
    let core = Core::new(vec![terminal("t1", "one"), worker]);
    let printed = core.run(&["run", "--tab", "t2"]).await.unwrap();
    assert_eq!(printed["space"], SPACE);
    let failure = core.run(&["run", "--split", "t2", "right"]).await;
    assert_eq!(failure.unwrap_err().kind, "not_found");
}

#[tokio::test]
async fn a_new_workspace_keeps_a_given_name_and_follows_its_folder_without_one() {
    let core = core();
    for (line, name) in [
        (
            &[
                "run",
                "--space",
                "--name",
                "Tests",
                "--cwd",
                "/srv/acme-shop",
            ][..],
            "Tests",
        ),
        (
            &["run", "--space", "--cwd", "/srv/acme-shop"][..],
            "acme-shop",
        ),
    ] {
        let printed = core.run(line).await.unwrap();
        let shown = core.run(&["show"]).await.unwrap();
        let space = shown["spaces"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(space["id"], printed["space"]);
        assert_eq!(space["name"], name);
        assert_eq!(space["folder"], "/srv/acme-shop");
        assert_eq!(space["tabs"][0]["id"], printed["tab"]);
        assert_eq!(shown["focus"], Value::Null, "nobody's focus moves");
    }
}

#[tokio::test]
async fn names_are_set_and_the_automatic_ones_come_back() {
    let core = core();
    let names = |shown: &Value| {
        let space = &shown["spaces"][0];
        (space["name"].clone(), space["tabs"][0]["name"].clone())
    };
    let before = names(&core.run(&["show"]).await.unwrap());
    core.run(&["rename", "--tab", "t2", "tests"]).await.unwrap();
    core.run(&["rename", "--space", "t2", "acme shop"])
        .await
        .unwrap();
    assert_eq!(
        names(&core.run(&["show"]).await.unwrap()),
        (json!("acme shop"), json!("tests"))
    );
    for flag in ["--tab", "--space"] {
        core.run(&["rename", flag, "t2", ""]).await.unwrap();
    }
    assert_eq!(names(&core.run(&["show"]).await.unwrap()), before);
    assert!(core.layout().adoptions.is_empty());
}

#[tokio::test]
async fn close_ends_the_terminal_and_takes_it_out_of_its_tab() {
    let core = core();
    core.set_layout(json!({"schema": 1, "tabs": {
        key(ONE): {"root": Tree::split(pane("t1"), pane("t2"), false, 0.3), "focused": "t2"}
    }}));
    core.run(&["close", "t2"]).await.unwrap();
    assert_eq!(core.called("terminal.kill"), [json!({"terminal": "t2"})]);
    let document = core.layout();
    assert_eq!(document.closed["t2"], 2);
    assert_eq!(stored(&core, ONE), pane("t1"));
}

#[tokio::test]
async fn focus_writes_a_fresh_request_each_time() {
    let core = core();
    let mut ids = Vec::new();
    for target in ["t3", "t3"] {
        core.run(&["focus", target]).await.unwrap();
        ids.push(core.state().docs["hc-tui-focus"].0["id"].clone());
    }
    assert_ne!(ids[0], ids[1]);
    // A client started later restores it.
    assert_eq!(core.layout().focus.as_deref(), Some("t3"));
}

#[tokio::test]
async fn a_target_that_is_gone_is_not_found_and_changes_nothing() {
    let core = core();
    for line in [
        &["run", "--split", "t9", "right"][..],
        &["run", "--tab", "t9"],
        &["rename", "--tab", "t9", "x"],
        &["rename", "--space", "t9", "x"],
        &["close", "t9"],
        &["focus", "t9"],
    ] {
        let failure = core.run(line).await.expect_err("t9 does not exist");
        assert_eq!(failure.kind, "not_found", "{line:?}");
        assert_eq!(failure.exit_code(), 1);
    }
    let calls = core.state().calls.clone();
    assert!(
        calls.iter().all(|(method, _)| method == "doc.get"),
        "{calls:?}"
    );
}

/// It was there when the command read the layout and ended before the kill.
#[tokio::test]
async fn a_target_that_ends_meanwhile_is_not_found_too() {
    let core = core();
    let session = core.open(Some("t2")).await.ok().unwrap();
    core.state().terminals.retain(|t| t["address"] != "t2");
    let failure = close(&session, "t2").await.unwrap_err();
    assert_eq!(failure.kind, "not_found");
    assert!(core.called("terminal.kill").is_empty());
}

#[tokio::test]
async fn a_folder_workspace_is_adopted_before_a_tab_joins_it() {
    let mut plain = terminal("t1", "one");
    plain["labels"] = json!({});
    let core = Core::new(vec![plain]);
    let before = core.run(&["show"]).await.unwrap();
    assert!(
        before["spaces"][0]["id"]
            .as_str()
            .unwrap()
            .starts_with("cwd:")
    );
    let printed = core.run(&["run", "--tab", "t1"]).await.unwrap();
    let shown = core.run(&["show"]).await.unwrap();
    let spaces = shown["spaces"].as_array().unwrap();
    assert_eq!(spaces.len(), 1);
    assert_eq!(spaces[0]["id"], printed["space"]);
    assert_eq!(spaces[0]["name"], before["spaces"][0]["name"]);
    assert_eq!(spaces[0]["tabs"][0]["root"], json!({"terminal": "t1"}));
    assert_eq!(spaces[0]["tabs"][1]["root"], json!({"terminal": "t2"}));
}
