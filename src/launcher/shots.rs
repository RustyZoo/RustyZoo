//! scratch
use super::*;
use std::io::Write;

fn save(fb: &Framebuffer, name: &str) {
    let dir = std::env::var("SHOTS").unwrap_or_default();
    if dir.is_empty() {
        return;
    }
    let f = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
    rustyzoo::sprite::write_png(fb, std::io::BufWriter::new(f)).unwrap();
}

fn zip(name: &str) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.start_file(name, zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(b"x").unwrap();
    z.finish().unwrap().into_inner()
}

fn shot(state: &State, name: &str, width: u32) {
    let mut fonts = Fonts::new();
    let (n, extra) = (state.asked().len(), state.extra());
    let h = height(n, extra);
    let mut fb = Framebuffer::new(width, (h as u32 * width).div_ceil(W as u32));
    paint(&mut fb, &mut fonts, state);
    save(&fb, name);
}

#[test]
fn shots() {
    let base = std::env::temp_dir().join(format!("rz-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (mods, user, empty) = (base.join("Mods"), base.join("user"), base.join("none"));
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(mods.join("Safari Pack.ztd"), zip("a.ai")).unwrap();
    std::fs::write(mods.join("Winter Animals.zip"), zip("b.ai")).unwrap();
    std::fs::write(
        mods.join("Old Lions.ztd"),
        b"this is not a zip file at all, just text",
    )
    .unwrap();
    std::fs::create_dir_all(mods.join("Big Tanks/animals")).unwrap();
    std::fs::write(mods.join("Blue Zebras.ztd"), zip("c.ai")).unwrap();
    rustyzoo::userdir::save(
        &user,
        "RustyZoo",
        "mods",
        "+Safari Pack.ztd|+Winter Animals.zip|+Old Lions.ztd|-Big Tanks|+Blue Zebras.ztd",
    )
    .unwrap();
    for fr in [false, true] {
        let tag = if fr { "fr" } else { "en" };
        let mut state = tests_state(true, [true, true]);
        state.french = fr;
        state.report = true;
        shot(&state, &format!("first-{tag}"), 960);
        state.mods = Some(modpage::Page::open(Some(mods.clone()), Some(user.clone())));
        shot(&state, &format!("list-{tag}"), 960);
        state.mods = Some(modpage::Page::open(Some(empty.clone()), Some(user.clone())));
        shot(&state, &format!("empty-{tag}"), 960);
        let mut short = tests_state(true, [false, false]);
        short.french = fr;
        short.mods = Some(modpage::Page::open(Some(mods.clone()), Some(user.clone())));
        shot(&short, &format!("list-short-{tag}"), 960);
    }
    // The question before Remove, in French, and a phone.
    let mut state = tests_state(true, [true, true]);
    state.french = true;
    let mut page = modpage::Page::open(Some(mods.clone()), Some(user.clone()));
    page.change(modpage::ModHit::Remove(2));
    state.mods = Some(page);
    shot(&state, "remove-fr", 960);
    let mut page = modpage::Page::open(Some(mods.clone()), Some(user.clone()));
    let other = base.join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("Safari Pack.ztd"), zip("z.ai")).unwrap();
    page.dropped(other.join("Safari Pack.ztd").to_str().unwrap());
    page.tick();
    state.mods = Some(page);
    shot(&state, "replace-fr", 960);
    state.mods = Some(modpage::Page::open(Some(mods.clone()), Some(user.clone())));
    let (aw, ah) = (1170u32, 2532u32);
    let (n, extra) = (state.asked().len(), state.extra());
    let lay = layout::layout((0, 0, aw, ah), height(n, extra));
    let mut fb = Framebuffer::new(lay.picture.0, lay.picture.1);
    let mut fonts = Fonts::new();
    paint(&mut fb, &mut fonts, &state);
    let mut phone = Framebuffer::new(aw, ah);
    for p in phone.pixels.chunks_exact_mut(4) {
        p.copy_from_slice(&[WOOD[0][0], WOOD[0][1], WOOD[0][2], 255]);
    }
    let (x, y, w, h) = lay.to;
    for row in 0..h.min(fb.height) {
        let from = (row * fb.width) as usize * 4;
        let to = ((y + row) * aw + x) as usize * 4;
        let w = w.min(fb.width) as usize * 4;
        phone.pixels[to..to + w].copy_from_slice(&fb.pixels[from..from + w]);
    }
    save(&phone, "list-phone-fr");
    let _ = std::fs::remove_dir_all(&base);
}
