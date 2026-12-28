//! The size of the game and of the window: the ini file's or the default, cut to the display, and
//! the whole factor between a pixel of the game and a pixel of the screen.

use rustyzoo::app::{Command, fitted_size};
use rustyzoo::config::Config;
use rustyzoo::profile::Profile;
use rustyzoo::timing::user_whole;

/// The window when the ini file does not say.
pub const DEFAULT_SIZE: (u32, u32) = (1024, 768);

/// `[user] screenwidth` and `screenheight`; the default if either is missing or not positive.
pub fn ini_size(ini: &Config) -> (u32, u32) {
    let side = |key| user_whole(ini, key).and_then(|n| u32::try_from(n).ok());
    match (side("screenwidth"), side("screenheight")) {
        (Some(w @ 1..), Some(h @ 1..)) => (w, h),
        _ => DEFAULT_SIZE,
    }
}

/// `[user] fullscreen`: the game starts in full screen when it is a number other than 0. Missing,
/// empty or not a number is windowed (the game's own value, when it is not 0 or 1, is not known).
pub fn ini_fullscreen(ini: &Config) -> bool {
    user_whole(ini, "fullscreen").is_some_and(|n| n != 0)
}

/// `size` cut down to the usable area of the display, in the same unit; an area of 0 means that
/// the system does not say, and cuts nothing.
pub fn clamp(size: (u32, u32), usable: (u32, u32)) -> (u32, u32) {
    let cut = |n: u32, max: u32| if max == 0 { n } else { n.min(max) };
    (cut(size.0, usable.0), cut(size.1, usable.1))
}

/// Whether the game size follows the output: the `fit_screen` switch of the profile.
pub fn follows(profile: Profile) -> bool {
    profile.on("fit_screen") == Some(true)
}

/// The interface scale of the enhanced profile: `[RustyZoo] uiScale` or `--ui-scale`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UiScale {
    /// The largest multiple of 0.25 (at least 1) that keeps the game at least 1024x768.
    Auto,
    /// The largest multiple of 0.25 (at least 1) that keeps the game at least 800x600.
    Max,
    /// A number from 1; it drops to the largest step of 0.25 that keeps the game at least 800x600.
    Fixed(f32),
}

pub use rustyzoo::profile::UI_SCALE_KEY;

impl std::fmt::Display for UiScale {
    /// The text of the setting.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            UiScale::Auto => f.write_str("auto"),
            UiScale::Max => f.write_str("max"),
            UiScale::Fixed(n) => write!(f, "{n}"),
        }
    }
}

impl std::str::FromStr for UiScale {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let text = text.trim();
        match text {
            "auto" => return Ok(UiScale::Auto),
            "max" => return Ok(UiScale::Max),
            _ => {}
        }
        match text.parse::<f32>() {
            Ok(n) if n.is_finite() && n >= 1.0 => Ok(UiScale::Fixed(n)),
            _ => Err(format!("not auto, max or a number from 1: {text:?}")),
        }
    }
}

/// The scale of a run: the flag, which must be valid, else the setting, else `auto`. A setting
/// that is not a scale is a warning, once, and counts as missing.
pub fn resolve(flag: Option<UiScale>, setting: Option<&str>) -> UiScale {
    flag.or_else(|| {
        setting?
            .parse()
            .map_err(|e| rustyzoo::sayln!("rustyzoo: warning: [RustyZoo] {UI_SCALE_KEY}: {e}"))
            .ok()
    })
    .unwrap_or(UiScale::Auto)
}

impl UiScale {
    /// The factor between a pixel of the game and a pixel of an output of `out` pixels.
    pub fn factor(self, out: (u32, u32)) -> f32 {
        // The largest step of 0.25, at least 1, that leaves `min` pixels of the game.
        let step = |min: (u64, u64)| {
            let q = (u64::from(out.0) * 4 / min.0).min(u64::from(out.1) * 4 / min.1);
            q.max(4) as f32 / 4.0
        };
        match self {
            UiScale::Auto => step((1024, 768)),
            UiScale::Max => step((800, 600)),
            UiScale::Fixed(s) if out.0 as f32 / s >= 800.0 && out.1 as f32 / s >= 600.0 => s,
            UiScale::Fixed(_) => step((800, 600)),
        }
    }
}

/// The height in points below which a screen is a phone's: the game cannot have 1 point to a pixel
/// there (it is at least 600 pixels high).
const COMPACT_POINTS: f32 = 600.0;

/// The scale to use on a screen of `area` pixels (the part the picture may use) at `density` pixels
/// to the point. `auto` aims at a game of 1024x768, which on a phone in landscape (under 600 points
/// high) makes the interface smaller than it has to be: there it is `max`, the largest interface
/// the 800x600 minimum allows. A number the player chose stays.
pub fn on_small_screen(ui: UiScale, area: (u32, u32), density: f32) -> UiScale {
    let density = if density.is_finite() && density > 0.0 {
        density
    } else {
        1.0
    };
    match ui {
        UiScale::Auto if (area.1 as f32 / density) < COMPACT_POINTS => UiScale::Max,
        other => other,
    }
}

/// The game size for an output of `out` pixels at the scale `scale`: the output divided by the
/// factor, from 800x600.
pub fn game_size(out: (u32, u32), scale: UiScale) -> (u32, u32) {
    let s = scale.factor(out);
    fitted_size(((out.0 as f32 / s) as u32, (out.1 as f32 / s) as u32))
}

/// The `size W H` command that makes the game follow an output of `out` pixels at `scale`, or
/// none when it already has that size. `asked` is the size last asked for, and is updated: a size
/// the window could not take is not asked again until the output changes.
pub fn follow(out: (u32, u32), scale: UiScale, asked: &mut (u32, u32)) -> Option<Command> {
    let want = game_size(out, scale);
    (want != std::mem::replace(asked, want)).then_some(Command::Size(want.0 as i32, want.1 as i32))
}

/// The whole factor `k` between a pixel of the game and a pixel of the screen, and the window
/// size in points that gives it. `scale` is the display scale (the content scale of the display
/// times its pixel density: 2 at 200% on Windows and X11, where `density` is 1 and the window
/// is in pixels, and on macOS and Wayland, where the content scale is 1, `density` is 2 and the
/// window is in points). So `k` is the same everywhere: the scale rounded, at least 1, and
/// reduced until the window fits in `usable` (points, 0 meaning unknown), never below 1. The
/// points are rounded up, so that at a fractional density the window has at least `k` times the
/// game in pixels however the system rounds them, and an odd pixel left over is a border.
pub fn plan(game: (u32, u32), scale: f32, density: f32, usable: (u32, u32)) -> (u32, (u32, u32)) {
    let density = if density > 0.0 { density } else { 1.0 };
    let fit = |n: u32, max: u32| match max {
        0 => u32::MAX,
        _ => ((max as f32 * density) / n.max(1) as f32) as u32,
    };
    let k = (scale.round() as u32)
        .min(fit(game.0, usable.0))
        .min(fit(game.1, usable.1))
        .max(1);
    let points = |n: u32| (n.saturating_mul(k) as f32 / density).ceil() as u32;
    (k, (points(game.0), points(game.1)))
}

/// The size in points of a small window (the launcher, the bug report form) that is `base` points
/// on a plain display. Where the window is in pixels (`density` 1: Windows and X11) it grows by the
/// content scale of the display, not beyond the usable area `usable` (0: not known) and keeping its
/// shape. Where it is in points of a high density display (`density` above 1: macOS, Wayland) the
/// pixel density already gives the size and `base` stays.
pub fn dialog_size(
    base: (u32, u32),
    content_scale: f32,
    density: f32,
    usable: (u32, u32),
) -> (u32, u32) {
    let scale = if content_scale.is_finite() && content_scale > 1.0 && density <= 1.0 {
        content_scale
    } else {
        return base;
    };
    let fit = |n: u32, max: u32| {
        if max == 0 {
            f32::MAX
        } else {
            max as f32 / n.max(1) as f32
        }
    };
    let k = scale.min(fit(base.0, usable.0)).min(fit(base.1, usable.1));
    let grown = |n: u32| ((n as f32 * k).floor() as u32).max(1);
    (grown(base.0), grown(base.1))
}

/// [`dialog_size`] for the display the window will open on (`None`: the system does not say).
pub(crate) fn dialog_size_on(
    display: Option<&sdl3::video::Display>,
    base: (u32, u32),
) -> (u32, u32) {
    let Some(display) = display else {
        return base;
    };
    let density = display.get_mode().map_or(1.0, |m| m.pixel_density);
    let scale = display.get_content_scale().unwrap_or(1.0);
    let usable = display
        .get_usable_bounds()
        .map_or((0, 0), |r| (r.width(), r.height()));
    dialog_size(base, scale, density, usable)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: UiScale = UiScale::Fixed(1.0);

    #[test]
    fn the_game_follows_the_output_in_enhanced_and_not_in_faithful() {
        assert!(follows(Profile::Enhanced) && !follows(Profile::Faithful));
        let mut asked = (1024, 768);
        // The output of a window or a display, once: the same size again asks nothing.
        assert_eq!(
            follow((3440, 1440), ONE, &mut asked),
            Some(Command::Size(3440, 1440))
        );
        assert_eq!(follow((3440, 1440), ONE, &mut asked), None);
        assert_eq!(
            follow((1920, 1080), ONE, &mut asked),
            Some(Command::Size(1920, 1080))
        );
        // Smaller than 800x600, missing or huge: clamped, and a clamped size is asked once.
        assert_eq!(
            follow((640, 480), ONE, &mut asked),
            Some(Command::Size(800, 600))
        );
        assert_eq!(follow((799, 1), ONE, &mut asked), None);
        assert_eq!(follow((0, 0), ONE, &mut asked), None);
        assert_eq!(
            follow((u32::MAX, 700), ONE, &mut asked),
            Some(Command::Size(8192, 700))
        );
        // The size asked is not asked again after a refused resize.
        assert_eq!(follow((u32::MAX, 700), ONE, &mut asked), None);
    }

    /// The factor and the game size at each output size: `auto` and a number that is too large.
    #[test]
    fn auto_is_the_largest_quarter_step_that_keeps_1024x768() {
        let auto = UiScale::Auto;
        // (output, factor, game size)
        for (out, s, game) in [
            ((3440, 1440), 1.75, (1965, 822)),
            ((3840, 2160), 2.75, (1396, 785)),
            ((1920, 1080), 1.25, (1536, 864)),
            ((2560, 1440), 1.75, (1462, 822)),
            ((1024, 768), 1.0, (1024, 768)),
            ((1280, 1024), 1.25, (1024, 819)),
            ((800, 600), 1.0, (800, 600)),
            ((640, 480), 1.0, (800, 600)),
            ((0, 0), 1.0, (800, 600)),
            ((5120, 2880), 3.75, (1365, 768)),
        ] {
            assert_eq!(auto.factor(out), s, "{out:?}");
            assert_eq!(game_size(out, auto), game, "{out:?}");
        }
        // A number that fits is kept, even when it is not a step of 0.25.
        assert_eq!(UiScale::Fixed(1.3).factor((3440, 1440)), 1.3);
        assert_eq!(game_size((3840, 2160), UiScale::Fixed(2.0)), (1920, 1080));
        // One that would leave less than 800x600 drops to the largest step that fits.
        assert_eq!(UiScale::Fixed(3.0).factor((1920, 1080)), 1.75);
        assert_eq!(UiScale::Fixed(2.0).factor((1440, 900)), 1.5);
        assert_eq!(UiScale::Fixed(8.0).factor((800, 600)), 1.0);
        assert_eq!(UiScale::Fixed(2.0).factor((640, 480)), 1.0);
        assert_eq!(UiScale::Fixed(1e30).factor((1920, 1080)), 1.75);
        assert_eq!(game_size((1920, 1080), UiScale::Fixed(3.0)), (1097, 617));
        assert_eq!(game_size((u32::MAX, u32::MAX), UiScale::Auto), (1024, 1024));
        // The bad values: not a number from 1 (a bad one is `auto`, see `resolve`).
        for bad in ["", "0", "-2", "0.99", "nan", "inf", "x", "1,5", "Auto"] {
            assert!(bad.parse::<UiScale>().is_err(), "{bad:?}");
        }
        for (text, want) in [
            ("auto", UiScale::Auto),
            (" 1.75 ", UiScale::Fixed(1.75)),
            ("1", UiScale::Fixed(1.0)),
            ("1e30", UiScale::Fixed(1e30)),
        ] {
            assert_eq!(text.parse(), Ok(want), "{text:?}");
        }
    }

    /// `max`: the largest quarter step that keeps 800x600; its text and that of the other scales.
    #[test]
    fn max_is_the_largest_quarter_step_that_keeps_800x600() {
        for (out, s, game) in [
            ((3440, 1440), 2.25, (1528, 640)),
            ((3840, 2160), 3.5, (1097, 617)),
            ((1920, 1080), 1.75, (1097, 617)),
            ((800, 600), 1.0, (800, 600)),
            ((640, 480), 1.0, (800, 600)),
            ((0, 0), 1.0, (800, 600)),
        ] {
            assert_eq!(UiScale::Max.factor(out), s, "{out:?}");
            assert_eq!(game_size(out, UiScale::Max), game, "{out:?}");
        }
        assert_eq!(UiScale::Max.factor((u32::MAX, u32::MAX)), 5368709.0);
        assert_eq!("max".parse(), Ok(UiScale::Max));
        assert!("Max".parse::<UiScale>().is_err());
        assert_eq!(resolve(None, Some("max")), UiScale::Max);
        let texts: Vec<String> = [UiScale::Auto, UiScale::Max, ONE, UiScale::Fixed(1.75)]
            .map(|s| s.to_string())
            .into();
        assert_eq!(texts, ["auto", "max", "1", "1.75"]);
    }

    #[test]
    fn the_flag_wins_over_the_setting_and_a_bad_setting_is_auto() {
        let (a, two) = (UiScale::Auto, UiScale::Fixed(2.0));
        assert_eq!(resolve(None, None), a);
        assert_eq!(resolve(None, Some("2")), two);
        assert_eq!(resolve(None, Some(" 2 ")), two);
        assert_eq!(resolve(Some(a), Some("2")), a);
        assert_eq!(resolve(Some(two), Some("auto")), two);
        assert_eq!(resolve(Some(two), Some("bad")), two);
        for bad in ["", "0", "-1", "0.5", "nan", "inf", "fast"] {
            assert_eq!(resolve(None, Some(bad)), a, "{bad:?}");
        }
    }

    #[test]
    fn the_ini_file_starts_the_game_in_full_screen() {
        let full = |text: &str| ini_fullscreen(&Config::parse(text.as_bytes()).unwrap());
        assert!(full("[user]\nfullscreen=1\n") && full("[User]\nFullScreen = 2"));
        assert!(full("[user]\nfullscreen=-1\n") && full("[user]\nfullscreen=99999999999\n"));
        assert!(!full("[user]\nfullscreen=0\n") && !full("[user]\nfullscreen=-0\n"));
        assert!(!full("[user]\nfullscreen=\n") && !full("[user]\nfullscreen=yes\n"));
        assert!(!full("[user]\nscreenwidth=800\n") && !full("[ui]\nfullscreen=1\n"));
        assert!(!full("[x]\n"));
    }

    #[test]
    fn the_size_comes_from_the_ini_file_and_is_cut_to_the_display() {
        let ini = |text: &str| ini_size(&Config::parse(text.as_bytes()).unwrap());
        assert_eq!(
            ini("[user]\nScreenWidth=800\nscreenheight=600\n"),
            (800, 600)
        );
        for bad in [
            "",
            "[user]\nscreenwidth=800\n",
            "[user]\nscreenwidth=0\nscreenheight=5\n",
        ] {
            assert_eq!(ini(bad), DEFAULT_SIZE, "{bad:?}");
        }
        assert_eq!(clamp((1024, 768), (800, 1000)), (800, 768));
        assert_eq!(clamp((1024, 768), (0, 0)), (1024, 768), "unknown display");
    }

    #[test]
    fn a_small_window_grows_by_the_content_scale_only_where_it_is_in_pixels() {
        let base = (960, 700);
        let big = (3840, 2160);
        // Windows and X11: pixels, density 1.
        assert_eq!(dialog_size(base, 1.0, 1.0, big), base);
        assert_eq!(dialog_size(base, 1.25, 1.0, big), (1200, 875));
        assert_eq!(dialog_size(base, 1.5, 1.0, big), (1440, 1050));
        assert_eq!(dialog_size(base, 2.0, 1.0, big), (1920, 1400));
        // A display too small: the window fits, in the same shape; an unknown one cuts nothing.
        assert_eq!(dialog_size(base, 2.0, 1.0, (1920, 1050)), (1440, 1050));
        assert_eq!(dialog_size(base, 1.5, 1.0, (1200, 2000)), (1200, 875));
        assert_eq!(dialog_size(base, 1.5, 1.0, (0, 0)), (1440, 1050));
        // macOS and Wayland: points with a density above 1, the content scale is not applied twice.
        assert_eq!(dialog_size(base, 2.0, 2.0, big), base);
        assert_eq!(dialog_size(base, 1.5, 1.5, big), base);
        assert_eq!(dialog_size(base, 1.5, 1.25, big), base);
        // Bad values leave the base.
        for bad in [0.0, -2.0, 0.5, f32::NAN, f32::INFINITY] {
            assert_eq!(dialog_size(base, bad, 1.0, big), base, "{bad}");
        }
        let huge = dialog_size(base, 1e30, 1.0, big);
        assert!(
            huge.0 <= big.0 && huge.1 <= big.1 && huge.1 >= big.1 - 1,
            "{huge:?}"
        );
        assert_eq!(
            dialog_size(base, 2.0, 0.0, big),
            (1920, 1400),
            "density missing"
        );
        assert_eq!(dialog_size((0, 0), 2.0, 1.0, big), (1, 1));
    }

    #[test]
    fn the_window_is_enlarged_by_the_display_scale_on_every_system() {
        let game = (800, 600);
        // Windows and X11 at 200%: points are pixels, density 1, content scale 2.
        assert_eq!(plan(game, 2.0, 1.0, (2560, 1440)), (2, (1600, 1200)));
        // macOS and Wayland at scale 2: the window is in points, density 2.
        assert_eq!(plan(game, 2.0, 2.0, (1440, 900)), (2, (800, 600)));
        // No scaling.
        assert_eq!(plan(game, 1.0, 1.0, (1920, 1080)), (1, game));
        // Rounded to a whole number, at least 1; a bad value is 1.
        assert_eq!(plan(game, 1.5, 1.0, (0, 0)).0, 2);
        assert_eq!(plan(game, 1.25, 1.0, (0, 0)).0, 1);
        assert_eq!(plan(game, 0.0, 1.0, (0, 0)).0, 1);
        assert_eq!(plan(game, f32::NAN, 0.0, (0, 0)), (1, game));
        // The factor goes down, not the game, when the window does not fit.
        assert_eq!(plan(game, 2.0, 1.0, (1920, 1080)), (1, game));
        assert_eq!(plan((1024, 768), 2.0, 1.0, (1920, 1080)), (1, (1024, 768)));
        assert_eq!(plan((1024, 768), 3.0, 1.0, (2560, 1440)), (1, (1024, 768)));
        assert_eq!(plan((800, 600), 3.0, 1.0, (2560, 1440)), (2, (1600, 1200)));
        assert_eq!(plan((800, 600), 4.0, 2.0, (1440, 900)), (3, (1200, 900)));
        // Too small for even one: k stays 1 (the caller cut the game size).
        assert_eq!(plan(game, 2.0, 1.0, (640, 480)).0, 1);
        // The system does not say how large the display is.
        assert_eq!(plan(game, 2.0, 1.0, (0, 0)).0, 2);
    }

    /// The window's pixels at every display scale, however the system rounds points times the
    /// density: the picture is exactly `k` times the game, with any odd pixel left as a border.
    #[test]
    fn the_window_holds_the_game_times_k_at_fractional_scales() {
        use super::super::fullscreen::{fit, whole};
        // (game, scale, density, usable points, k)
        let cases = [
            // Retina, 3456x2234 pixels at 2: 1728x1117 points less the menu bar.
            ((1152, 744), 2.0, 2.0, (1728, 1079), 2),
            ((1024, 768), 2.0, 2.0, (1728, 1079), 2),
            // An odd game size at a whole density (2056x1329 at 2).
            ((2056, 1329), 2.0, 2.0, (2056, 1290), 1),
            // Wayland at 150% (2560x1440) and 125% (window in points, fractional density).
            ((800, 600), 1.5, 1.5, (1707, 930), 2),
            ((1024, 768), 1.5, 1.5, (1707, 930), 1),
            ((1024, 768), 1.25, 1.25, (2048, 1152), 1),
            ((801, 601), 1.25, 1.25, (0, 0), 1),
            // Windows and X11 at 150% (window in pixels), and no scaling.
            ((800, 600), 1.5, 1.0, (2560, 1400), 2),
            ((1024, 768), 1.0, 1.0, (1920, 1080), 1),
        ];
        for (game, scale, density, usable, k) in cases {
            let (got, points) = plan(game, scale, density, usable);
            assert_eq!(got, k, "{game:?} at {scale}");
            for round in [f32::floor, f32::round, f32::ceil] {
                let pixels = |n: u32| round(n as f32 * density) as u32;
                let out = (pixels(points.0), pixels(points.1));
                assert_eq!(whole(out, game), k, "{game:?} at {scale}: {out:?}");
                let (x, y, w, h) = fit(out, game);
                assert!(w >= (game.0 * k) as f32 && h >= (game.1 * k) as f32);
                assert!(w <= (game.0 * k + 2) as f32 && h <= (game.1 * k + 2) as f32);
                assert!(x + w <= out.0 as f32 && y + h <= out.1 as f32);
            }
        }
        // At 150% an 800x600 game is 1067x800 points, 1601x1200 pixels or 1600x1200.
        assert_eq!(plan((800, 600), 1.5, 1.5, (0, 0)).1, (1067, 800));
        // A huge game does not overflow.
        assert_eq!(plan((u32::MAX, 1), 3.0, 1.0, (0, 0)).0, 3);
    }

    /// A device in landscape: the window in points, the safe area in points, the pixel density.
    type Device = ((u32, u32), (i32, i32, i32, i32), f32);

    /// The scale, its factor and the game size of a device, as the window computes them.
    fn on(device: Device, ui: UiScale) -> (UiScale, f32, (u32, u32)) {
        let ((w, h), safe, density) = device;
        let out = ((w as f32 * density) as u32, (h as f32 * density) as u32);
        let (x, y, aw, ah) = super::super::fullscreen::safe_pixels(safe, (w, h), out);
        assert!(x + aw <= out.0 && y + ah <= out.1, "{device:?}");
        let ui = on_small_screen(ui, (aw, ah), density);
        (ui, ui.factor((aw, ah)), game_size((aw, ah), ui))
    }

    const IPHONE_16E: Device = ((844, 390), (47, 0, 750, 369), 3.0);
    const IPHONE_18_PRO: Device = ((874, 402), (62, 0, 750, 381), 3.0);
    const IPAD_PRO_11: Device = ((1194, 834), (0, 0, 1194, 810), 2.0);

    #[test]
    fn a_phone_gets_the_largest_interface_and_a_tablet_keeps_auto() {
        let auto = UiScale::Auto;
        // 1107 pixels high of 1170: the game is at least 800x600, with 1.75 pixels per game pixel.
        assert_eq!(on(IPHONE_16E, auto), (UiScale::Max, 1.75, (1285, 632)));
        assert_eq!(on(IPHONE_18_PRO, auto), (UiScale::Max, 1.75, (1285, 653)));
        // The iPad Pro 11 is over 600 points high: auto, as before (1.5 pixels per game pixel).
        assert_eq!(on(IPAD_PRO_11, auto), (auto, 2.0, (1194, 810)));
        // What the player chose stays, a number that does not fit still drops to what does.
        assert_eq!(on(IPHONE_16E, UiScale::Max).0, UiScale::Max);
        assert_eq!(on(IPHONE_16E, UiScale::Fixed(1.5)).0, UiScale::Fixed(1.5));
        assert_eq!(on(IPHONE_16E, UiScale::Fixed(3.0)).1, 1.75);
        // Whatever the screen, the game keeps its 800x600.
        for device in [IPHONE_16E, IPHONE_18_PRO, IPAD_PRO_11] {
            let (_, _, (w, h)) = on(device, auto);
            assert!(w >= 800 && h >= 600, "{device:?}");
        }
    }

    #[test]
    fn the_height_in_points_decides_and_a_bad_density_counts_as_1() {
        let at = |h, density| on_small_screen(UiScale::Auto, (3000, h), density);
        assert_eq!(at(1199, 2.0), UiScale::Max, "599 points");
        assert_eq!(at(1200, 2.0), UiScale::Auto, "600 points");
        assert_eq!(at(0, 3.0), UiScale::Max, "no area");
        assert_eq!(at(u32::MAX, 3.0), UiScale::Auto, "huge");
        for bad in [0.0, -2.0, f32::NAN, f32::INFINITY] {
            assert_eq!(at(599, bad), UiScale::Max, "{bad}");
            assert_eq!(at(600, bad), UiScale::Auto, "{bad}");
        }
    }

    /// The iPhone Duo in landscape: one screen folded, both unfolded. The simulator opens with the
    /// folded size (678x466, read in its log); its unfolded size cannot be seen without the fold, so
    /// 951x669 is a guess.
    const DUO_FOLDED: Device = ((678, 466), (0, 0, 678, 445), 3.0);
    const DUO_UNFOLDED: Device = ((951, 669), (0, 0, 951, 648), 3.0);

    #[test]
    fn a_foldable_gets_the_scale_of_each_of_its_shapes() {
        let auto = UiScale::Auto;
        // Folded it is a phone (under 600 points high), unfolded it is not.
        assert_eq!(on(DUO_FOLDED, auto), (UiScale::Max, 2.0, (1017, 667)));
        assert_eq!(on(DUO_UNFOLDED, auto), (auto, 2.5, (1141, 777)));
    }

    #[test]
    fn folding_and_unfolding_ask_for_the_new_game_size_each_time() {
        let area = |device: Device| {
            let ((w, h), safe, density) = device;
            let out = ((w as f32 * density) as u32, (h as f32 * density) as u32);
            let (_, _, aw, ah) = super::super::fullscreen::safe_pixels(safe, (w, h), out);
            ((aw, ah), on(device, UiScale::Auto).0)
        };
        let ((open, open_ui), (shut, shut_ui)) = (area(DUO_UNFOLDED), area(DUO_FOLDED));
        let mut asked = (1024, 768);
        let size = |c: Option<Command>| match c {
            Some(Command::Size(w, h)) => Some((w as u32, h as u32)),
            other => {
                assert_eq!(other, None);
                None
            }
        };
        // Opened at the start, then no new question while nothing moves.
        assert_eq!(size(follow(open, open_ui, &mut asked)), Some((1141, 777)));
        assert_eq!(size(follow(open, open_ui, &mut asked)), None);
        // Folded: another size, once; unfolded again: back to the first, once.
        assert_eq!(size(follow(shut, shut_ui, &mut asked)), Some((1017, 667)));
        assert_eq!(size(follow(shut, shut_ui, &mut asked)), None);
        assert_eq!(size(follow(open, open_ui, &mut asked)), Some((1141, 777)));
        assert_eq!(size(follow(open, open_ui, &mut asked)), None);
        // A fold that leaves no area (the system had nothing to say yet) keeps the game.
        assert_eq!(size(follow((0, 0), shut_ui, &mut asked)), Some((800, 600)));
        assert_eq!(size(follow(open, open_ui, &mut asked)), Some((1141, 777)));
    }
}
