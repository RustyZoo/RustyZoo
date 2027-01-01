//! `make-ani` through the program: pictures in, an animation set out that `render-ani` draws back.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("make-ani-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
    let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(rgba)
        .unwrap();
}

fn read_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()))
        .read_info()
        .unwrap();
    let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buffer).unwrap();
    (
        info.width,
        info.height,
        buffer[..info.buffer_size()].to_vec(),
    )
}

fn run(words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rustyzoo"))
        .args(words)
        .env("SDL_VIDEO_DRIVER", "dummy")
        .env_remove("ZT_DATA_DIR")
        .output()
        .unwrap()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// A 3 x 2 picture: red, green, clear / clear, blue, red.
const PICTURE: [u8; 24] = [
    255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 255, 255, 255, 0, 0, 255,
];

#[test]
fn a_set_made_from_a_picture_is_drawn_back_by_render_ani() {
    let root = folder("roundtrip");
    let (pictures, out, drawn) = (root.join("pictures"), root.join("mod"), root.join("drawn"));
    std::fs::create_dir_all(&pictures).unwrap();
    write_png(&pictures.join("all.png"), 3, 2, &PICTURE);
    std::fs::write(pictures.join("notes.txt"), "not a picture").unwrap();
    let made = run(&[
        "make-ani",
        pictures.to_str().unwrap(),
        out.to_str().unwrap(),
        "--name",
        "objects/pot/idle",
        "--delay",
        "90",
        "--anchor",
        "1,1",
    ]);
    assert!(made.status.success(), "{}", err(&made));
    for file in ["idle.ani", "N", "idle.pal"] {
        assert!(out.join("objects/pot/idle").join(file).is_file(), "{file}");
    }
    // The folder is a game folder for the draw: it needs only its `zoo.ini`.
    std::fs::write(out.join("zoo.ini"), "[resource]\npath=.\n").unwrap();
    let rendered = run(&[
        "--data",
        out.to_str().unwrap(),
        "render-ani",
        "objects/pot/idle/idle.ani",
        drawn.to_str().unwrap(),
    ]);
    assert!(rendered.status.success(), "{}", err(&rendered));
    // The canvas holds the box with the anchor at (reach, top): 2 and 1 here, so the picture
    // starts at column 1, row 0.
    let (width, height, pixels) = read_png(&drawn.join("dir0-N.png"));
    assert_eq!((width, height), (5, 2));
    let at = |x: usize, y: usize| pixels[(y * 5 + x) * 4..(y * 5 + x) * 4 + 4].to_vec();
    assert_eq!(at(1, 0), [255, 0, 0, 255]);
    assert_eq!(at(2, 0), [0, 255, 0, 255]);
    assert_eq!(at(3, 0), [0, 0, 0, 0]);
    assert_eq!(at(1, 1), [0, 0, 0, 0]);
    assert_eq!(at(2, 1), [0, 0, 255, 255]);
    assert_eq!(at(3, 1), [255, 0, 0, 255]);
    assert_eq!(pixels.chunks(4).filter(|p| p[3] == 255).count(), 4);

    // The folder of the set is not empty any more: nothing is overwritten. A second set of the
    // same mod goes beside the first.
    let make = |name: &str| {
        let (pictures, out) = (pictures.to_str().unwrap(), out.to_str().unwrap());
        run(&["make-ani", pictures, out, "--name", name])
    };
    let again = make("objects/pot/idle");
    assert_eq!(again.status.code(), Some(1));
    assert!(err(&again).contains("not empty"), "{}", err(&again));
    let icon = make("objects/pot/icon");
    assert!(icon.status.success(), "{}", err(&icon));
    assert!(out.join("objects/pot/icon/icon.ani").is_file());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn bad_pictures_and_flags_are_refused_with_a_message_and_write_nothing() {
    let root = folder("refused");
    let (pictures, out) = (root.join("pictures"), root.join("mod"));
    std::fs::create_dir_all(&pictures).unwrap();
    let make = |extra: &[&str]| {
        let mut words = vec![
            "make-ani",
            pictures.to_str().unwrap(),
            out.to_str().unwrap(),
        ];
        words.extend(["--name", "objects/pot/idle"]);
        words.extend(extra);
        run(&words)
    };
    // No picture at all, and a name that is not one of a picture.
    let none = make(&[]);
    assert_eq!(none.status.code(), Some(1));
    assert!(err(&none).contains("no .png picture"), "{}", err(&none));
    write_png(&pictures.join("flower.png"), 3, 2, &PICTURE);
    let named = make(&[]);
    assert_eq!(named.status.code(), Some(1));
    assert!(
        err(&named).contains("flower.png: not a picture name"),
        "{}",
        err(&named)
    );
    std::fs::remove_file(pictures.join("flower.png")).unwrap();
    // A file that is no PNG.
    std::fs::write(pictures.join("all.png"), "not a png").unwrap();
    let broken = make(&[]);
    assert_eq!(broken.status.code(), Some(1));
    assert!(err(&broken).contains("all.png:"), "{}", err(&broken));
    write_png(&pictures.join("all.png"), 3, 2, &PICTURE);
    // A path that is too long for the original.
    let long = run(&[
        "make-ani",
        pictures.to_str().unwrap(),
        out.to_str().unwrap(),
        "--name",
        &format!("objects/{}/idle", "x".repeat(60)),
    ]);
    assert_eq!(long.status.code(), Some(1));
    assert!(err(&long).contains("63"), "{}", err(&long));
    // The flags: no value, no name, a delay that is 0, negative, text or too large, a bad anchor.
    for flags in [
        &["--delay"][..],
        &["--delay", "0"],
        &["--delay", "-5"],
        &["--delay", "x"],
        &["--delay", "4294967296"],
        &["--anchor", "3"],
        &["--anchor", "a,b"],
        &["--anchor", "1,99999"],
        &["--wat", "1"],
    ] {
        let o = make(flags);
        assert!(!o.status.success(), "{flags:?}");
    }
    let nameless = run(&[
        "make-ani",
        pictures.to_str().unwrap(),
        out.to_str().unwrap(),
    ]);
    assert_eq!(nameless.status.code(), Some(2));
    assert!(!out.exists(), "a refused run leaves no folder");
    // A delay at the top of the range goes through.
    assert!(make(&["--delay", "4294967295"]).status.success());
    let _ = std::fs::remove_dir_all(&root);
}
