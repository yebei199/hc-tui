//! Leaving a pane while one of its presses still waits for a release. The
//! old wire stays open to deliver that release, but the screen, and with it
//! the pictures the program sent only once, belongs to the pane on screen.
//! Text committed by an input method never gets a release at all, so it must
//! not count as a held key.

use super::pane_cache::{drive_until, next_attach, serve, visit, with_openers};
use super::*;
use crate::testcore;
use hc_proto::frame::Kind;

/// All kitty key flags, a 2x2 RGBA image over 4x2 cells, then text.
const PICTURE: &[u8] = b"\x1b[?9001l\x1b[=31u\
\x1b_Ga=T,f=32,s=2,v=2,i=7,c=4,r=2,q=2;/wAA/wD/AP8AAP///////w==\x1b\\\r\ncaption";
/// The screen-only replay the core sends for a warm attach: no pixels.
const WARM: &[u8] = b"\x18\x1b[!p\x1b[H\x1b[2J\r\ncaption\x1b[?9001l";

fn holds_picture(app: &App, id: &str) -> bool {
    app.displayed_pane(id)
        .and_then(|pane| pane.vt_ref())
        .is_some_and(|vt| vt.kitty_image_info(7).is_some())
}

/// `key` typed on a host that sends plain text for it.
fn typed(key: char) -> input::TerminalKey {
    input::TerminalKey::new(hc_vt::KeyInput {
        key: hc_vt::Key::Char(key),
        mods: hc_vt::Mods::default(),
        action: hc_vt::Action::Press,
    })
    .with_text_commit()
    .with_vt_bytes(key.to_string().into_bytes())
}

/// A key report as the host's bytes decode to it.
fn reported(sequence: &str) -> input::TerminalKey {
    crate::raw_events::parse_terminal_key_sequence(sequence)
        .unwrap()
        .with_vt_bytes(sequence.as_bytes().to_vec())
}

/// t1 shows the picture and has the focus; `press` went into it.
async fn picture_with_press(
    press: input::TerminalKey,
) -> (
    App,
    mpsc::Receiver<(testcore::FakeCore, hc_proto::terminal::AttachParams)>,
    testcore::FakeCore,
) {
    let mut app = app_with(&["t1", "t2"]);
    app.host_kitty_graphics = Some(true);
    app.shell.kitty_graphics = true;
    app.host_reports_key_releases = true;
    let mut requests = with_openers(&mut app);
    app.pane.set_kitty_graphics(true);
    visit(&mut app, "t1");
    let (core, params) = next_attach(&mut app, &mut requests).await;
    let mut core = serve(core, &params, 1).await;
    core.send_stream(1, Kind::Data, PICTURE).await;
    drive_until(&mut app, |app| holds_picture(app, "t1")).await;
    app.on_key(press, 80);
    (app, requests, core)
}

fn release_x(app: &mut App) {
    let release = input::TerminalKey::new(hc_vt::KeyInput {
        key: hc_vt::Key::Char('x'),
        mods: hc_vt::Mods::default(),
        action: hc_vt::Action::Release,
    });
    app.on_key(release, 80);
}

async fn a_picture_survives_leaving_after(press: input::TerminalKey) {
    let (mut app, mut requests, _original) = picture_with_press(press).await;
    visit(&mut app, "t2");
    assert!(holds_picture(&app, "t1"), "handed over with the screen");

    // Its new wire repaints the text only, and the picture stays.
    let mut observer = loop {
        let (core, params) = next_attach(&mut app, &mut requests).await;
        if params.terminal == "t1" {
            assert_eq!(params.history, 0, "the screen is continued");
            break serve(core, &params, 2).await;
        }
    };
    observer.send_stream(2, Kind::Data, WARM).await;
    drive_until(&mut app, |app| app.observers["t1"].has_fresh_paint()).await;
    assert!(holds_picture(&app, "t1"), "kept through the repaint");
}

#[tokio::test]
async fn a_picture_survives_leaving_a_pane_with_a_key_held_down() {
    a_picture_survives_leaving_after(typed('x')).await;
}

#[tokio::test]
async fn a_picture_survives_leaving_a_pane_after_input_method_text() {
    a_picture_survives_leaving_after(typed('你')).await;
}

#[tokio::test]
async fn a_picture_survives_coming_back_before_the_key_is_let_go() {
    let (mut app, mut requests, _original) = picture_with_press(typed('x')).await;
    let wire = app.pane.generation();
    visit(&mut app, "t2");
    visit(&mut app, "t1");
    assert!(app.pane.parked_has(wire), "the press still owes a release");
    // The old wire closes while t1 waits for its screen: its twin is not it.
    release_x(&mut app);
    assert!(!app.pane.parked_has(wire));

    let mut unserved = Vec::new();
    let mut active = loop {
        let (core, params) = next_attach(&mut app, &mut requests).await;
        if params.terminal == "t1" && !params.observe {
            assert_eq!(params.history, 0, "the screen is continued");
            break serve(core, &params, 3).await;
        }
        unserved.push(core);
    };
    active.send_stream(3, Kind::Data, WARM).await;
    drive_until(&mut app, |app| app.pane.has_fresh_paint()).await;
    assert!(holds_picture(&app, "t1"));
}

#[tokio::test]
async fn the_release_owed_to_the_left_pane_still_uses_its_keyboard_mode() {
    let (mut app, _requests, mut original) = picture_with_press(typed('x')).await;
    let wire = app.pane.generation();
    visit(&mut app, "t2");
    assert!(app.pane.parked_has(wire), "the press still owes a release");
    release_x(&mut app);
    let release = tokio::time::timeout(testcore::DEADLINE, async {
        loop {
            let frame = original.read_stream(1).await;
            // The press itself, `CSI 120 ; ; 120 u`, comes first.
            if frame.kind == Kind::Data && frame.payload.ends_with(b":3u") {
                return frame.payload;
            }
        }
    })
    .await
    .expect("the release reaches the wire that took the press");
    assert_eq!(release, b"\x1b[120;1:3u");
}

/// What the program got from the wire until it closed.
async fn data_until_close(core: &mut testcore::FakeCore) -> Vec<u8> {
    let mut data = Vec::new();
    tokio::time::timeout(testcore::DEADLINE, async {
        loop {
            let frame = core.read_stream(1).await;
            match frame.kind {
                Kind::Data => data.extend_from_slice(&frame.payload),
                Kind::Close => break,
                _ => {}
            }
        }
    })
    .await
    .expect("the old wire closes");
    data
}

#[tokio::test]
async fn input_method_text_leaves_no_key_held() {
    for (text, delivered) in [
        (typed('你'), "\x1b[20320;;20320u"),
        // Key code 0: what kitty sends for it while reporting all keys.
        (reported("\x1b[0;;20320:22909u"), "你好"),
        (reported("\x1b[0;;97u"), "a"),
    ] {
        let (mut app, _requests, mut original) = picture_with_press(text).await;
        assert_eq!(app.pane_leases.len(), 0, "{delivered:?} is no key");
        let wire = app.pane.generation();
        visit(&mut app, "t2");
        assert!(!app.pane.parked_has(wire), "nothing is owed");
        assert_eq!(
            String::from_utf8(data_until_close(&mut original).await).unwrap(),
            delivered,
            "delivered once, with no invented release"
        );
    }
}

#[tokio::test]
async fn a_narrow_letter_outside_ascii_still_owes_its_release() {
    let (mut app, _requests, _original) = picture_with_press(typed('é')).await;
    let wire = app.pane.generation();
    visit(&mut app, "t2");
    assert!(app.pane.parked_has(wire));
}

#[test]
fn chords_near_key_code_zero_are_keys() {
    // Ctrl+Space as a control byte and as a report, Ctrl+@, and a NUL in the
    // `modifyOtherKeys` form: none carries text.
    for sequence in ["\0", "\x1b[32;5u", "\x1b[64;5u", "\x1b[27;5;0~"] {
        assert!(!reported(sequence).is_input_method_text(), "{sequence:?}");
    }
}
