use super::*;
use crate::anim::{AnimSet, Animation};
use crate::fixtures::Install;
use crate::sprite::screen;
use crate::vfs::Vfs;

const NAME: &str = "objects/barrel/idle";

/// A picture from rows of characters: `.` is transparent, any other character a colour of
/// `colors` (the colour of the character `c` is `colors[c - 'a']`).
fn picture(rows: &[&str]) -> Framebuffer {
    let colors = [
        [255, 0, 0],
        [0, 255, 0],
        [0, 0, 255],
        [255, 255, 0],
        [255, 0, 255],
    ];
    let mut image = Framebuffer::new(rows[0].len() as u32, rows.len() as u32);
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.bytes().enumerate() {
            if c != b'.' {
                let [r, g, b] = colors[usize::from(c - b'a')];
                let at = (y * image.width as usize + x) * 4;
                image.pixels[at..at + 4].copy_from_slice(&[r, g, b, 255]);
            }
        }
    }
    image
}

fn named(stem: &str, picture: Framebuffer) -> Picture {
    (stem.to_string(), picture)
}

fn make(pictures: &[Picture]) -> Vec<(String, Vec<u8>)> {
    make_ani(NAME, pictures, 83, None).unwrap()
}

fn fails(pictures: &[Picture]) -> String {
    make_ani(NAME, pictures, 83, None).unwrap_err().to_string()
}

/// The set read back through the engine's loader.
fn read_back(files: &[(String, Vec<u8>)]) -> Animation {
    let members: Vec<(&str, Vec<u8>)> = files.iter().map(|(m, b)| (&m[..], b.clone())).collect();
    let install = Install::new("make-ani", &members);
    let vfs = Vfs::open(&install.0).unwrap();
    let set = AnimSet::load(&vfs, &format!("{NAME}/idle.ani")).unwrap();
    let animation = Animation::open(&vfs, set).unwrap_or_else(|(e, _)| panic!("{e}"));
    assert_eq!(animation.warning, None);
    animation
}

/// What drawing the animation puts on a canvas of the size of `like`, the anchor at `anchor`.
fn drawn(
    animation: &Animation,
    direction: u8,
    frame: usize,
    like: &Framebuffer,
    anchor: (i32, i32),
) -> Framebuffer {
    let mut canvas = Framebuffer::new(like.width, like.height);
    animation.draw(
        animation.view(direction),
        frame,
        &mut canvas,
        anchor.0,
        anchor.1,
    );
    canvas
}

/// `picture` as drawing shows it: opaque pixels at the 16 bit screen colour, others clear.
fn shown(picture: &Framebuffer) -> Framebuffer {
    let mut out = Framebuffer::new(picture.width, picture.height);
    for (to, from) in out
        .pixels
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(picture.pixels.as_chunks::<4>().0)
    {
        if from[3] >= OPAQUE {
            let [r, g, b] = screen([from[0], from[1], from[2]]);
            *to = [r, g, b, 255];
        }
    }
    out
}

fn same(
    animation: &Animation,
    direction: u8,
    frame: usize,
    source: &Framebuffer,
    anchor: (i32, i32),
) {
    let got = drawn(animation, direction, frame, source, anchor);
    assert!(
        got.pixels == shown(source).pixels,
        "direction {direction} frame {frame}"
    );
}

#[test]
fn one_picture_for_all_directions_comes_back() {
    let barrel = picture(&["..ab..", ".abba.", "ab..ba", "..cc.."]);
    let files = make(&[named("all", barrel.clone())]);
    let paths: Vec<&str> = files.iter().map(|f| &f.0[..]).collect();
    assert_eq!(
        paths,
        [
            "objects/barrel/idle/idle.ani",
            "objects/barrel/idle/N",
            "objects/barrel/idle/idle.pal"
        ]
    );
    let anchor = default_anchor(6, 4);
    assert_eq!(anchor, (3, -12));
    let animation = read_back(&files);
    assert_eq!(animation.sprites.len(), 1);
    assert_eq!(animation.sprites[0].0.delay_ms, 83);
    assert_eq!(
        animation.sprites[0].0.palette,
        "objects/barrel/idle/idle.pal"
    );
    for direction in 0..5 {
        same(&animation, direction, 0, &barrel, anchor);
    }
    // The frame is cut to the pixels: columns 0 to 5, rows 0 to 3 here, and the box follows.
    let frame = &animation.sprites[0].0.frames[0];
    assert_eq!((frame.width, frame.height), (6, 4));
    assert_eq!((frame.x_offset, frame.y_offset), (3, -12));
    let set = &animation.set;
    assert_eq!(
        [set.x0, set.y0, set.x1, set.y1],
        animation.extents().unwrap()
    );
    assert_eq!([set.x0, set.y0, set.x1, set.y1], [-3, 12, 3, 16]);
}

#[test]
fn the_anchor_flag_moves_the_picture_and_the_frame_is_cut() {
    let small = picture(&["....", ".ab.", "....", "...."]);
    let files = make_ani(NAME, &[named("all", small.clone())], 1, Some((2, 3))).unwrap();
    let animation = read_back(&files);
    let frame = &animation.sprites[0].0.frames[0];
    assert_eq!((frame.width, frame.height), (2, 1));
    assert_eq!((frame.x_offset, frame.y_offset), (1, 2));
    same(&animation, 0, 0, &small, (2, 3));
    // An anchor that no offset can hold is refused.
    let far = make_ani(NAME, &[named("all", small)], 1, Some((40000, 0)));
    assert!(far.unwrap_err().to_string().contains("anchor"));
}

#[test]
fn five_directions_and_several_frames_come_back() {
    let mut pictures = Vec::new();
    let mut sources = Vec::new();
    for (direction, name) in DIRECTIONS.iter().enumerate().take(5) {
        for frame in 0..3usize {
            let c = (b'a' + ((direction + frame) % 4) as u8) as char;
            let rows: Vec<String> = (0..3)
                .map(|y| {
                    (0..4)
                        .map(|x| if (x + y + frame) % 3 == 0 { '.' } else { c })
                        .collect()
                })
                .collect();
            let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
            let stem = match frame {
                0 => format!("dir{direction}-{name}"),
                n => format!("dir{direction}-{name}-{n}"),
            };
            sources.push((direction as u8, frame, picture(&rows)));
            pictures.push(named(&stem, sources.last().unwrap().2.clone()));
        }
    }
    let files = make_ani(NAME, &pictures, 4_000_000_000, Some((1, 1))).unwrap();
    assert_eq!(files.len(), 7);
    let animation = read_back(&files);
    assert_eq!(animation.sprites.len(), 5);
    for (direction, frame, source) in &sources {
        same(&animation, *direction, *frame, source, (1, 1));
        let sprite = &animation.sprites[usize::from(*direction)].0;
        assert_eq!((sprite.frames.len(), sprite.delay_ms), (3, 4_000_000_000));
    }
}

#[test]
fn four_directions_make_the_four_view_set() {
    let pictures: Vec<Picture> = [
        (1, "NE", "a"),
        (3, "SE", "b"),
        (5, "SW", "c"),
        (7, "NW", "d"),
    ]
    .iter()
    .map(|&(k, name, row)| {
        named(
            &format!("dir{k}-{name}"),
            picture(&[&format!("{row}.{row}")]),
        )
    })
    .collect();
    let files = make(&pictures);
    let ani = String::from_utf8(files[0].1.clone()).unwrap();
    let entries: Vec<&str> = ani.lines().filter(|l| l.starts_with("animation")).collect();
    assert_eq!(
        entries,
        [
            "animation = NE",
            "animation = SE",
            "animation = SW",
            "animation = NW"
        ]
    );
    let animation = read_back(&files);
    // A four-view set has no mirrored view: the screen direction u uses entry u / 2.
    for (u, source) in [(1, 0), (3, 1), (5, 2), (7, 3)] {
        same(&animation, u, 0, &pictures[source].1, default_anchor(3, 1));
    }
}

#[test]
fn runs_gaps_and_empty_rows_come_back() {
    // Row 0 is 700 pixels of one run, row 1 is empty, row 2 has two pixels 599 apart, row 3
    // alternates a few pixels, row 4 has a gap of exactly 255 before its pixel.
    let (w, h) = (700usize, 5usize);
    let mut image = Framebuffer::new(w as u32, h as u32);
    let mut put = |x: usize, y: usize, rgb: [u8; 3]| {
        let at = (y * w + x) * 4;
        image.pixels[at..at + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    };
    (0..w).for_each(|x| put(x, 0, [255, 0, 0]));
    put(0, 2, [0, 255, 0]);
    put(599, 2, [0, 0, 255]);
    for x in (0..20).step_by(2) {
        put(x, 3, [255, 255, 0]);
    }
    put(255, 4, [0, 255, 0]);
    let files = make(&[named("all", image.clone())]);
    let animation = read_back(&files);
    same(&animation, 0, 0, &image, default_anchor(700, 5));
    let frame = &animation.sprites[0].0.frames[0];
    assert_eq!((frame.width, frame.height), (700, 5));
}

#[test]
fn a_transparent_picture_and_a_one_pixel_picture() {
    let clear = Framebuffer::new(3, 2);
    let animation = read_back(&make(&[named("all", clear)]));
    let frame = &animation.sprites[0].0.frames[0];
    assert_eq!((frame.width, frame.height), (0, 0));
    assert_eq!(animation.extents(), Some([0, 0, 0, 0]));

    let one = picture(&["c"]);
    let animation = read_back(&make(&[named("all", one.clone())]));
    same(&animation, 0, 0, &one, default_anchor(1, 1));
    let frame = &animation.sprites[0].0.frames[0];
    assert_eq!((frame.x_offset, frame.y_offset), (0, -15));
}

#[test]
fn a_pixel_is_opaque_from_half_alpha() {
    let mut image = Framebuffer::new(2, 1);
    image
        .pixels
        .copy_from_slice(&[255, 0, 0, 127, 0, 255, 0, 128]);
    let animation = read_back(&make(&[named("all", image)]));
    let frame = &animation.sprites[0].0.frames[0];
    assert_eq!((frame.width, frame.x_offset), (1, 0));
    // The colour is that of the opaque pixel, and the translucent one has none.
    assert_eq!(animation.sprites[0].1.len(), 2);
    assert_eq!(animation.sprites[0].1.color(1), Some([0, 255, 0, 255]));
}

/// A picture of `count` different colours in one row.
fn colourful(count: usize) -> Framebuffer {
    let mut image = Framebuffer::new(count as u32, 1);
    for (x, pixel) in image.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        pixel.copy_from_slice(&[x as u8, (x >> 8) as u8, 7, 255]);
    }
    image
}

#[test]
fn the_palette_keeps_255_colours_and_more_is_refused() {
    let files = make(&[named("all", colourful(255))]);
    let animation = read_back(&files);
    assert_eq!(animation.sprites[0].1.len(), 256);
    assert!(animation.sprites[0].1.zero_is_transparent());
    let message = fails(&[named("all", colourful(256))]);
    assert_eq!(
        message,
        "the pictures have 256 colours, at most 255 are kept: reduce them in your paint program"
    );
    let message = fails(&[named("all", colourful(1000))]);
    assert!(
        message.contains("1000 colours") && !message.contains("  "),
        "{message}"
    );
    // The colours of all the pictures count together.
    let (a, mut b) = (colourful(150), colourful(150));
    b.pixels
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(|p| p[2] = 8);
    let message = fails(&[named("all", a), named("all-1", b)]);
    assert!(message.contains("300 colours"), "{message}");
}

#[test]
fn a_row_of_more_than_255_runs_is_refused() {
    let mut image = Framebuffer::new(600, 1);
    for x in (0..600).step_by(2) {
        image.pixels[x * 4..x * 4 + 4].copy_from_slice(&[255, 0, 0, 255]);
    }
    assert!(fails(&[named("all", image)]).contains("300 runs"));
}

#[test]
fn the_name_and_its_path_are_checked() {
    let all = [named("all", picture(&["a"]))];
    for bad in [
        "",
        "objects",
        "a/b/c/d/e",
        "objects//idle",
        "../x/y",
        "a/b c/d",
        "a/b.ani/c",
        "a/b/é",
    ] {
        let message = make_ani(bad, &all, 1, None).unwrap_err().to_string();
        assert!(message.contains("2 to 4 parts"), "{bad}: {message}");
    }
    assert!(make_ani("a/b", &all, 1, None).is_ok());
    // 63 characters for the path of the `.ani` file: `<name>/<last>.ani`.
    let path = |name: &str| format!("{name}/{}.ani", name.rsplit('/').next().unwrap()).len();
    let (ok, over) = (
        format!("objects/{}", "y".repeat((63 - "objects//.ani".len()) / 2)),
        format!(
            "objects/{}",
            "y".repeat((63 - "objects//.ani".len()) / 2 + 1)
        ),
    );
    assert!(
        path(&ok) <= 63 && path(&over) > 63,
        "{} {}",
        path(&ok),
        path(&over)
    );
    assert!(make_ani(&ok, &all, 1, None).is_ok());
    let message = make_ani(&over, &all, 1, None).unwrap_err().to_string();
    assert!(message.contains("63"), "{message}");
}

#[test]
fn the_pictures_must_make_a_set() {
    let p = || picture(&["a"]);
    for (stems, text) in [
        (vec!["lion"], "not a picture name"),
        (vec!["dir0-S"], "not a picture name"),
        (vec!["dir0-N-0"], "not a picture name"),
        (vec!["dir8-N"], "not a picture name"),
        (vec!["all", "ALL"], "twice"),
        (vec!["all", "dir0-N"], "do not make a set"),
        (vec!["dir0-N", "dir1-NE"], "do not make a set"),
        (
            vec![
                "dir0-N", "dir1-NE", "dir2-E", "dir3-SE", "dir4-S", "dir5-SW",
            ],
            "do not make a set",
        ),
        (vec!["all", "all-2"], "frame is missing"),
        (vec!["all-1"], "frame is missing"),
    ] {
        let pictures: Vec<Picture> = stems.iter().map(|s| named(s, p())).collect();
        let message = fails(&pictures);
        assert!(message.contains(text), "{stems:?}: {message}");
    }
    assert_eq!(fails(&[]), "no picture");
    // The same count of frames in every direction, and the same size everywhere.
    let mut five: Vec<Picture> = (0..5)
        .map(|k| named(&format!("dir{k}-{}", DIRECTIONS[k]), p()))
        .collect();
    five.push(named("dir3-SE-1", p()));
    assert!(fails(&five).contains("SE has 2 frames"));
    five.pop();
    five[2].1 = picture(&["aa"]);
    assert!(fails(&five).contains("is 2x1, not 1x1"));
    let huge = Framebuffer::new(MAX_DIMENSION as u32 + 1, 1);
    assert!(fails(&[named("all", huge)]).contains("larger than"));
    // The names ignore letter case.
    assert!(
        make_ani(
            NAME,
            &[
                named("Dir0-n", p()),
                named("DIR1-ne", p()),
                named("dir2-E", p()),
                named("dir3-se", p()),
                named("dir4-S", p())
            ],
            1,
            None
        )
        .is_ok()
    );
}
