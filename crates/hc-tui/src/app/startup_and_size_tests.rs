//! What a starting client focuses, and how an owned terminal's size follows
//! a layout somebody else changed.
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

/// Reads until the client asks the core for `size`.
async fn asks_for(core: &mut testcore::FakeCore, size: (u16, u16)) {
    let want = [size.0.to_le_bytes(), size.1.to_le_bytes()].concat();
    while read_kind(core, Kind::Resize).await.payload != want {}
}

async fn echo(core: &mut testcore::FakeCore, (cols, rows): (u16, u16)) {
    let payload = [cols.to_le_bytes(), rows.to_le_bytes()].concat();
    core.send_stream(CH, Kind::Resize, &payload).await;
}

/// How the client opens `terminal` next. Nothing is answered: the other
/// attaches may be to terminals that are gone by now.
async fn opens(
    requests: &mut mpsc::Receiver<(testcore::FakeCore, AttachParams)>,
    terminal: &str,
) -> AttachParams {
    loop {
        let request = timeout(testcore::DEADLINE, requests.recv()).await;
        let (_, params) = request.expect("the terminal opens again").unwrap();
        if params.terminal == terminal && !params.observe {
            return params;
        }
    }
}

/// A script splits the watched tab and the new pane later ends by itself. No
/// client of this process made either change, yet its own terminal must fit
/// its pane both times.
#[tokio::test]
async fn an_owned_terminal_follows_a_layout_somebody_else_changed() {
    let (mut app, mut requests) = test_app(vec![make_term("t1", "tab1", 1, 80, 24)]);
    let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
    create_locally(&mut app, "t1");
    let (mut active, _) = serve_until(&mut requests, &app, "t1", false).await;
    first_paint(&mut app, &mut active).await;
    draw_now(&mut app, &mut term);
    let (_lease, _) = serve_until(&mut requests, &app, "t1", false).await;
    drain_events(&mut app).await;
    let whole = app.pane.allocated_size();
    let owned = make_term("t1", "tab1", 1, whole.0, whole.1);
    app.view.inventory_mut().replace(2, vec![owned.clone()]);
    app.reconcile_published_view();
    draw_now(&mut app, &mut term);
    assert!(app.sizing.owns("t1"));

    let tab = app.projection.snapshot.focused_tab_id.clone().unwrap();
    let root = crate::structure::Tree::split(
        crate::structure::Tree::pane("t1"),
        crate::structure::Tree::pane("t2"),
        true,
        0.5,
    );
    app.view
        .inventory_mut()
        .replace(3, vec![owned.clone(), make_term("t2", "tab1", 2, 80, 24)]);
    set_layout_doc(
        &mut app,
        2,
        json!({"schema": 1, "tabs": {crate::project::layout_key(None, &tab): {"root": root}}}),
    );
    app.reconcile_published_view();
    draw_now(&mut app, &mut term);
    let half = app.pane.allocated_size();
    assert!(half.1 < whole.1, "{half:?} {whole:?}");
    asks_for(&mut active, half).await;
    echo(&mut active, half).await;
    while app.pane.notice().is_some() {
        drive_one(&mut app).await;
    }

    let owned = make_term("t1", "tab1", 1, half.0, half.1);
    app.view.inventory_mut().replace(4, vec![owned]);
    app.reconcile_published_view();
    draw_now(&mut app, &mut term);
    assert_eq!(app.pane.allocated_size(), whole);
    asks_for(&mut active, whole).await;
    echo(&mut active, whole).await;
    drain_events(&mut app).await;

    // The same with the focus on the new pane: it is gone, and the terminal
    // under it is still this client's to size.
    let owned = make_term("t1", "tab1", 1, whole.0, whole.1);
    app.view
        .inventory_mut()
        .replace(5, vec![owned.clone(), make_term("t3", "tab3", 3, 80, 24)]);
    app.reconcile_published_view();
    draw_now(&mut app, &mut term);
    app.focus_pane("t3".into());
    app.reconcile_published_view();
    draw_now(&mut app, &mut term);
    app.view.inventory_mut().replace(6, vec![owned]);
    app.reconcile_published_view();
    assert_eq!(app.focused.as_deref(), Some("t1"));
    let params = opens(&mut requests, "t1").await;
    assert!(!params.resumed, "a returning focus keeps the size");
}
