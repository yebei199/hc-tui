//! Kitty graphics as the pane's VT stores them: what a program draws
//! becomes placements and pixels the client can re-emit to the host.

use hc_vt::{KittyFormat, Vt};

/// 2x2 RGBA pixels: red, green, blue, white (opaque). Base64 computed
/// outside the code under test.
const RGBA_2X2: [u8; 16] = [
    255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
];
const RGBA_2X2_B64: &str = "/wAA/wD/AP8AAP///////w==";

fn graphics_vt() -> Vt {
    let mut vt = Vt::new(80, 24, 0);
    vt.enable_kitty_graphics().unwrap();
    vt
}

fn apc(control: &str, payload: &str) -> Vec<u8> {
    format!("\x1b_G{control};{payload}\x1b\\").into_bytes()
}

#[test]
fn displayed_rgba_image_becomes_a_placement_with_its_pixels() {
    let mut vt = graphics_vt();
    vt.feed(&apc("a=T,f=32,s=2,v=2,i=7,c=4,r=2,q=2", RGBA_2X2_B64));

    let placements = vt.kitty_placements().unwrap();
    assert_eq!(placements.len(), 1);
    let p = &placements[0];
    assert_eq!((p.image_id, p.col, p.row), (7, 0, 0));
    assert_eq!((p.cols, p.rows), (4, 2));

    let image = vt.kitty_image(7).unwrap();
    assert_eq!((image.info.width, image.info.height), (2, 2));
    assert_eq!(image.info.format, KittyFormat::Rgba);
    assert_eq!(image.data, RGBA_2X2);
}

#[test]
fn png_upload_is_decoded_to_the_same_rgba_pixels() {
    // The same 2x2 picture as `RGBA_2X2`, PNG-encoded outside the code
    // under test.
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEklEQVR4nGP4z8DwHwyBNBgAAEnICff5q7YNAAAAAElFTkSuQmCC";
    let mut vt = graphics_vt();
    vt.feed(&apc("a=T,f=100,i=8,q=2", png));

    let image = vt.kitty_image(8).expect("png image is stored");
    assert_eq!((image.info.width, image.info.height), (2, 2));
    assert_eq!(image.info.format, KittyFormat::Rgba);
    assert_eq!(image.data, RGBA_2X2);
}

/// A white 3200x2000 PNG: small on the wire, 25.6 MB once decoded to RGBA.
fn screenshot_png() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 3200, 2000);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::One);
    let mut writer = encoder
        .write_header()
        .expect("1-bit grayscale is a valid PNG header");
    writer
        .write_image_data(&vec![0xff; 400 * 2000])
        .expect("3200 1-bit pixels are 400 bytes a row");
    writer.finish().expect("writing to memory cannot fail");
    bytes
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let word = chunk.iter().enumerate().fold(0u32, |word, (at, &byte)| {
            word | (u32::from(byte) << (16 - 8 * at))
        });
        for digit in 0..4 {
            if digit <= chunk.len() {
                out.push(char::from(
                    ALPHABET[(word >> (18 - 6 * digit)) as usize & 63],
                ));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[test]
fn several_large_screenshots_in_one_pane_all_stay() {
    let encoded = base64(&screenshot_png());
    let mut vt = graphics_vt();
    for (id, row) in [(1, 1), (2, 7), (3, 13)] {
        vt.feed(format!("\x1b[{row};1H").as_bytes());
        // Quiet and chunked, as an agent sends a picture.
        let mut chunks = encoded.as_bytes().chunks(512).peekable();
        let mut control = format!("a=T,f=100,i={id},c=20,r=5,q=2,");
        while let Some(chunk) = chunks.next() {
            let more = u8::from(chunks.peek().is_some());
            let payload = std::str::from_utf8(chunk).unwrap();
            vt.feed(&apc(&format!("{control}m={more}"), payload));
            control.clear();
        }
    }
    for id in 1..=3 {
        let info = vt.kitty_image_info(id).expect("no image was evicted");
        assert_eq!((info.width, info.height), (3200, 2000), "image {id}");
        assert_eq!(info.format, KittyFormat::Rgba, "image {id}");
    }
    assert_eq!(vt.kitty_placements().unwrap().len(), 3);
}

/// Places the 2x2 image over 4x2 cells at the top-left corner.
fn draw_at_top(vt: &mut Vt) {
    vt.feed(&apc("a=T,f=32,s=2,v=2,i=7,c=4,r=2,q=2", RGBA_2X2_B64));
}

#[test]
fn scrolling_moves_the_placement_up_and_drops_it_once_gone() {
    // Scrollback keeps the rows the placement is anchored to.
    let mut vt = Vt::new(80, 24, 1 << 20);
    vt.enable_kitty_graphics().unwrap();
    draw_at_top(&mut vt);

    // One line of scroll: the top row is above the viewport, the second
    // row still shows. The embedder clips the hidden row.
    vt.feed(b"\x1b[24;1H\n");
    let placements = vt.kitty_placements().unwrap();
    assert_eq!(placements.len(), 1);
    assert_eq!((placements[0].col, placements[0].row), (0, -1));
    assert_eq!(placements[0].rows, 2);

    // Two more lines and no row is visible.
    vt.feed(b"\n\n");
    assert!(vt.kitty_placements().unwrap().is_empty());
}

#[test]
fn delete_command_removes_the_placement() {
    let mut vt = graphics_vt();
    draw_at_top(&mut vt);
    vt.feed(&apc("a=d,d=A,q=2", ""));
    assert!(vt.kitty_placements().unwrap().is_empty());
}

#[test]
fn alternate_screen_has_its_own_images() {
    let mut vt = graphics_vt();
    draw_at_top(&mut vt);
    vt.feed(b"\x1b[?1049h");
    assert!(vt.kitty_placements().unwrap().is_empty());
    vt.feed(b"\x1b[?1049l");
    assert_eq!(vt.kitty_placements().unwrap().len(), 1);
}

#[test]
fn clearing_frees_the_images_of_both_screens_and_keeps_text_and_support() {
    let mut vt = graphics_vt();
    let empty = vt.kitty_generation();
    draw_at_top(&mut vt);
    assert_ne!(vt.kitty_generation(), empty);
    let stored = vt.kitty_generation();
    vt.feed(b"text");
    assert_eq!(vt.kitty_generation(), stored, "text moves no image stamp");
    assert_eq!(vt.kitty_image_bytes(), 16);
    // The primary screen's image counts while the alternate one shows.
    vt.feed(b"\x1b[?1049h");
    draw_at_top(&mut vt);
    assert_eq!(vt.kitty_image_bytes(), 32);

    vt.clear_kitty_images().unwrap();
    assert_eq!(vt.kitty_image_bytes(), 0);
    assert!(vt.kitty_placements().unwrap().is_empty());
    vt.feed(b"\x1b[?1049l");
    assert!(vt.kitty_image(7).is_none());
    let frame = vt.frame(0).unwrap();
    let shown: String = frame
        .rows
        .iter()
        .flat_map(|row| &row.cells)
        .map(|cell| cell.text.as_str())
        .collect();
    assert!(shown.contains("text"), "{shown:?}");

    draw_at_top(&mut vt);
    assert_eq!(vt.kitty_placements().unwrap().len(), 1);
}

#[test]
fn rgb_upload_keeps_its_three_byte_pixels() {
    let mut vt = graphics_vt();
    // One red and one green pixel; base64 computed outside the code.
    vt.feed(&apc("a=T,f=24,s=2,v=1,i=9,q=2", "/wAAAP8A"));
    let image = vt.kitty_image(9).unwrap();
    assert_eq!(image.info.format, KittyFormat::Rgb);
    assert_eq!(image.data, [255, 0, 0, 0, 255, 0]);
}

#[test]
fn graphics_stay_off_until_enabled_so_programs_fall_back_to_text() {
    let mut vt = Vt::new(80, 24, 0);
    // The query a program sends to learn whether images work.
    vt.feed(&apc("a=q,i=31,s=1,v=1,t=d,f=24", "AAAA"));
    let reply = String::from_utf8(vt.take_replies().unwrap()).unwrap();
    assert!(
        !reply.contains("OK"),
        "a disabled VT must not claim support: {reply:?}"
    );

    vt.feed(&apc("a=T,f=32,s=2,v=2,i=7,c=4,r=2,q=2", RGBA_2X2_B64));
    assert!(vt.kitty_placements().unwrap().is_empty());
    assert!(vt.kitty_image(7).is_none());
}

#[test]
fn placement_size_follows_the_host_cell_size() {
    let mut vt = graphics_vt();
    // No `c`/`r`: the image spans as many cells as its pixels need. The
    // default 10x20 cell holds all of the 2x2 image in one cell.
    vt.feed(&apc("a=T,f=32,s=2,v=2,i=7,q=2", RGBA_2X2_B64));
    let p = &vt.kitty_placements().unwrap()[0];
    assert_eq!((p.cols, p.rows), (1, 1));

    // A host with 1x1 pixel cells needs two rows and two columns.
    vt.set_cell_px(1, 1);
    let p = &vt.kitty_placements().unwrap()[0];
    assert_eq!((p.cols, p.rows), (2, 2));
}

#[test]
fn an_unchanged_cell_pitch_leaves_synchronized_output_alone() {
    let mut vt = graphics_vt();
    vt.set_cell_px(10, 20);
    vt.feed(b"\x1b[?2026h");
    // A palette-only host refresh repeats the pitch it already has.
    vt.set_cell_px(10, 20);
    vt.take_replies().unwrap();
    vt.feed(b"\x1b[?2026$p");
    let reply = String::from_utf8(vt.take_replies().unwrap()).unwrap();
    assert_eq!(reply, "\x1b[?2026;1$y");
}

#[test]
fn turning_graphics_on_for_a_live_terminal_leaves_synchronized_output_alone() {
    let mut vt = Vt::new(80, 24, 0);
    // A live pane has been sized already, so the terminal knows its pitch.
    vt.resize(80, 24).unwrap();
    vt.feed(b"\x1b[?2026h");
    vt.enable_kitty_graphics().unwrap();
    assert!(vt.take_replies().unwrap().is_empty());
    vt.feed(b"\x1b[?2026$p");
    let reply = String::from_utf8(vt.take_replies().unwrap()).unwrap();
    assert_eq!(reply, "\x1b[?2026;1$y");
}

#[test]
fn image_info_reports_size_and_generation_without_copying_pixels() {
    let mut vt = graphics_vt();
    draw_at_top(&mut vt);
    let info = vt.kitty_image_info(7).expect("stored image");
    assert_eq!((info.width, info.height), (2, 2));
    assert_eq!(info.format, KittyFormat::Rgba);
    assert_eq!(info, vt.kitty_image(7).unwrap().info);

    // Replacing the pixels under the same id changes the generation, so a
    // cache keyed on it uploads the new picture.
    let before = info.generation;
    vt.feed(&apc(
        "a=T,f=32,s=2,v=2,i=7,c=4,r=2,q=2",
        "AAAAAAAAAAAAAAAAAAAAAA==",
    ));
    assert_ne!(vt.kitty_image_info(7).unwrap().generation, before);
    assert!(vt.kitty_image_info(99).is_none());
}

#[test]
fn a_program_cannot_make_the_client_read_files() {
    let mut vt = graphics_vt();
    // `t=f` names a file for the terminal to read; the payload is the
    // base64 of `/etc/hosts`. Only direct uploads are accepted.
    vt.feed(&apc("a=T,t=f,f=100,i=5", "L2V0Yy9ob3N0cw=="));
    vt.feed(&apc("a=T,t=t,f=100,i=6", "L2V0Yy9ob3N0cw=="));
    vt.feed(&apc("a=T,t=s,f=100,i=8", "L2V0Yy9ob3N0cw=="));
    let reply = String::from_utf8(vt.take_replies().unwrap()).unwrap();
    assert!(!reply.contains("OK"), "{reply:?}");
    assert!(vt.kitty_image(5).is_none() && vt.kitty_image(6).is_none());
    assert!(vt.kitty_image(8).is_none());
    assert!(vt.kitty_placements().unwrap().is_empty());
}
