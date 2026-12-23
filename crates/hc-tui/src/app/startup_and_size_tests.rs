//! What a starting client focuses.
use super::*;

/// What the watcher publishes with the first terminal list: the document is
/// known to exist and its first read still runs.
fn await_layout_doc(app: &mut App) {
    app.view.documents_mut().insert(
        DocKey {
            machine: None,
            name: "hc-tui".into(),
        },
        Arc::new(Document {
            fetching: true,
            ..Default::default()
        }),
    );
}

fn two_tabs() -> Vec<hc_proto::terminal::Terminal> {
    vec![
        make_term("t1", "tab1", 1, 150, 45),
        make_term("t2", "tab2", 2, 150, 45),
    ]
}

#[tokio::test]
async fn a_client_whose_terminals_arrive_first_still_opens_on_the_shared_focus() {
    let (mut app, mut requests) = test_app(two_tabs());
    let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
    await_layout_doc(&mut app);
    app.reconcile_published_view();
    draw_now(&mut app, &mut term);
    assert_eq!(app.focused, None, "the shared focus is not known yet");
    set_layout_doc(&mut app, 3, json!({"schema": 1, "focus": "t2"}));
    app.reconcile_published_view();
    assert_eq!(app.focused.as_deref(), Some("t2"));
    let (_core, params) = serve_next(&mut requests, &app).await;
    assert_eq!(params.terminal, "t2", "t1 is never opened on the way");
    assert!(params.resumed, "restoring a focus claims no size");
    // Once: a later change of the shared focus moves nobody.
    set_layout_doc(&mut app, 4, json!({"schema": 1, "focus": "t1"}));
    app.reconcile_published_view();
    assert_eq!(app.focused.as_deref(), Some("t2"));
}

#[tokio::test]
async fn a_user_who_moved_first_keeps_their_own_focus() {
    let (mut app, _requests) = test_app(two_tabs());
    await_layout_doc(&mut app);
    app.reconcile_published_view();
    app.focus_pane("t1".into());
    set_layout_doc(&mut app, 3, json!({"schema": 1, "focus": "t2"}));
    app.reconcile_published_view();
    assert_eq!(app.focused.as_deref(), Some("t1"));
}

/// The document takes longer than the first frame can wait for it.
#[tokio::test]
async fn a_late_shared_focus_replaces_the_first_pane_unless_the_user_acted() {
    for acted in [false, true] {
        let (mut app, _requests) = test_app(two_tabs());
        await_layout_doc(&mut app);
        app.reconcile_published_view();
        let due = app.shared_focus_deadline().expect("the wait has an end");
        assert!(app.wake_deadline().is_some_and(|wake| wake <= due));
        app.expire_shared_focus(due);
        assert_eq!(app.focused.as_deref(), Some("t1"));
        assert_eq!(app.shared_focus_deadline(), None);
        // A window the pointer only crosses is not a decision.
        app.on_input(UiEvent::Focus(true), 120);
        if acted {
            app.on_input(UiEvent::Key(char_key('x')), 120);
        }
        set_layout_doc(&mut app, 3, json!({"schema": 1, "focus": "t2"}));
        app.reconcile_published_view();
        let expected = if acted { "t1" } else { "t2" };
        assert_eq!(app.focused.as_deref(), Some(expected));
    }
}

#[tokio::test]
async fn without_a_usable_layout_document_the_first_pane_opens() {
    for lost in [true, false] {
        let (mut app, _requests) = test_app(two_tabs());
        await_layout_doc(&mut app);
        if lost {
            app.view.rpc = hc_proto::watch::Link::Offline {
                attempt: 1,
                error: "connection lost".into(),
            };
        } else {
            let document = Document {
                error: Some("timed out".into()),
                ..Default::default()
            };
            app.view
                .documents_mut()
                .insert(shared::key(), Arc::new(document));
        }
        app.reconcile_published_view();
        assert_eq!(app.focused.as_deref(), Some("t1"), "rpc lost: {lost}");
        // Reading it works later on: the user has not acted yet.
        app.view.rpc = hc_proto::watch::Link::Online;
        set_layout_doc(&mut app, 3, json!({"schema": 1, "focus": "t2"}));
        app.reconcile_published_view();
        assert_eq!(app.focused.as_deref(), Some("t2"));
        // From then on a failed read changes nothing.
        let mut failed = (*app.view.documents[&shared::key()]).clone();
        failed.error = Some("timed out".into());
        app.view
            .documents_mut()
            .insert(shared::key(), Arc::new(failed));
        app.reconcile_published_view();
        set_layout_doc(&mut app, 4, json!({"schema": 1, "focus": "t1"}));
        app.reconcile_published_view();
        assert_eq!(app.focused.as_deref(), Some("t2"));
    }
}
