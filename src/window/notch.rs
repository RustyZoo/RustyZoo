//! The notch of a Mac display: the strip at the top centre of the screen that the camera takes.
//! The system tells it as the gap between the two areas of the top that stay free
//! (`auxiliaryTopLeftArea` and `auxiliaryTopRightArea` of the screen).

/// The notch of the screen whose left edge is at `screen_x` points (the display of a full screen
/// window `window_h` points high): `(left, right, height)` in points of that screen, from its left
/// edge and its top. `None` on a screen with no notch, when the system cannot tell, when the
/// window stops below the notch (the system keeps a full screen window there unless the
/// application says otherwise, see [`in_bundle`]) and on the other systems.
pub fn strip(screen_x: i32, window_h: u32) -> Option<(f32, f32, f32)> {
    #[cfg(target_os = "macos")]
    {
        mac::strip(screen_x, window_h)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (screen_x, window_h);
        None
    }
}

/// Whether the program runs from an application bundle (`X.app/Contents/MacOS/X`). Only there does
/// the `Info.plist` key `NSPrefersDisplaySafeAreaCompatibilityMode` apply: a full screen Space
/// then has the whole display, the notch strip included.
pub fn in_bundle(exe: &std::path::Path) -> bool {
    exe.parent()
        .is_some_and(|dir| dir.ends_with("Contents/MacOS"))
        && exe
            .ancestors()
            .nth(3)
            .is_some_and(|app| app.extension().is_some_and(|e| e == "app"))
}

/// The notch as the free areas of the top of a screen leave it: `left` and `right` are the free
/// areas `(x, y, width, height)`, `frame_x` the left edge of the screen. The gap between them, and
/// the height of the taller one; `None` when either is empty or they leave no gap.
#[cfg(any(target_os = "macos", test))]
fn gap(
    left: (f64, f64, f64, f64),
    right: (f64, f64, f64, f64),
    frame_x: f64,
) -> Option<(f32, f32, f32)> {
    let (x0, x1) = (left.0 + left.2 - frame_x, right.0 - frame_x);
    let h = left.3.max(right.3);
    let ok = left.2 > 0.0
        && right.2 > 0.0
        && h > 0.0
        && x1 > x0
        && [x0, x1, h].iter().all(|n| n.is_finite());
    ok.then_some((x0 as f32, x1 as f32, h as f32))
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{CStr, c_char, c_void};

    type Id = *mut c_void;
    type Sel = *const c_void;

    /// An `NSRect`: x, y, width, height.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect(f64, f64, f64, f64);

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
        #[cfg(target_arch = "x86_64")]
        fn objc_msgSend_stret();
    }
    // AppKit holds `NSScreen`; the game's window already loads it.
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}

    fn sel(name: &CStr) -> Sel {
        // SAFETY: the name is a C string; a selector is never freed.
        unsafe { sel_registerName(name.as_ptr()) }
    }

    /// The send function that returns `R` (a structure of 32 bytes comes back in memory on x86-64).
    fn send_for<R>() -> *const () {
        #[cfg(target_arch = "x86_64")]
        if std::mem::size_of::<R>() > 16 {
            return objc_msgSend_stret as *const ();
        }
        objc_msgSend as *const ()
    }

    /// `[object selector]`, for a result of type `R`.
    ///
    /// # Safety
    /// `object` answers `selector` with no argument and a result of the type `R`.
    unsafe fn send<R>(object: Id, selector: &CStr) -> R {
        // SAFETY: as promised; the pointer is the runtime's send function for this result.
        let f = unsafe {
            std::mem::transmute::<*const (), unsafe extern "C" fn(Id, Sel) -> R>(send_for::<R>())
        };
        unsafe { f(object, sel(selector)) }
    }

    pub fn strip(screen_x: i32, window_h: u32) -> Option<(f32, f32, f32)> {
        // SAFETY: NSScreen answers these messages (the free areas are asked only after
        // `respondsToSelector:`, they exist from macOS 12), and the game runs on the main thread.
        unsafe {
            let class = objc_getClass(c"NSScreen".as_ptr());
            if class.is_null() {
                return None;
            }
            let screens: Id = send(class, c"screens");
            if screens.is_null() {
                return None;
            }
            let count: usize = send(screens, c"count");
            for i in 0..count {
                let at: unsafe extern "C" fn(Id, Sel, usize) -> Id =
                    std::mem::transmute::<*const (), _>(objc_msgSend as *const ());
                let screen = at(screens, sel(c"objectAtIndex:"), i);
                if screen.is_null() {
                    continue;
                }
                let frame: Rect = send(screen, c"frame");
                if (frame.0 - f64::from(screen_x)).abs() >= 1.0 {
                    continue;
                }
                if f64::from(window_h) + 0.5 < frame.3 {
                    return None;
                }
                let asks: unsafe extern "C" fn(Id, Sel, Sel) -> u8 =
                    std::mem::transmute::<*const (), _>(objc_msgSend as *const ());
                let known = sel(c"auxiliaryTopLeftArea");
                if asks(screen, sel(c"respondsToSelector:"), known) == 0 {
                    return None;
                }
                let (l, r): (Rect, Rect) = (
                    send(screen, c"auxiliaryTopLeftArea"),
                    send(screen, c"auxiliaryTopRightArea"),
                );
                return super::gap((l.0, l.1, l.2, l.3), (r.0, r.1, r.2, r.3), frame.0);
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{gap, in_bundle};
    use std::path::Path;

    #[test]
    fn a_bundle_is_an_app_folder_with_the_program_in_contents_macos() {
        assert!(in_bundle(Path::new(
            "/Applications/RustyZoo.app/Contents/MacOS/rustyzoo"
        )));
        assert!(in_bundle(Path::new("RustyZoo.app/Contents/MacOS/x")));
        for no in [
            "/home/me/rustyzoo",
            "rustyzoo",
            "",
            "/Applications/RustyZoo.app/Contents/rustyzoo",
            "/Applications/RustyZoo/Contents/MacOS/rustyzoo",
            "/Applications/RustyZoo.app/Contents/MacOS/sub/rustyzoo",
        ] {
            assert!(!in_bundle(Path::new(no)), "{no:?}");
        }
    }

    #[test]
    fn the_notch_is_the_gap_between_the_free_areas_of_the_top() {
        // A 1728 point screen: free areas of 764 and 764 points, 32 high; the screen at x 0.
        let (l, r) = ((0.0, 1085.0, 764.0, 32.0), (964.0, 1085.0, 764.0, 32.0));
        assert_eq!(gap(l, r, 0.0), Some((764.0, 964.0, 32.0)));
        // The screen is not the first: coordinates are global.
        let (l, r) = ((1728.0, 0.0, 764.0, 32.0), (2692.0, 0.0, 764.0, 32.0));
        assert_eq!(gap(l, r, 1728.0), Some((764.0, 964.0, 32.0)));
        // No notch (no free area), an area with nothing, areas that touch or overlap, NaN.
        let none = (0.0, 0.0, 0.0, 0.0);
        assert_eq!(gap(none, none, 0.0), None);
        assert_eq!(gap(l, none, 1728.0), None);
        assert_eq!(
            gap((0.0, 0.0, 800.0, 32.0), (800.0, 0.0, 900.0, 32.0), 0.0),
            None
        );
        assert_eq!(
            gap((0.0, 0.0, 900.0, 32.0), (800.0, 0.0, 900.0, 32.0), 0.0),
            None
        );
        assert_eq!(
            gap((0.0, 0.0, f64::NAN, 32.0), (800.0, 0.0, 900.0, 32.0), 0.0),
            None
        );
    }
}
