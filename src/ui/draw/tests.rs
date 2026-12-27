use std::cell::RefCell;
use std::collections::HashMap;

use super::*;
use crate::fixtures::Install;
use crate::sprite::tests::{sized, sprite_file};
use crate::text::{fill_color, text_color};
use crate::ui::widgets::{Caret, Row};
use crate::vfs::Vfs;

/// A TGA image from rows of RGB pixels, top row first.
fn tga(rows: &[&[[u8; 3]]]) -> Vec<u8> {
    let (w, h) = (rows[0].len() as u16, rows.len() as u16);
    let mut out = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    out.extend(w.to_le_bytes());
    out.extend(h.to_le_bytes());
    out.extend([24, 0x20]);
    for pixel in rows.iter().flat_map(|r| r.iter()) {
        out.extend([pixel[2], pixel[1], pixel[0]]);
    }
    out
}

/// Members of an animation `ui/<name>/<name>.ani` with four sprite files, a 3 x 1 box around the
/// anchor, and each file one row of three pixels of palette colour 1 to 4.
fn animation(name: &str) -> Vec<(String, Vec<u8>)> {
    let ani = "[animation]\ndir0=a\ndir1=b\nanimation=s0\nanimation=s1\nanimation=s2\nanimation=s3\n\
               x0=-1\ny0=0\nx1=2\ny1=1\n";
    let mut files = vec![(format!("ui/{name}/{name}.ani"), ani.as_bytes().to_vec())];
    for v in 0..4u8 {
        let mut frame = Vec::new();
        for field in [1u16, 3, 0, 1, 7] {
            frame.extend(field.to_le_bytes());
        }
        frame.extend([1, 0, 3, v + 1, v + 1, v + 1]);
        files.push((format!("a/b/s{v}"), sprite_file(None, 1, &[sized(&frame)])));
    }
    let mut palette = 5u32.to_le_bytes().to_vec();
    for c in [
        [0, 0, 0],
        [255, 0, 0],
        [0, 255, 0],
        [0, 0, 255],
        [255, 255, 255],
    ] {
        palette.extend([c[0], c[1], c[2], 255]);
    }
    files.push(("animals/Lion/lion.pal".to_string(), palette));
    files
}

#[derive(Default)]
struct Texts(RefCell<HashMap<i32, String>>);

impl Strings for Texts {
    fn string(&self, id: i32) -> String {
        self.0.borrow().get(&id).cloned().unwrap_or_default()
    }

    fn text_entry(&self, _: &[u8]) -> Vec<u8> {
        vec![]
    }
}

const FULL: &str = "x=0\ny=0\ndx=whole\ndy=whole\n";

/// Loads a tree of `ui/root.lyt` and resolves it for 64 x 48.
fn tree(name: &str, root: &str, members: &[(String, Vec<u8>)]) -> Tree {
    let mut files: Vec<(&str, Vec<u8>)> = vec![("ui/root.lyt", root.as_bytes().to_vec())];
    files.extend(members.iter().map(|(n, b)| (n.as_str(), b.clone())));
    let install = Install::new(&format!("ui-draw-{name}"), &files);
    let mut tree = Tree::load(&Vfs::open(&install.0).unwrap(), "ui/root.lyt", 0);
    assert_eq!(tree.failure, None);
    assert_eq!(tree.warnings, Vec::<String>::new());
    tree.resolve(64, 48, |_| 12);
    tree
}

fn paint(tree: &mut Tree, painter: &mut Painter, texts: &Texts) -> Framebuffer {
    let mut frame = Framebuffer::new(64, 48);
    painter.draw(tree, &mut frame, texts, &mut |_, _| {});
    frame
}

fn at(frame: &Framebuffer, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * frame.width + x) * 4) as usize;
    [frame.pixels[i], frame.pixels[i + 1], frame.pixels[i + 2]]
}

fn count(frame: &Framebuffer, color: [u8; 3]) -> usize {
    (0..frame.height)
        .flat_map(|y| (0..frame.width).map(move |x| (x, y)))
        .filter(|&(x, y)| at(frame, x, y) == color)
        .count()
}

fn rgb(c: [u8; 4]) -> [u8; 3] {
    [c[0], c[1], c[2]]
}

#[test]
fn a_text_widget_fills_its_canvas_and_a_transparent_one_keeps_only_the_glyphs() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIText\nid=2\nx=10\ny=5\ndx=40\ndy=20\nbackcolor=255\nbackcolor=0\nbackcolor=0\n\
         forecolor=0\nforecolor=255\nforecolor=0\ntransparent=0\ntextid=1\n\
         [b]\ntype=UIText\nid=3\nx=10\ny=30\ndx=40\ndy=16\nbackcolor=255\nbackcolor=0\nbackcolor=0\n\
         forecolor=0\nforecolor=255\nforecolor=0\ntransparent=1\ntextid=1\nshadowtext=0\n"
    );
    let mut tree = tree("text", &root, &[]);
    tree.show(1);
    tree.elements[1].state &= !HIDDEN;
    tree.elements[2].state &= !HIDDEN;
    let texts = Texts::default();
    texts.0.borrow_mut().insert(1, "HIH".into());
    let frame = paint(&mut tree, &mut Painter::default(), &texts);
    // The opaque canvas covers its rectangle and nothing else.
    assert_eq!(at(&frame, 10, 5), [255, 0, 0]);
    assert_eq!(at(&frame, 49, 24), [255, 0, 0]);
    assert_eq!(at(&frame, 9, 5), [0, 0, 0]);
    assert_eq!(at(&frame, 50, 24), [0, 0, 0]);
    let green = rgb(text_color([0, 255, 0]));
    assert!(count(&frame, green) > 10, "glyph pixels");
    // The transparent one shows no background, only the glyph pixels.
    assert_eq!(at(&frame, 10, 30), [0, 0, 0]);
    assert_eq!(at(&frame, 49, 45), [0, 0, 0]);
    let in_second: usize = (30..46)
        .flat_map(|y| (10..50).map(move |x| (x, y)))
        .filter(|&(x, y)| at(&frame, x, y) == green)
        .count();
    assert!(in_second > 10);
}

#[test]
fn a_tiled_strip_repeats_its_picture_and_cuts_the_last_copy() {
    let (r, g, b, y) = ([255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0]);
    let image = tga(&[&[r, g, b, y], &[r, g, b, y]]);
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIImage\nid=2\nx=2\ny=3\ndx=10\ndy=2\nanimation=ui/t.tga\ndynamicwidth=1\ntransparent=0\n\
         [b]\ntype=UIImage\nid=3\nx=2\ny=10\ndx=10\ndy=2\nanimation=ui/t.tga\ndynamicwidth=1\n\
         [c]\ntype=UIImage\nid=4\nx=20\ny=3\ndx=4\ndy=6\nanimation=ui/t.tga\ndynamicheight=1\ntransparent=0\n"
    );
    let mut tree = tree("tile", &root, &[("ui/t.tga".to_string(), image)]);
    for e in &mut tree.elements {
        e.state &= !HIDDEN;
    }
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    let row: Vec<[u8; 3]> = (0..13).map(|x| at(&frame, x, 3)).collect();
    let pattern = [r, g, b, y, r, g, b, y, r, g];
    assert_eq!(&row[2..12], &pattern);
    assert_eq!(row[12], [0, 0, 0], "cut at the width of the element");
    assert_eq!(at(&frame, 3, 4), g, "second row");
    // Transparent: the pixels equal to the top left one (red) are not copied.
    assert_eq!(at(&frame, 2, 10), [0, 0, 0]);
    assert_eq!(at(&frame, 3, 10), g);
    assert_eq!(at(&frame, 6, 10), [0, 0, 0]);
    // Tiled down: the picture is 2 high, the element 6, the picture 4 wide cut to 4.
    assert_eq!(at(&frame, 20, 3), r);
    assert_eq!(at(&frame, 23, 8), y);
}

#[test]
fn an_animation_is_centred_and_a_button_picks_the_set_of_its_state() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIButton\nid=2\nx=10\ny=5\nanimation=ui/b/b\n\
         [b]\ntype=UIImage\nid=3\nx=20\ny=5\nanimation=ui/b/b\n"
    );
    let mut tree = tree("buttons", &root, &animation("b"));
    for e in &mut tree.elements {
        e.state &= !HIDDEN;
    }
    // The box is 3 x 1: the element takes it, and the picture fills it.
    assert_eq!(tree.rect(1), (10, 5, 3, 1));
    let mut painter = Painter::default();
    let texts = Texts::default();
    let states = [
        (0, [255, 0, 0]),
        (HIGHLIGHTED, [0, 255, 0]),
        (SELECTED, [0, 0, 255]),
        (DISABLED, [255, 255, 255]),
        (SELECTED | HIGHLIGHTED, [0, 0, 255]),
        (TOGGLE | PRESSING, [0, 0, 255]),
        (TOGGLE | SELECTED | RELEASING | HIGHLIGHTED, [0, 255, 0]),
        (TOGGLE | SELECTED | RELEASING, [255, 0, 0]),
    ];
    for (state, color) in states {
        tree.elements[1].state = state;
        let frame = paint(&mut tree, &mut painter, &texts);
        assert_eq!(
            (0..3).map(|x| at(&frame, 10 + x, 5)).collect::<Vec<_>>(),
            [color; 3],
            "state {state}"
        );
        assert_eq!(at(&frame, 9, 5), [0, 0, 0]);
        assert_eq!(at(&frame, 13, 5), [0, 0, 0]);
        // An image-like element always shows set 0.
        assert_eq!(at(&frame, 21, 5), [255, 0, 0]);
    }
}

#[test]
fn a_buttons_icon_is_drawn_over_its_picture_or_under_it_with_iconfirst() {
    let button = |extra: &str| {
        format!(
            "[LayoutInfo]\nid=1\n{FULL}\
             [a]\ntype=UIButton\nid=2\nx=10\ny=5\nanimation=ui/b/b\n{extra}\n"
        )
    };
    for (extra, name, shows) in [
        ("", "over", [0, 0, 255]),
        ("iconfirst=1", "under", [255, 0, 0]),
    ] {
        let mut tree = tree(&format!("icon-{name}"), &button(extra), &animation("b"));
        for e in &mut tree.elements {
            e.state &= !HIDDEN;
        }
        // A 3 x 2 icon of blue, drawn at the button's corner, a row taller than the picture.
        let blue = tga(&[&[[0, 0, 255]; 3], &[[0, 0, 255]; 3]]);
        tree.pictures
            .images
            .push(crate::tga::Texture::parse(&blue).unwrap());
        let mut painter = Painter::default();
        let texts = Texts::default();
        let frame = paint(&mut tree, &mut painter, &texts);
        assert_eq!(at(&frame, 10, 5), [255, 0, 0], "no icon yet");
        assert_eq!(at(&frame, 10, 6), [0, 0, 0]);
        tree.elements[1].look.icon = Some(Picture::Image(tree.pictures.images.len() - 1));
        let frame = paint(&mut tree, &mut painter, &texts);
        assert_eq!(
            (0..3).map(|x| at(&frame, 10 + x, 5)).collect::<Vec<_>>(),
            [shows; 3],
            "{name}"
        );
        assert_eq!(
            at(&frame, 11, 6),
            [0, 0, 255],
            "the icon is taller than the picture"
        );
        assert_eq!(at(&frame, 13, 5), [0, 0, 0]);
    }
}

#[test]
fn an_icon_with_a_sprite_file_is_centred_in_the_button_and_not_clipped() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIButton\nid=2\nx=10\ny=5\ndx=2\ndy=1\nanimation=ui/b/b\n\
         [i]\ntype=UIImage\nid=3\nx=0\ny=40\nanimation=ui/c/c\n"
    );
    let mut members = animation("b");
    members.push(animation("c").swap_remove(0));
    let mut tree = tree("icon-file", &root, &members);
    for e in &mut tree.elements {
        e.state &= !HIDDEN;
    }
    let icon = tree.elements[2].look.animation[0];
    assert!(matches!(icon, Some(Picture::Animation(_))));
    let (mut painter, texts) = (Painter::default(), Texts::default());
    tree.elements[1].look.icon = icon;
    // Without a file the 3 x 1 icon of the first sprite file (red) is centred on the button's
    // half width and overflows its 2 pixels.
    let frame = paint(&mut tree, &mut painter, &texts);
    assert_eq!(at(&frame, 12, 5), [255, 0, 0]);
    // With the third file (blue) it is centred the same and overflows as well.
    tree.elements[1].look.icon_file = Some(2);
    tree.elements[1].state |= DIRTY;
    let frame = paint(&mut tree, &mut painter, &texts);
    for x in 10..13 {
        assert_eq!(at(&frame, x, 5), [0, 0, 255], "column {x}");
    }
    assert_eq!(at(&frame, 13, 5), [0, 0, 0]);
}

/// The members of `ui/<name>/<name>.ani`, four sprite files of one red `side` x `side` frame whose
/// anchor is `off` columns and rows inside it.
fn block(name: &str, side: u16, off: u16) -> Vec<(String, Vec<u8>)> {
    let mut files = animation(name);
    let mut frame = Vec::new();
    for field in [side, side, off, off, 7] {
        frame.extend(field.to_le_bytes());
    }
    let row = [vec![1, 0, side as u8], vec![1; side as usize]].concat();
    for _ in 0..side {
        frame.extend(&row);
    }
    for file in files.iter_mut().filter(|f| f.0.starts_with("a/b/s")) {
        file.1 = sprite_file(None, 1, &[sized(&frame)]);
    }
    files
}

/// The pixels of the red block that a 16 x 16 button at (20, 20) shows (its centre (28, 28)) from
/// a 8 x 8 frame anchored at (4, 4), at icon zoom `zoom`: the left, top, right and bottom
/// columns and rows it fills.
fn block_extent(zoom: i32) -> [u32; 4] {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIButton\nid=2\nx=20\ny=20\ndx=16\ndy=16\n\
         [i]\ntype=UIImage\nid=3\nx=0\ny=40\nanimation=ui/b/b\n"
    );
    let mut tree = tree("icon-zoom", &root, &block("b", 8, 4));
    for e in &mut tree.elements {
        e.state &= !HIDDEN;
    }
    let icon = tree.elements[2].look.animation[0];
    let look = &mut tree.elements[1].look;
    (look.icon, look.icon_file, look.icon_zoom) = (icon, Some(0), zoom);
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    let red: Vec<(u32, u32)> = (0..48)
        .flat_map(|y| (0..64).map(move |x| (x, y)))
        .filter(|&(x, y)| y < 40 && at(&frame, x, y) == [255, 0, 0])
        .collect();
    let xs = red.iter().map(|p| p.0);
    let ys = red.iter().map(|p| p.1);
    [xs.clone().min(), ys.clone().min(), xs.max(), ys.max()].map(|v| v.unwrap_or(0))
}

#[test]
fn an_icon_is_drawn_at_the_zoom_of_its_type_below_the_centre_by_half_its_offset() {
    // The anchor y offset 4 moves the picture down by 2; the frame is not clipped to the button.
    assert_eq!(block_extent(0), [24, 26, 31, 33]);
    assert_eq!(block_extent(1), [24, 26, 31, 33]);
    // Zoomed out by 2 the shift is halved (1), the far routine keeps every second row and column:
    // 4 x 4 pixels.
    assert_eq!(block_extent(-2), [26, 27, 29, 30]);
    // -1 draws as -2 but keeps the whole shift.
    assert_eq!(block_extent(-1), [26, 28, 29, 31]);
    // Three and more: the corner is the anchor less a third of the offsets, one pixel in three
    // by three, the last short group of rows dropped.
    assert_eq!(block_extent(-3), [27, 27, 29, 28]);
    // Zoomed in: 16 x 16 pixels, the anchor moves down by 2 x 2.
    assert_eq!(block_extent(2), [20, 24, 35, 39]);
    // A huge or tiny zoom draws something sane and never panics.
    block_extent(i32::MIN);
    block_extent(i32::MAX);
}

#[test]
fn an_icon_with_a_sprite_file_plays_on_its_own_clock_from_its_first_frame() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIButton\nid=2\nx=10\ny=5\ndx=2\ndy=1\n\
         [b]\ntype=UIButton\nid=3\nx=20\ny=5\ndx=2\ndy=1\nupdateWhilePaused=0\n\
         [i]\ntype=UIImage\nid=4\nx=0\ny=40\nanimation=ui/b/b\n"
    );
    let mut tree = tree("icon-clock", &root, &two_frames("b"));
    for e in &mut tree.elements {
        e.state &= !HIDDEN;
    }
    let icon = tree.elements[3].look.animation[0];
    for button in [1, 2] {
        tree.elements[button].look.icon = icon;
        tree.elements[button].look.icon_file = Some(0);
    }
    let (mut painter, texts) = (Painter::default(), Texts::default());
    let colors = |painter: &mut Painter, tree: &mut Tree| {
        let frame = paint(tree, painter, &texts);
        [at(&frame, 11, 5), at(&frame, 21, 5)]
    };
    let (red, green) = ([255, 0, 0], [0, 255, 0]);
    assert_eq!(colors(&mut painter, &mut tree), [red, red]);
    assert!(!painter.animate(&tree, 1000, false));
    assert!(!painter.animate(&tree, 1124, false));
    assert!(painter.animate(&tree, 1125, false));
    assert_eq!(colors(&mut painter, &mut tree), [green, green]);
    // Paused: the button that does not update while paused holds its frame.
    assert!(painter.animate(&tree, 1250, true));
    assert_eq!(colors(&mut painter, &mut tree), [red, green]);
    // Setting the icon again starts its clock over: the first frame, then the next after 125 ms.
    painter.restart_icon(1);
    painter.animate(&tree, 1260, false);
    assert_eq!(colors(&mut painter, &mut tree)[0], red);
    painter.animate(&tree, 1384, false);
    assert_eq!(colors(&mut painter, &mut tree)[0], red);
    painter.animate(&tree, 1385, false);
    assert_eq!(colors(&mut painter, &mut tree)[0], green);
    // Without a file there is no clock: the icon stays on its first frame.
    tree.elements[1].look.icon_file = None;
    painter.animate(&tree, 1510, false);
    assert_eq!(colors(&mut painter, &mut tree)[0], red);
}

#[test]
fn a_button_text_takes_the_colour_of_its_state() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIButton\nid=2\nx=2\ny=2\ndx=50\ndy=fitfont\nforecolor=255\nforecolor=0\nforecolor=0\n\
         highlightcolor=0\nhighlightcolor=255\nhighlightcolor=0\nselectcolor=0\nselectcolor=0\nselectcolor=255\n\
         graycolor=255\ngraycolor=255\ngraycolor=255\ntextid=1\njustify=center\nshadowtext=0\n"
    );
    let mut tree = tree("button-text", &root, &[]);
    tree.elements[1].state &= !HIDDEN;
    tree.elements[0].state = 0;
    let mut painter = Painter::default();
    let texts = Texts::default();
    texts.0.borrow_mut().insert(1, "HIH".into());
    for (state, color) in [
        (0, [255, 0, 0]),
        (HIGHLIGHTED, [0, 255, 0]),
        (SELECTED, [0, 0, 255]),
        (DISABLED, [255, 255, 255]),
    ] {
        // The canvas is built again when the state changes, without the dirty flag.
        tree.elements[1].state = state;
        let frame = paint(&mut tree, &mut painter, &texts);
        assert!(count(&frame, rgb(text_color(color))) > 5, "state {state}");
        let others = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];
        for other in others.into_iter().filter(|c| *c != color) {
            assert_eq!(count(&frame, rgb(text_color(other))), 0, "state {state}");
        }
    }
}

#[test]
fn hidden_layouts_templates_and_layers_and_the_dirty_flag() {
    let (r, g) = ([255, 0, 0], [0, 255, 0]);
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIImage\nid=2\nx=0\ny=0\nanimation=ui/r.tga\ntransparent=0\nlayer=2\n\
         [b]\ntype=UIImage\nid=3\nx=0\ny=0\nanimation=ui/g.tga\ntransparent=0\nlayer=1\n\
         [c]\ntype=UIImage\nid=4\nx=4\ny=0\nanimation=ui/r.tga\ntransparent=0\nstate=256\n\
         [d]\ntype=UIImage\nid=5\nx=6\ny=0\nanimation=ui/r.tga\ntransparent=0\nstate=16\n\
         [e]\ntype=UILayout\nlayout=ui/sub.lyt\n\
         [f]\ntype=UIText\nid=7\nx=10\ny=10\ndx=20\ndy=14\nbackcolor=255\nbackcolor=255\nbackcolor=255\ntransparent=0\ntextid=1\n"
    );
    let sub = format!(
        "[LayoutInfo]\nid=6\n{FULL}[a]\ntype=UIImage\nid=8\nx=8\ny=0\nanimation=ui/r.tga\ntransparent=0\n"
    );
    let members = [
        ("ui/r.tga".to_string(), tga(&[&[r, r]])),
        ("ui/g.tga".to_string(), tga(&[&[g, g]])),
        ("ui/sub.lyt".to_string(), sub.into_bytes()),
    ];
    let mut tree = tree("order", &root, &members);
    for i in [1, 2, 3, 4, 7] {
        tree.elements[i].state &= !HIDDEN;
    }
    let mut painter = Painter::default();
    let texts = Texts::default();
    let frame = paint(&mut tree, &mut painter, &texts);
    // Layer 2 over layer 1.
    assert_eq!(at(&frame, 0, 0), r);
    // A template and a never-shown element are not drawn; a hidden layout hides its children.
    assert_eq!(at(&frame, 4, 0), [0, 0, 0]);
    assert_eq!(at(&frame, 6, 0), [0, 0, 0]);
    assert_eq!(at(&frame, 8, 0), [0, 0, 0]);
    // Showing the layout shows its children.
    assert!(tree.show(6));
    assert!(!tree.show(999));
    let frame = paint(&mut tree, &mut painter, &texts);
    assert_eq!(at(&frame, 8, 0), r);
    // The text canvas is kept until the element is dirty.
    texts.0.borrow_mut().insert(1, "W".into());
    let before = paint(&mut tree, &mut painter, &texts);
    assert_eq!(count(&before, [255, 255, 255]), 280, "no text yet");
    tree.elements[7].state |= DIRTY;
    let after = paint(&mut tree, &mut painter, &texts);
    assert!(count(&after, [255, 255, 255]) < 280);
    assert_eq!(tree.elements[7].state & DIRTY, 0, "drawing clears the flag");
}

#[test]
fn a_button_text_is_drawn_over_its_picture_without_a_background() {
    let blue = [0, 0, 255];
    let row = [blue; 60];
    let image = tga(&[&row[..]; 20]);
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIButton\nid=2\nx=2\ny=2\nnormal=ui/b.tga\ntransparent=0\ntextid=1\n\
         backcolor=255\nbackcolor=0\nbackcolor=0\nforecolor=0\nforecolor=255\nforecolor=0\njustify=center\n"
    );
    let mut tree = tree("over", &root, &[("ui/b.tga".to_string(), image)]);
    tree.elements[1].state &= !HIDDEN;
    let texts = Texts::default();
    texts.0.borrow_mut().insert(1, "HIH".into());
    let frame = paint(&mut tree, &mut Painter::default(), &texts);
    assert_eq!(count(&frame, [255, 0, 0]), 0, "no backcolor");
    assert_eq!(at(&frame, 2, 2), blue);
    assert!(count(&frame, rgb(text_color([0, 255, 0]))) > 5);
}

#[test]
fn the_map_view_calls_the_hook_with_its_rectangle_below_what_is_over_it() {
    let r = [255, 0, 0];
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}[a]\ntype=ZTMapView\nid=7000\nx=4\ny=6\ndx=20\ndy=10\ntransparent=0\n\
         [b]\ntype=UIImage\nid=2\nx=10\ny=6\nanimation=ui/r.tga\ntransparent=0\nlayer=1\n"
    );
    let mut tree = tree("map", &root, &[("ui/r.tga".to_string(), tga(&[&[r, r]]))]);
    for e in &mut tree.elements {
        e.state &= !HIDDEN;
    }
    let mut frame = Framebuffer::new(64, 48);
    let mut seen = vec![];
    Painter::default().draw(&mut tree, &mut frame, &Texts::default(), &mut |f, rect| {
        seen.push(rect);
        f.pixels[..4].copy_from_slice(&[0, 9, 0, 255]);
        let at = (6 * 64 + 10) * 4;
        f.pixels[at..at + 4].copy_from_slice(&[0, 9, 0, 255]);
    });
    assert_eq!(seen, [(4, 6, 20, 10)]);
    assert_eq!(at(&frame, 0, 0), [0, 9, 0]);
    assert_eq!(at(&frame, 10, 6), r, "drawn over the map");
}

/// An animation `ui/<name>/<name>.ani` of one sprite file with two frames of palette colour 1 and
/// 2 (red, green), 125 ms each, over the box and palette of [`animation`].
pub(crate) fn two_frames(name: &str) -> Vec<(String, Vec<u8>)> {
    let mut files = animation(name);
    let frames: Vec<Vec<u8>> = [1u8, 2]
        .iter()
        .map(|&c| {
            let mut frame = Vec::new();
            for field in [1u16, 3, 0, 1, 7] {
                frame.extend(field.to_le_bytes());
            }
            frame.extend([1, 0, 3, c, c, c]);
            sized(&frame)
        })
        .collect();
    files[1].1 = sprite_file(None, 2, &frames);
    files
}

#[test]
fn an_animation_advances_with_real_time_and_the_sequence_starts_again() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIImage\nid=2\nx=10\ny=5\nanimation=ui/b/b\n\
         [b]\ntype=UIImage\nid=3\nx=20\ny=5\nanimation=ui/b/b\nupdateWhilePaused=0\n\
         [c]\ntype=UIImage\nid=4\nx=30\ny=5\nanimation=ui/b/b\nstate=1\n"
    );
    let mut tree = tree("anim", &root, &two_frames("b"));
    for e in &mut tree.elements {
        e.state &= !HIDDEN;
    }
    tree.elements[3].state |= HIDDEN;
    let (mut painter, texts) = (Painter::default(), Texts::default());
    let colors = |painter: &mut Painter, tree: &mut Tree| {
        let frame = paint(tree, painter, &texts);
        [at(&frame, 10, 5), at(&frame, 20, 5), at(&frame, 30, 5)]
    };
    let (red, green, black) = ([255, 0, 0], [0, 255, 0], [0, 0, 0]);
    assert_eq!(colors(&mut painter, &mut tree), [red, red, black]);
    // The first draw only notes the clock; 124 ms later is not a frame yet, 1 ms more is.
    assert!(!painter.animate(&tree, 1000, false));
    assert!(!painter.animate(&tree, 1124, false));
    assert_eq!(colors(&mut painter, &mut tree), [red, red, black]);
    assert!(painter.animate(&tree, 1125, false));
    assert_eq!(colors(&mut painter, &mut tree), [green, green, black]);
    // Paused: only the element that updates while paused moves, but both keep the time.
    assert!(painter.animate(&tree, 1250, true));
    assert_eq!(colors(&mut painter, &mut tree), [red, green, black]);
    // 249 ms: the first element is on its second frame with 124 ms to go, the second one reached
    // the end of the sequence, which drops the time left over, and starts again.
    assert!(painter.animate(&tree, 1499, false));
    assert_eq!(colors(&mut painter, &mut tree), [green, red, black]);
    // A stall, and no time at all.
    assert!(painter.animate(&tree, 101_499, false));
    assert!(!painter.animate(&tree, 101_499, false));
    // An element that is shown the first time starts on its first frame; hidden, its time goes on
    // and is credited whole when it is shown again.
    tree.elements[3].state &= !HIDDEN;
    painter.animate(&tree, 101_500, false);
    assert_eq!(colors(&mut painter, &mut tree)[2], red);
    tree.elements[3].state |= HIDDEN;
    painter.animate(&tree, 101_510, false);
    tree.elements[3].state &= !HIDDEN;
    assert!(painter.animate(&tree, 101_630, false));
    assert_eq!(colors(&mut painter, &mut tree)[2], green);
}

#[test]
fn a_still_picture_never_advances() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIButton\nid=2\nx=10\ny=5\nanimation=ui/b/b\n\
         [b]\ntype=UIImage\nid=3\nx=20\ny=5\nanimation=ui/t.tga\n"
    );
    let mut files = animation("b");
    files.push(("ui/t.tga".to_string(), tga(&[&[[9, 9, 9]]])));
    let mut tree = tree("still", &root, &files);
    for e in &mut tree.elements {
        e.state &= !HIDDEN;
    }
    let mut painter = Painter::default();
    // One frame per set, and an image: no frame to change to, whatever the time.
    assert!(!painter.animate(&tree, 0, false));
    assert!(!painter.animate(&tree, 10_000, false));
    assert!(!painter.animate(&Tree::default(), 20_000, false));
}

/// Shows every element and redraws the canvas of the given one.
fn show_all(tree: &mut Tree) {
    for e in &mut tree.elements {
        e.state &= !HIDDEN;
    }
}

#[test]
fn a_list_draws_its_rows_from_the_first_shown_with_the_selection_and_the_hover() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIListBox\nid=2\nx=4\ny=4\ndx=40\ndy=42\nbackcolor=0\nbackcolor=0\nbackcolor=255\n\
         selectbackcolor=255\nselectbackcolor=0\nselectbackcolor=0\n\
         highlightbordercolor=0\nhighlightbordercolor=255\nhighlightbordercolor=0\n"
    );
    let mut tree = tree("list", &root, &[]);
    show_all(&mut tree);
    let row = |text: &str| Row {
        text: text.as_bytes().to_vec(),
        ..Row::default()
    };
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        panic!("not a list");
    };
    list.rows.rows = vec![row("a"), row("b"), row("c"), row("d")];
    list.rows.selected = Some(1);
    list.rows.hover = Some(2);
    let (mut painter, texts) = (Painter::default(), Texts::default());
    let frame = paint(&mut tree, &mut painter, &texts);
    // Rows of 14 pixels (the font's line): the selected one is filled, the hovered one framed.
    assert_eq!(at(&frame, 4, 4), [0, 0, 255], "the background");
    assert_eq!(
        at(&frame, 43, 18),
        [255, 0, 0],
        "the selected row's fill, its right end"
    );
    assert_eq!(at(&frame, 43, 31), [255, 0, 0], "to its last pixel row");
    assert_eq!(
        at(&frame, 4, 32),
        [0, 255, 0],
        "the hovered row's frame, its top left"
    );
    assert_eq!(at(&frame, 43, 45), [0, 255, 0], "its bottom right");
    assert_eq!(at(&frame, 43, 39), [0, 255, 0]);
    assert_eq!(at(&frame, 20, 40), [0, 0, 255], "inside the frame");
    // Scrolled by one row: the selected row is first.
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        unreachable!();
    };
    list.rows.top = 1;
    tree.elements[1].state |= DIRTY;
    let frame = paint(&mut tree, &mut painter, &texts);
    assert_eq!(at(&frame, 43, 4), [255, 0, 0]);
    assert_eq!(
        at(&frame, 4, 18),
        [0, 255, 0],
        "the hovered row moved up too"
    );
}

#[test]
fn a_scroll_bar_draws_its_arrows_and_a_thumb_that_slides_with_the_position() {
    let (r, g, b) = ([255, 0, 0], [0, 255, 0], [0, 0, 255]);
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIScrollBar\nid=2\nx=4\ny=2\ndx=6\ndy=36\nupArrow=ui/u.tga\ndownArrow=ui/d.tga\n\
         thumb=ui/t.tga\nbackcolor=10\nbackcolor=10\nbackcolor=10\n"
    );
    let pictures = [
        ("ui/u.tga".to_string(), tga(&[&[r; 6][..]; 4])),
        ("ui/d.tga".to_string(), tga(&[&[g; 6][..]; 4])),
        ("ui/t.tga".to_string(), tga(&[&[b; 6][..]; 4])),
    ];
    let mut tree = tree("bar", &root, &pictures);
    show_all(&mut tree);
    let (mut painter, texts) = (Painter::default(), Texts::default());
    // The thumb at the top of its travel (36 less three pieces of 4: 24 pixels): just under the
    // up arrow.
    let frame = paint(&mut tree, &mut painter, &texts);
    assert_eq!((at(&frame, 4, 2), at(&frame, 9, 5)), (r, r));
    assert_eq!((at(&frame, 4, 6), at(&frame, 9, 9)), (b, b));
    assert_eq!(
        at(&frame, 4, 10),
        rgb(fill_color([10, 10, 10])),
        "the track"
    );
    assert_eq!((at(&frame, 4, 34), at(&frame, 9, 37)), (g, g));
    // At the end of the range the thumb is just over the down arrow.
    let Kind::ScrollBar(s) = &mut tree.elements[1].kind else {
        panic!("not a bar");
    };
    s.bar.set_range(0, 10, 3);
    s.bar.position = 10;
    tree.elements[1].state |= DIRTY;
    let frame = paint(&mut tree, &mut painter, &texts);
    assert_eq!(at(&frame, 4, 6), rgb(fill_color([10, 10, 10])));
    assert_eq!((at(&frame, 4, 30), at(&frame, 9, 33)), (b, b));
    assert_eq!(at(&frame, 4, 34), g);
}

#[test]
fn a_focused_field_shows_a_caret_or_its_selection_in_inverse_colours() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIEditableText\nid=2\nx=4\ny=4\ndx=40\ndy=14\nbackcolor=0\nbackcolor=0\nbackcolor=0\n\
         forecolor=200\nforecolor=200\nforecolor=200\ntransparent=0\n"
    );
    let mut tree = tree("field", &root, &[]);
    show_all(&mut tree);
    tree.elements[1].text = Some(b"HIH".to_vec());
    let (mut painter, texts) = (Painter::default(), Texts::default());
    let width = |painter: &mut Painter, n: usize| {
        let font = crate::text::Font::request("Arial", "8");
        let _ = painter;
        font.width(&b"HIH"[..n])
    };
    let white = rgb(text_color([200, 200, 200]));
    let fill = rgb(fill_color([200, 200, 200]));
    // Not focused: the text and no caret.
    let frame = paint(&mut tree, &mut painter, &texts);
    assert_eq!(at(&frame, 4, 4), [0, 0, 0]);
    assert!(count(&frame, white) > 10);
    assert_eq!(count(&frame, fill), 0);
    // Focused, nothing selected: a caret one pixel wide after the second letter, the height of
    // a line.
    tree.elements[1].state |= FOCUSED | DIRTY;
    let Kind::EditableText(f) = &mut tree.elements[1].kind else {
        panic!("not a field");
    };
    f.caret = Caret { at: 2, anchor: 2 };
    let frame = paint(&mut tree, &mut painter, &texts);
    let x = 4 + width(&mut painter, 2) as u32;
    assert_eq!((at(&frame, x, 4), at(&frame, x, 17)), (fill, fill));
    assert_eq!(at(&frame, x, 18), [0, 0, 0]);
    assert_eq!(count(&frame, fill), 14);
    // The middle letter selected: its rectangle in the text colour, the letter in the background.
    let Kind::EditableText(f) = &mut tree.elements[1].kind else {
        unreachable!();
    };
    f.caret = Caret { at: 2, anchor: 1 };
    tree.elements[1].state |= DIRTY;
    let frame = paint(&mut tree, &mut painter, &texts);
    let (x0, x1) = (width(&mut painter, 1) as u32, width(&mut painter, 2) as u32);
    assert_eq!(at(&frame, 4 + x0, 4), fill);
    assert_eq!(at(&frame, 4 + x1 - 1, 17), fill);
    assert_eq!(at(&frame, 4 + x1, 4), [0, 0, 0]);
}

#[test]
fn a_list_draws_whole_rows_only_inside_its_borders() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIListBox\nid=2\nx=4\ny=4\ndx=40\ndy=38\nborder=3\nbackcolor=0\nbackcolor=0\nbackcolor=255\n\
         selectbackcolor=255\nselectbackcolor=0\nselectbackcolor=0\n"
    );
    let mut tree = tree("listfit", &root, &[]);
    show_all(&mut tree);
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        panic!("not a list");
    };
    list.rows.rows = (0..4)
        .map(|_| Row {
            text: b"a".to_vec(),
            ..Row::default()
        })
        .collect();
    // The third row would reach the bottom border (38 - 6 = 32 pixels hold two rows of 14).
    list.rows.selected = Some(2);
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    assert_eq!(
        count(&frame, [255, 0, 0]),
        0,
        "the selected row is not drawn"
    );
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        unreachable!();
    };
    list.rows.selected = Some(1);
    tree.elements[1].state |= DIRTY;
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    // The second row: 3 + 14 to 3 + 28 pixels down, from the left of the list.
    assert_eq!(at(&frame, 43, 4 + 17), [255, 0, 0]);
    assert_eq!(at(&frame, 43, 4 + 31), [0, 0, 255], "under it, the border");
}

#[test]
fn a_hidden_row_takes_no_room_and_the_first_row_counts_shown_rows() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIListBox\nid=2\nx=4\ny=4\ndx=40\ndy=36\nbackcolor=0\nbackcolor=0\nbackcolor=255\n\
         selectbackcolor=255\nselectbackcolor=0\nselectbackcolor=0\n"
    );
    let mut tree = tree("listhidden", &root, &[]);
    show_all(&mut tree);
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        panic!("not a list");
    };
    list.rows.rows = (0..5)
        .map(|_| Row {
            text: b"a".to_vec(),
            ..Row::default()
        })
        .collect();
    // Rows 1 and 2 are hidden: row 3 is the second one shown, and the selected one.
    list.rows.hidden = vec![false, true, true, false, false];
    list.rows.selected = Some(3);
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    assert_eq!(
        at(&frame, 43, 4 + 15),
        [255, 0, 0],
        "right under the first row"
    );
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        unreachable!();
    };
    // The first row shown counts shown rows: 1 starts at row 3.
    list.rows.top = 1;
    tree.elements[1].state |= DIRTY;
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    assert_eq!(at(&frame, 43, 4 + 3), [255, 0, 0]);
}

#[test]
fn a_row_with_a_colour_of_its_own_is_written_in_it() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIListBox\nid=2\nx=4\ny=4\ndx=40\ndy=33\nbackcolor=0\nbackcolor=0\nbackcolor=255\n"
    );
    let mut tree = tree("rowcolor", &root, &[]);
    show_all(&mut tree);
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        panic!("not a list");
    };
    list.rows.rows = (0..2)
        .map(|_| Row {
            text: b"MM".to_vec(),
            ..Row::default()
        })
        .collect();
    list.rows.colors = vec![None, Some([212, 0, 0])];
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    let red = |top: u32| {
        let mut n = 0;
        for y in top..top + 12 {
            for x in 4..44 {
                n += usize::from(at(&frame, x, y) == rgb(text_color([212, 0, 0])));
            }
        }
        n
    };
    assert_eq!(red(4), 0, "the first row has the list's colour");
    assert!(red(16) > 0, "the second row is red");
}

#[test]
fn a_list_with_a_small_icon_has_rows_as_tall_as_its_slot_and_draws_the_icon_in_it() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIListBox\nid=2\nx=4\ny=4\ndx=40\ndy=48\nbackcolor=0\nbackcolor=0\nbackcolor=255\n\
         selectbackcolor=255\nselectbackcolor=0\nselectbackcolor=0\nminiconwidth=6\nminiconheight=16\n\
         [b]\ntype=UIImage\nid=3\nx=60\ny=40\nanimation=ui/b/b\n"
    );
    let mut tree = tree("minicon", &root, &animation("b"));
    show_all(&mut tree);
    let icon = tree.elements[2].look.animation[0];
    assert!(matches!(icon, Some(Picture::Animation(_))));
    tree.elements[2].state |= HIDDEN;
    let row = |icon| Row {
        text: b"H".to_vec(),
        icon,
        ..Row::default()
    };
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        panic!("not a list");
    };
    list.rows.rows = vec![row(icon), row(None), row(icon)];
    list.rows.selected = Some(1);
    let (mut painter, texts) = (Painter::default(), Texts::default());
    let frame = paint(&mut tree, &mut painter, &texts);
    let Kind::ListBox(list) = &tree.elements[1].kind else {
        unreachable!();
    };
    let heights = painter.row_heights(&tree.pictures, &tree.elements[1], list, &texts);
    assert_eq!((heights.rows.clone(), heights.inner), (vec![16; 3], 48));
    // Rows of 16 pixels, the second one selected: its fill is from y 20 to 35.
    assert_eq!(at(&frame, 43, 19), [0, 0, 255]);
    assert_eq!(at(&frame, 43, 20), [255, 0, 0]);
    assert_eq!(at(&frame, 43, 35), [255, 0, 0]);
    assert_eq!(at(&frame, 43, 36), [0, 0, 255]);
    // The icon of the box 3 x 1 is half its width from the left of the list, the middle of the
    // slot down, in each row that has one.
    for y in [12, 12 + 32] {
        assert_eq!(at(&frame, 4, y), [255, 0, 0], "row at {y}");
        assert_eq!(at(&frame, 6, y), [255, 0, 0]);
        assert_eq!(at(&frame, 7, y), [0, 0, 255], "past the icon");
        assert_eq!(at(&frame, 3, y), [0, 0, 0], "outside the list");
    }
}

#[test]
fn the_selected_row_of_a_transparent_list_is_filled_even_in_the_colour_of_the_background() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIListBox\nid=2\nx=4\ny=4\ndx=40\ndy=36\nbackcolor=0\nbackcolor=0\nbackcolor=255\n\
         selectbackcolor=0\nselectbackcolor=0\nselectbackcolor=255\ntransparent=1\n"
    );
    let mut tree = tree("transparent-select", &root, &[]);
    show_all(&mut tree);
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        panic!("not a list");
    };
    let row = Row {
        text: b"H".to_vec(),
        ..Row::default()
    };
    list.rows.rows = vec![row.clone(), row];
    list.rows.selected = Some(0);
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    // Under the list there is the black of the frame: the background is skipped, the fill not.
    assert_eq!(at(&frame, 43, 4), [0, 0, 255], "the selected row");
    assert_eq!(
        at(&frame, 43, 30),
        [0, 0, 0],
        "the others show what is behind"
    );
}

/// The first column holding the text colour in each row of a list of `slot` pixel icons (the key
/// line `miniconwidth=...` or nothing), the rows being one with an icon and one without.
fn text_starts(name: &str, slot: &str) -> [u32; 2] {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIListBox\nid=2\nx=0\ny=0\ndx=60\ndy=48\nborder=0\n\
         backcolor=0\nbackcolor=0\nbackcolor=0\nforecolor=255\nforecolor=255\nforecolor=255\n{slot}\
         [b]\ntype=UIImage\nid=3\nx=60\ny=40\nanimation=ui/b/b\n"
    );
    let mut tree = tree(name, &root, &animation("b"));
    show_all(&mut tree);
    let icon = tree.elements[2].look.animation[0];
    tree.elements[2].state |= HIDDEN;
    let row = |icon| Row {
        text: b"HH".to_vec(),
        icon,
        ..Row::default()
    };
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        panic!("not a list");
    };
    list.rows.rows = vec![row(icon), row(None)];
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    let first = |from: u32, to: u32| {
        (0..frame.width)
            .find(|&x| (from..to).any(|y| at(&frame, x, y) == [255; 3]))
            .unwrap()
    };
    let line = Painter::default().line_height(&tree.elements[1], &Texts::default()) as u32;
    [first(0, line), first(line, 2 * line)]
}

#[test]
fn text_follows_the_picture_in_a_list_without_miniconwidth() {
    // The icon is 3 pixels wide; a row without icon starts at the edge (`edge` is the glyph's own
    // bearing).
    let [with, edge] = text_starts("minicon-none", "");
    assert_eq!(with - edge, 3);
    // A slot, even one smaller than the picture, is the text's left edge in every row.
    for (name, slot, width) in [("six", "6", 6), ("two", "2", 2), ("zero", "0", 3)] {
        let [with, without] = text_starts(name, &format!("miniconwidth={slot}\n"));
        assert_eq!(with - edge, width, "{name}");
        assert_eq!(without - edge, if width == 3 { 0 } else { width }, "{name}");
    }
}

#[test]
fn a_still_picture_of_a_list_without_miniconwidth_is_centred_and_keyed_out() {
    // 3 x 1 pixels: magenta (the key, top left), red, red.
    let mut tga = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 1, 0, 24, 0x20];
    tga.extend([255, 0, 255, 0, 0, 255, 0, 0, 255]);
    for (slot, keyed) in [("", true), ("miniconwidth=4\n", false)] {
        let root = format!(
            "[LayoutInfo]\nid=1\n{FULL}\
             [a]\ntype=UIListBox\nid=2\nx=0\ny=0\ndx=40\ndy=48\nborder=0\n\
             backcolor=0\nbackcolor=0\nbackcolor=0\n{slot}\
             [b]\ntype=UIImage\nid=3\nx=60\ny=40\nnormal=ui/k.tga\n"
        );
        let mut tree = tree("keyed", &root, &[("ui/k.tga".into(), tga.clone())]);
        show_all(&mut tree);
        let icon = tree.elements[2].look.normal;
        assert!(matches!(icon, Some(Picture::Image(_))));
        tree.elements[2].state |= HIDDEN;
        let Kind::ListBox(list) = &mut tree.elements[1].kind else {
            panic!("not a list");
        };
        list.rows.rows = vec![Row {
            text: b"H".to_vec(),
            icon,
            ..Row::default()
        }];
        let (mut painter, texts) = (Painter::default(), Texts::default());
        let frame = paint(&mut tree, &mut painter, &texts);
        let line = painter.line_height(&tree.elements[1], &texts) as u32;
        let y = if keyed { (line - 1) / 2 } else { 0 };
        assert_eq!(at(&frame, 1, y), [255, 0, 0], "{slot}");
        assert_eq!(
            at(&frame, 0, y),
            if keyed { [0, 0, 0] } else { [255, 0, 255] },
            "{slot}"
        );
    }
}

#[test]
fn a_transparent_list_skips_its_background_even_when_a_row_covers_the_top_left_pixel() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIListBox\nid=2\nx=4\ny=4\ndx=40\ndy=36\nborder=0\nbackcolor=0\nbackcolor=0\nbackcolor=255\n\
         transparent=1\nminiconwidth=6\nminiconheight=1\n\
         [b]\ntype=UIImage\nid=3\nx=60\ny=40\nanimation=ui/b/b\n"
    );
    let mut tree = tree("transparent-icon", &root, &animation("b"));
    show_all(&mut tree);
    let icon = tree.elements[2].look.animation[0];
    tree.elements[2].state |= HIDDEN;
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        panic!("not a list");
    };
    list.rows.rows = vec![Row {
        icon,
        ..Row::default()
    }];
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    assert_eq!(
        at(&frame, 4, 4),
        [255, 0, 0],
        "the icon covers the top left pixel"
    );
    assert_eq!(
        at(&frame, 43, 30),
        [0, 0, 0],
        "the background shows what is behind"
    );
}

#[test]
fn a_row_is_as_tall_as_its_wrapped_text_or_its_icon_and_spacing_goes_between_rows() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIListBox\nid=2\nx=0\ny=0\ndx=30\ndy=60\nspacing=3\nborder=0\nminiconwidth=4\n"
    );
    let mut tree = tree("heights", &root, &[]);
    show_all(&mut tree);
    let mut painter = Painter::default();
    let texts = Texts::default();
    let line = painter.line_height(&tree.elements[1], &texts);
    let row = |text: &str| Row {
        text: text.as_bytes().to_vec(),
        ..Row::default()
    };
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        panic!("not a list");
    };
    list.rows.rows = vec![row("a"), row("H H H H H H H H"), row("")];
    let Kind::ListBox(list) = &tree.elements[1].kind else {
        unreachable!();
    };
    let h = painter.row_heights(&tree.pictures, &tree.elements[1], list, &texts);
    assert_eq!(h.rows[0], line);
    assert!(
        h.rows[1] >= 2 * line && h.rows[1] % line == 0,
        "wraps: {h:?}"
    );
    // No text and no icon: no entry, no height.
    assert_eq!((h.rows[2], h.spacing, h.inner), (0, 3, 60));
}

#[test]
fn a_row_with_no_text_and_no_icon_has_no_height_even_in_a_list_with_a_slot() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIListBox\nid=2\nx=0\ny=0\ndx=30\ndy=60\nborder=0\nminiconwidth=4\nminiconheight=16\n"
    );
    let mut tree = tree("empty-row", &root, &[]);
    show_all(&mut tree);
    let row = |text: &str| Row {
        text: text.as_bytes().to_vec(),
        ..Row::default()
    };
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        panic!("not a list");
    };
    list.rows.rows = vec![row(""), row("a")];
    let Kind::ListBox(list) = &tree.elements[1].kind else {
        unreachable!();
    };
    let h =
        Painter::default().row_heights(&tree.pictures, &tree.elements[1], list, &Texts::default());
    assert_eq!(h.rows, [0, 16]);
}

/// A graph of the whole window (64 x 48) with small paddings, a range of 0 to 10 and bright colours.
fn graph_tree(name: &str, style: &str, points: &[(i32, i32)]) -> Tree {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [g]\ntype=UIGraph\nid=2\nx=0\ny=0\ndx=whole\ndy=whole\ngraphType={style}\n\
         backcolor=0\nbackcolor=0\nbackcolor=255\nVertPaddingPixels=2\nHorizPaddingPixels=2\n\
         XValLabelPadding=1\nNumYLabels=3\nForcedMinY=0\nForcedMaxY=10\nMaxBarWidth=6\nBarSpacing=1\n\
         DrawPointsLineGraph=1\nLineColor=255\nLineColor=0\nLineColor=0\n\
         BoxColor=255\nBoxColor=255\nBoxColor=0\nPointColor=255\nPointColor=255\nPointColor=255\n\
         AxisLineColor=0\nAxisLineColor=255\nAxisLineColor=0\nYLabelColorPos=255\nYLabelColorPos=0\n\
         YLabelColorPos=255\nYLabelColorNeg=0\nYLabelColorNeg=255\nYLabelColorNeg=255\n"
    );
    let mut tree = tree(name, &root, &[]);
    show_all(&mut tree);
    let Kind::Graph(g) = &mut tree.elements[1].kind else {
        panic!("not a graph");
    };
    g.points = points
        .iter()
        .map(|&(x, y)| crate::ui::graph::Point {
            x,
            y,
            label: b"m".to_vec(),
        })
        .collect();
    tree
}

const LINE: [u8; 3] = [255, 0, 0];
const BOX: [u8; 3] = [255, 255, 0];
const AXIS: [u8; 3] = [0, 255, 0];
const DOT: [u8; 3] = [255, 255, 255];

#[test]
fn a_graph_fills_its_background_and_draws_the_axes_and_nothing_else_without_points() {
    let mut tree = graph_tree("graph-empty", "l", &[]);
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    assert_eq!(at(&frame, 63, 0), [0, 0, 255], "the background");
    assert!(count(&frame, AXIS) > 40, "the two axes");
    assert_eq!(
        [count(&frame, LINE), count(&frame, BOX), count(&frame, DOT)],
        [0; 3]
    );
}

#[test]
fn a_line_graph_draws_dots_and_the_line_between_them() {
    let mut tree = graph_tree("graph-line", "l", &[(0, 2), (1, 8), (2, 5)]);
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    assert!(count(&frame, LINE) > 10, "the line");
    // Three dots of a 7 x 7 disc.
    assert!(count(&frame, DOT) >= 3 * 30, "{}", count(&frame, DOT));
    assert_eq!(count(&frame, BOX), 0, "no bars");
}

#[test]
fn a_bar_graph_draws_a_box_for_each_point_and_no_line() {
    let mut tree = graph_tree("graph-bar", "b", &[(0, 4), (1, 10), (2, 0)]);
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    assert!(count(&frame, BOX) > 20, "{}", count(&frame, BOX));
    assert_eq!([count(&frame, LINE), count(&frame, DOT)], [0, 0]);
    // Switching the style on the same points draws the line instead.
    let Kind::Graph(g) = &mut tree.elements[1].kind else {
        unreachable!();
    };
    g.style = crate::ui::graph::Style::Line;
    tree.elements[1].state |= DIRTY;
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    assert_eq!(count(&frame, BOX), 0);
    assert!(count(&frame, LINE) > 0);
}

#[test]
fn the_x_labels_of_a_bar_graph_sit_where_those_of_a_line_graph_do() {
    let points = [(0, 4), (1, 10), (2, 0)];
    let strip = |style: &str| {
        let mut tree = graph_tree("graph-x-labels", style, &points);
        let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
        // The black pixels of the label row (the labels' colour; dots and bars are not black).
        (36..48)
            .flat_map(|y| (0..64).map(move |x| (x, y)))
            .filter(|&(x, y)| at(&frame, x, y) == [0, 0, 0])
            .collect::<Vec<_>>()
    };
    let (bars, line) = (strip("b"), strip("l"));
    assert!(!bars.is_empty(), "labels are drawn");
    assert!(bars == line, "{bars:?} {line:?}");
}

#[test]
fn the_labels_below_zero_take_the_negative_colour_and_the_others_the_positive_one() {
    let neg = rgb(text_color([0, 255, 255]));
    let pos = rgb(text_color([255, 0, 255]));
    let mut tree = graph_tree("graph-labels", "l", &[(0, 5)]);
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    assert!(count(&frame, pos) > 5, "positive labels");
    assert_eq!(count(&frame, neg), 0);
    // A graph with a free bottom and a point below zero has negative labels.
    let mut tree = graph_tree("graph-labels-neg", "l", &[(0, -50)]);
    let Kind::Graph(g) = &mut tree.elements[1].kind else {
        unreachable!();
    };
    g.forced_min = -1;
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    assert!(count(&frame, neg) > 5, "negative labels");
}

#[test]
fn a_point_label_is_red_at_zero_or_below_and_green_above() {
    let green = [10, 200, 10];
    let neg = rgb(text_color([0, 255, 255]));
    for (value, expect_green) in [(5, true), (0, false), (-3, false)] {
        let mut tree = graph_tree("graph-point-label", "l", &[(0, value)]);
        let Kind::Graph(g) = &mut tree.elements[1].kind else {
            unreachable!();
        };
        g.point_label = true;
        g.point_label_color = green;
        g.forced_min = -10;
        let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
        let (greens, reds) = (count(&frame, rgb(text_color(green))), count(&frame, neg));
        assert_eq!(greens > 0, expect_green, "{value}: {greens}");
        assert!(expect_green || reds > 0, "{value}: no negative label");
    }
}

#[test]
fn a_point_label_is_pulled_in_from_the_edges() {
    let mut prev = (0, 0);
    // Right: x + w > r + 10 puts it at r + 10 - w.
    assert_eq!(
        graph::label_spot((200, 50), 20, 10, (0, 0, 100), &mut prev),
        (90, 50)
    );
    // Left: x - w < l - 10 puts it at l - 10 + w.
    prev = (0, 0);
    assert_eq!(
        graph::label_spot((0, 50), 20, 10, (30, 0, 100), &mut prev),
        (40, 50)
    );
}

#[test]
fn a_label_that_meets_the_previous_one_moves_one_line_up() {
    let mut prev = (0, 0);
    assert_eq!(
        graph::label_spot((50, 60), 10, 10, (0, 0, 200), &mut prev),
        (50, 60)
    );
    assert_eq!(prev, (60, 60));
    // Close in x (55 - 10 < 60) and in y: one line above the previous, then the next climbs again.
    assert_eq!(
        graph::label_spot((55, 62), 10, 10, (0, 0, 200), &mut prev),
        (55, 49)
    );
    assert_eq!(
        graph::label_spot((58, 52), 10, 10, (0, 0, 200), &mut prev),
        (58, 38)
    );
    // Far in x, or more than a line away in y: not moved.
    assert_eq!(
        graph::label_spot((150, 40), 10, 10, (0, 0, 200), &mut prev),
        (150, 40)
    );
    assert_eq!(
        graph::label_spot((150, 100), 10, 10, (0, 0, 200), &mut prev),
        (150, 100)
    );
}

#[test]
fn a_label_is_kept_below_the_top_even_after_a_move_up() {
    let mut prev = (0, 0);
    assert_eq!(
        graph::label_spot((50, 3), 10, 10, (0, 0, 200), &mut prev),
        (50, 10)
    );
    // The overlap would put it at -1; the top clamp wins.
    assert_eq!(
        graph::label_spot((52, 12), 10, 10, (0, 0, 200), &mut prev),
        (52, 10)
    );
}

#[test]
fn placing_labels_never_overflows() {
    for v in [i32::MIN, -1, 0, 1, i32::MAX] {
        let mut prev = (v, v);
        let _ = graph::label_spot((v, v), v, v, (v, v, v), &mut prev);
    }
}

#[test]
fn a_graph_of_any_size_or_with_far_points_draws_without_panicking() {
    for points in [
        vec![(0, i32::MAX), (1, i32::MIN)],
        vec![(i32::MIN, 1), (i32::MAX, 1)],
        vec![(0, 0); 500],
    ] {
        let mut tree = graph_tree("graph-wild", "l", &points);
        let _ = paint(&mut tree, &mut Painter::default(), &Texts::default());
        let Kind::Graph(g) = &mut tree.elements[1].kind else {
            unreachable!();
        };
        g.style = crate::ui::graph::Style::Bar;
        g.y_is_money = true;
        tree.elements[1].state |= DIRTY;
        let _ = paint(&mut tree, &mut Painter::default(), &Texts::default());
    }
}

#[test]
fn a_row_with_cells_draws_each_where_its_column_key_puts_it_in_its_colour() {
    let root = format!(
        "[LayoutInfo]\nid=1\n{FULL}\
         [a]\ntype=UIListBox\nid=2\nx=0\ny=0\ndx=64\ndy=24\nbackcolor=0\nbackcolor=0\nbackcolor=0\n\
         forecolor=255\nforecolor=255\nforecolor=255\ncolumn=0\ncolumn=0\ncolumn=20\ncolumn=40\n"
    );
    let mut tree = tree("cells", &root, &[]);
    show_all(&mut tree);
    let cell = |text: &str, color| crate::ui::widgets::Cell {
        text: text.as_bytes().to_vec(),
        color,
        justify: crate::text::Justify::Left,
    };
    let Kind::ListBox(list) = &mut tree.elements[1].kind else {
        panic!("not a list");
    };
    list.rows.rows = vec![Row {
        text: b"H".to_vec(),
        cells: vec![cell("H", Some([255, 0, 0])), cell("H", None)],
        ..Row::default()
    }];
    let frame = paint(&mut tree, &mut Painter::default(), &Texts::default());
    let white = rgb(text_color([255, 255, 255]));
    let red = rgb(text_color([255, 0, 0]));
    let columns = |c: [u8; 3], from: u32, to: u32| {
        (0..12u32)
            .flat_map(|y| (from..to).map(move |x| (x, y)))
            .filter(|&(x, y)| at(&frame, x, y) == c)
            .count()
    };
    // The first text is the row's own colour in the first column, the second cell is red in the
    // second, the third has no colour of its own and takes the row's.
    assert!(columns(white, 0, 20) > 3, "first");
    assert!(columns(red, 20, 40) > 3, "second");
    assert_eq!(columns(red, 0, 20) + columns(red, 40, 64), 0);
    assert!(columns(white, 40, 64) > 3, "third");
    assert_eq!(columns(white, 20, 40), 0);
}
