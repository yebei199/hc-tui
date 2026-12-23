//! A folder space gets its stable identity when the first tab or split is
//! made in it: every terminal is labelled and the tab ids change. Whatever is
//! open over such a tab stays open.
use super::floats::*;
use super::*;
use crate::project::layout_key;
use hc_proto::terminal::Terminal;
use hc_proto::watch::{DocKey, Document};
use serde_json::json;

const FOLDER: &str = "/home/user/acme-shop";

/// t1 as `hc run` starts it, without a place of its own.
fn unplaced() -> Terminal {
    let mut term = crate::sidebar::fixture::term("t1");
    term.cwd = FOLDER.into();
    term.labels.clear();
    term
}

/// t1 after the adoption labelled it.
fn placed() -> Terminal {
    let mut term = unplaced();
    term.labels.insert("herdr.space".into(), "chosen".into());
    term.labels.insert("herdr.tab".into(), "tab-id".into());
    term
}

fn placed_key() -> String {
    layout_key(None, "space:6:chosen/tab:6:tab-id")
}

/// A client focused on t1 before the adoption, and its tab's key.
fn folder_app() -> (App, String) {
    let mut app = two_spaces();
    publish(&mut app, vec![unplaced()]);
    app.focused = Some("t1".into());
    app.reconcile_published_view();
    let owner = app.focused_owner_key().unwrap();
    assert!(owner.contains("cwd:"), "{owner}");
    (app, owner)
}

fn adopt(app: &mut App, owner: &str) {
    let space = owner.rsplit_once("/tab:").unwrap().0;
    let value = json!({"schema": 1, "adoptions": {space: {"machine": null, "space": "chosen",
        "tabs": {owner: "tab-id"}, "name": "acme-shop", "custom_label": false}}});
    app.view.documents_mut().insert(
        DocKey {
            machine: None,
            name: "hc-tui".into(),
        },
        Arc::new(Document {
            value,
            version: 1,
            read: true,
            ..Default::default()
        }),
    );
}

#[tokio::test]
async fn a_shown_float_stays_with_a_tab_that_gets_a_new_identity() {
    let (mut app, owner) = folder_app();
    spawn_shown(&mut app, "t9", 9);
    publish(&mut app, vec![unplaced(), float_term("t9", &owner, 9)]);
    // The labels arrive before the layout document that explains them.
    publish(&mut app, vec![placed(), float_term("t9", &owner, 9)]);
    let popup = app.popup.as_ref().expect("the float stays open");
    assert_eq!(popup.key.as_ref().unwrap().owner, placed_key());
    // Its label still names the old id: it must not come up a second time.
    publish(&mut app, vec![placed(), float_term("t9", &owner, 9)]);
    assert!(app.popup.is_some());
    assert!(app.floats.is_empty());
}

#[tokio::test]
async fn a_parked_float_follows_a_tab_that_is_not_in_front() {
    let (mut app, owner) = folder_app();
    spawn_shown(&mut app, "t9", 9);
    let float = float_term("t9", &owner, 9);
    let other = base_terms().pop().unwrap();
    publish(&mut app, vec![unplaced(), other.clone(), float.clone()]);
    app.focused = Some("t2".into());
    app.reconcile_published_view();
    publish(&mut app, vec![placed(), other, float]);
    let (key, entry) = app.floats.iter().next().expect("the float is parked");
    assert_eq!(key.owner, placed_key());
    assert!(!entry.kill_sent);
    // Coming back shows it again.
    app.focused = Some("t1".into());
    app.reconcile_published_view();
    assert!(app.popup.as_ref().is_some_and(|p| p.terminal == "t9"));
}

#[tokio::test]
async fn a_one_shot_popup_stays_until_the_user_switches_tabs() {
    let (mut app, _) = folder_app();
    let other = base_terms().pop().unwrap();
    publish(&mut app, vec![unplaced(), other.clone()]);
    app.run_custom_command(&ephemeral("htop"));
    app.on_popup_spawned("t9".into(), 9);
    publish(&mut app, vec![placed(), other]);
    assert!(app.popup.is_some(), "nobody switched tabs");
    app.focused = Some("t2".into());
    app.reconcile_published_view();
    assert!(app.popup.is_none());
}

/// A client started after the adoption knows the float only by its label,
/// and at first not even the document that says what the label means.
#[tokio::test]
async fn a_restarted_client_finds_the_float_of_a_renamed_tab() {
    let (_, owner) = folder_app();
    let mut app = two_spaces();
    app.view
        .documents_mut()
        .insert(shared::key(), Arc::new(Document::default()));
    let terms = vec![placed(), float_term("t9", &owner, 9)];
    publish(&mut app, terms.clone());
    publish(&mut app, terms);
    assert!(app.floats.values().all(|entry| !entry.kill_sent));
    adopt(&mut app, &owner);
    app.reconcile_published_view();
    app.reconcile_published_view();
    let (key, entry) = app.floats.iter().next().expect("the float is adopted");
    assert_eq!(key.owner, placed_key());
    assert!(!entry.kill_sent);
}
