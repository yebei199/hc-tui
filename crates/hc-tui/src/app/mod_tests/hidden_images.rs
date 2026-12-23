//! The client-wide limit over the images of hidden panes: the pane hidden
//! longest gives up its images first, a pane on screen never does.

use super::observer_policy_tests::{accept_attaches, drive_until_fresh_paint, serve_observer};
use super::*;
use crate::testcore;
use hc_proto::frame::Kind;

/// Decoded size of the image every pane here stores.
const IMAGE_BYTES: u64 = 16;
/// A 2x2 RGBA image shown over 4x2 cells, then a line of text.
const IMAGE_AND_TEXT: &[u8] =
    b"\x1b_Ga=T,f=32,s=2,v=2,i=7,c=4,r=2,q=2;/wAA/wD/AP8AAP///////w==\x1b\\\r\nkept text";

fn image_vt() -> hc_vt::Vt {
    let mut vt = hc_vt::Vt::new(60, 10, 1 << 16);
    vt.enable_kitty_graphics().unwrap();
    vt.feed(IMAGE_AND_TEXT);
    vt
}

/// Focuses `id` the way the loop does after an input turn.
fn visit(app: &mut App, id: &str) {
    app.focused = Some(id.into());
    app.refresh_projection();
    app.sync_target();
    app.sync_observers();
}

/// One tab per pane, hidden panes limited to `images` images together.
fn app_limited_to(ids: &[&str], images: u64) -> App {
    let mut app = app_with(ids);
    app.open_attach = Arc::new(|_| Box::pin(std::future::pending()));
    app.pane = pane::Pane::new(app.pane_tx.clone(), app.open_attach.clone());
    app.host_kitty_graphics = Some(true);
    app.shell.kitty_graphics = true;
    app.hidden_image_limit = images * IMAGE_BYTES;
    app
}

/// Visits every pane once, in order; each draws its image while on screen.
fn walk(app: &mut App, ids: &[&str]) {
    for id in ids {
        visit(app, id);
        app.pane.install_vt(image_vt());
    }
}

fn holds_image(app: &App, id: &str) -> bool {
    let vt = app.displayed_pane(id).and_then(|pane| pane.vt_ref());
    vt.expect("the pane keeps its screen")
        .kitty_image_info(7)
        .is_some()
}

#[tokio::test]
async fn the_pane_hidden_longest_loses_its_images_first() {
    let ids = ["t1", "t2", "t3", "t4"];
    let mut app = app_limited_to(&ids, 2);
    walk(&mut app, &ids);
    assert_eq!(
        ids.map(|id| holds_image(&app, id)),
        [false, true, true, true]
    );
    // Only the images went.
    let vt = app.observers.get_mut("t1").unwrap().vt().unwrap();
    let frame = vt.frame(0).unwrap();
    let text: String = frame
        .rows
        .iter()
        .flat_map(|row| &row.cells)
        .map(|cell| cell.text.as_str())
        .collect();
    assert!(text.contains("kept"), "{text:?}");

    // Looking at t2 again makes t3 the one hidden longest.
    visit(&mut app, "t2");
    visit(&mut app, "t1");
    assert_eq!(
        ids.map(|id| holds_image(&app, id)),
        [false, true, false, true]
    );
}

#[tokio::test]
async fn nothing_is_dropped_while_hidden_panes_fit_the_limit() {
    let ids = ["t1", "t2", "t3"];
    let mut app = app_limited_to(&ids, 2);
    walk(&mut app, &ids);
    assert_eq!(ids.map(|id| holds_image(&app, id)), [true; 3]);
}

#[tokio::test]
async fn a_pane_on_screen_keeps_its_images_whatever_the_limit() {
    let ids = ["t1", "t2"];
    let mut app = app_limited_to(&ids, 0);
    walk(&mut app, &ids);
    assert_eq!(ids.map(|id| holds_image(&app, id)), [false, true]);
}

#[tokio::test]
async fn a_pane_shown_again_after_losing_its_images_takes_new_ones() {
    let ids = ["t1", "t2"];
    let mut app = app_limited_to(&ids, 0);
    walk(&mut app, &ids);
    visit(&mut app, "t1");
    assert!(!holds_image(&app, "t1"));
    let pane = app.displayed_pane_mut("t1").unwrap();
    pane.vt().unwrap().feed(IMAGE_AND_TEXT);
    app.trim_hidden_images();
    assert!(holds_image(&app, "t1"));
}

#[tokio::test]
async fn an_image_arriving_in_a_hidden_pane_makes_room_for_itself() {
    // t1 and t2 are hidden, t3 is on screen; one hidden image fits.
    let mut app = app_limited_to(&["t1", "t2", "t3"], 1);
    let mut requests = accept_attaches(&mut app, 8);
    let mut cores = Vec::new();
    for (channel, id) in [(7, "t1"), (8, "t2")] {
        app.focused = Some(id.into());
        app.refresh_projection();
        app.sync_observers();
        let (mut core, _) = serve_observer(&mut requests, id, channel).await;
        core.send_stream(channel, Kind::Data, b"\x1b[?9001lready")
            .await;
        drive_until_fresh_paint(&mut app, id).await;
        cores.push((core, channel, id));
    }
    app.focused = Some("t3".into());
    app.refresh_projection();
    app.sync_observers();

    for (core, channel, id) in &mut cores {
        core.send_stream(*channel, Kind::Data, IMAGE_AND_TEXT).await;
        tokio::time::timeout(testcore::DEADLINE, async {
            while !holds_image(&app, id) {
                let event = app.pane_rx.recv().await.expect("pane event channel");
                app.pane_event(event, Instant::now());
            }
        })
        .await
        .expect("the hidden pane never stored its image");
    }
    assert!(!holds_image(&app, "t1"), "hidden before t2");
    assert!(holds_image(&app, "t2"));
}
