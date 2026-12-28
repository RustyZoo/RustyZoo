//! scratch
use super::*;

fn save(fb: &Framebuffer, name: &str) {
    let dir = std::env::var("SHOTS").unwrap_or_default();
    if dir.is_empty() {
        return;
    }
    let f = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
    rustyzoo::sprite::write_png(fb, std::io::BufWriter::new(f)).unwrap();
}

#[test]
fn shots() {
    let mut fonts = Fonts::new();
    for fr in [false, true] {
        let mut state = tests_state(true, [true, true]);
        state.french = fr;
        state.report = true;
        let (n, extra) = (state.asked().len(), state.extra());
        let mut fb = Framebuffer::new(960, (height(n, extra) * 2) as u32);
        paint(&mut fb, &mut fonts, &state);
        save(&fb, if fr { "first-fr" } else { "first-en" });
    }
}
