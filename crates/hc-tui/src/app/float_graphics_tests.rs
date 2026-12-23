//! Images the program in a popup or persistent float draws: placed inside its
//! content area above the panes, cropped by what is painted over it, and gone
//! from the host when it hides.

use super::graphics::{PIXELS_B64, apc, frame, term};
use super::kitty_occlusion::placed_cells;
use super::shift_bypass::routing_app_with;
use super::*;
use crate::app::{float, pane, popup};
use crate::selection::Selection;

/// 2x2 transparent pixels: another picture than `PIXELS_B64`.
const OTHER_PIXELS_B64: &str = "AAAAAAAAAAAAAAAAAAAAAA==";

/// A VT whose program drew `pixels` over `cols`x`rows` cells at its corner.
fn image_vt(pixels: &str, cols: u16, rows: u16) -> hc_vt::Vt {
    let mut vt = hc_vt::Vt::new(80, 24, 1 << 16);
    vt.enable_kitty_graphics().unwrap();
    vt.set_cell_px(10, 20);
    let control = format!("a=T,f=32,s=2,v=2,i=7,c={cols},r={rows},q=2");
    vt.feed(&apc(&control, pixels));
    vt
}

fn app_over(pane_vt: &dyn Fn() -> hc_vt::Vt) -> App {
    let (mut app, _) = routing_app_with(&["t1"], pane_vt, |shell| shell.kitty_graphics = true);
    app.host_kitty_graphics = Some(true);
    app
}

fn text_vt() -> hc_vt::Vt {
    hc_vt::Vt::new(80, 24, 0)
}

/// Shows `vt` as terminal `t9` in a half-size float or one-shot popup.
fn open(app: &mut App, persistent: bool, vt: hc_vt::Vt) {
    let mut pane = app.new_image_pane();
    pane.want(Some(pane::Spec {
        terminal: "t9".into(),
        role: pane::Role::Active,
    }));
    pane.install_vt(vt);
    let key = persistent.then(|| float::FloatKey {
        owner: app.focused_owner_key().expect("a focused tab"),
        command: "alt+f".into(),
    });
    let owner_tab = app.projection.snapshot.focused_tab_id.clone();
    app.popup = Some(popup::PopupState {
        pane,
        terminal: "t9".into(),
        width: None,
        height: None,
        owner_tab: owner_tab.filter(|_| !persistent),
        persistent,
        key,
        created_ms: 9,
        seen: false,
        worker: None,
    });
}

/// The start of the command that places host image `id` over `cols`x`rows`
/// cells at the popup's top-left content cell.
fn placed_at_content(app: &App, id: u32, cols: u16, rows: u16) -> String {
    let content = app.hit_map.popup.as_ref().unwrap().inner_rect;
    format!(
        "\x1b[{};{}H\x1b_Ga=p,i={id},p=1,c={cols},r={rows},",
        content.y + 1,
        content.x + 1
    )
}

#[tokio::test]
async fn a_popup_and_a_float_show_their_programs_image_until_they_close() {
    for persistent in [false, true] {
        let mut app = app_over(&text_vt);
        let mut term = term();
        open(&mut app, persistent, image_vt(PIXELS_B64, 4, 2));
        let out = frame(&mut app, &mut term);
        assert!(out.contains("a=t,t=d,f=32,s=2,v=2,i=10000,"), "{out:?}");
        assert!(
            out.contains(&placed_at_content(&app, 10_000, 4, 2)),
            "persistent {persistent}: {out:?}"
        );
        assert_eq!(frame(&mut app, &mut term), "", "nothing changed");

        app.popup = None;
        assert_eq!(
            frame(&mut app, &mut term),
            "\x1b_Ga=d,d=i,i=10000,p=1,q=2;\x1b\\"
        );
    }
}

#[tokio::test]
async fn a_float_image_is_clipped_to_the_floats_content_area() {
    let mut app = app_over(&text_vt);
    let mut term = term();
    // The image is larger both ways than the half-size float.
    open(&mut app, true, image_vt(PIXELS_B64, 70, 20));
    let out = frame(&mut app, &mut term);
    let content = app.hit_map.popup.as_ref().unwrap().inner_rect;
    assert!(content.width < 70 && content.height < 20);
    assert!(
        out.contains(&placed_at_content(
            &app,
            10_000,
            content.width,
            content.height
        )),
        "{out:?}"
    );
    assert_eq!(out.matches("a=p,").count(), 1, "{out:?}");
}

#[tokio::test]
async fn a_float_image_shows_over_the_pane_image_it_crops() {
    let mut app = app_over(&|| image_vt(OTHER_PIXELS_B64, 70, 20));
    let mut term = term();
    let alone = frame(&mut app, &mut term);
    assert!(alone.contains("a=p,i=10000,"), "{alone:?}");

    open(&mut app, true, image_vt(PIXELS_B64, 4, 2));
    let out = frame(&mut app, &mut term);
    assert!(
        out.contains(&placed_at_content(&app, 10_001, 4, 2)),
        "the float's image is whole: {out:?}"
    );
    assert!(
        out.matches("a=p,i=10000,").count() > 1,
        "the pane's image splits around the float: {out:?}"
    );
    assert!(placed_cells(&out) - 4 * 2 < placed_cells(&alone), "{out:?}");
}

#[tokio::test]
async fn a_selection_in_a_float_crops_its_image() {
    let mut app = app_over(&text_vt);
    let mut term = term();
    open(&mut app, true, image_vt(PIXELS_B64, 8, 2));
    assert_eq!(placed_cells(&frame(&mut app, &mut term)), 16);

    // Three selected cells on the image's first row.
    app.selection = Some(Selection::absolute_range("t9".into(), (0, 2), (0, 4)));
    let out = frame(&mut app, &mut term);
    assert!(!out.contains("a=t,"), "no second upload: {out:?}");
    assert_eq!(placed_cells(&out), 13, "{out:?}");
}

#[tokio::test]
async fn hiding_a_float_deletes_its_image_and_showing_it_again_allows_new_ones() {
    let mut app = app_over(&text_vt);
    let mut term = term();
    open(&mut app, true, image_vt(PIXELS_B64, 4, 2));
    frame(&mut app, &mut term);

    app.demote_float(true);
    // The parked size lease keeps no pixels.
    let lease = &app.size_leases["t9"];
    assert!(!lease.kitty_graphics_enabled());
    assert!(
        lease
            .vt_ref()
            .is_none_or(|vt| vt.kitty_image_info(7).is_none())
    );
    assert_eq!(
        frame(&mut app, &mut term),
        "\x1b_Ga=d,d=i,i=10000,p=1,q=2;\x1b\\"
    );

    app.sync_float_focus();
    let shown = app.popup.as_ref().expect("the float is back");
    assert!(shown.pane.kitty_graphics_enabled());
}
