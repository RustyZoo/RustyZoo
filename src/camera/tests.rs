//! The worked examples of the camera spec (12), on synthetic flat maps.

use super::*;
use crate::config::Config;
use crate::render::order::ground_height;
use crate::zoo::Tile;

fn map(width: u32, height: u32, elevation: i32) -> Zoo {
    let tile = Tile {
        elevation,
        shape: 0,
        terrain: 0,
        edges: 0,
    };
    Zoo {
        width,
        height,
        tiles: vec![tile; (width * height) as usize],
        ..Default::default()
    }
}

fn camera(zoom: i32, rotation: i32, scroll: (i32, i32), brush: u32, size: (i32, i32)) -> Camera {
    let view = View {
        zoom,
        rotation,
        scroll,
        brush,
    };
    Camera::open(&view, size, Settings::default())
}

const BEACH: (i32, i32) = (1024, 768);

#[test]
fn the_range_check_takes_a_key_step_back_to_the_edge() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (3328, 16), 1, BEACH);
    c.key_scroll(&beach, (1, 0));
    assert_eq!(c.scroll, (3371, 9));
    // Pressing on slides along the edge.
    for want in [(3400, -5), (3428, -19), (3456, -33)] {
        c.key_scroll(&beach, (1, 0));
        assert_eq!(c.scroll, want);
    }
}

#[test]
fn the_centre_point_lies_behind_the_true_one_on_flat_ground() {
    let beach = map(75, 75, 0);
    let c = camera(0, 0, (3392, 16), 1, BEACH);
    assert_eq!(c.centre_point(&beach), (3096, 4712, 0));
    // The height is that of the tile: elevation 1 is 16 units, found at the trial height 20.
    let raised = map(75, 75, 1);
    assert_eq!(
        camera(0, 0, (1000, 100), 1, BEACH).centre_point(&raised).2,
        16
    );
    // A view over no tile: the point of the trial height 0, height 0.
    let c = camera(0, 0, (-3000, -3000), 1, BEACH);
    assert_eq!(c.centre_point(&beach), (2744, -7720, 0));
}

#[test]
fn a_rotation_centres_the_tile_under_the_centre() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (1216, 16), 1, BEACH);
    assert_eq!(c.centre_point(&beach), (920, 2536, 0));
    c.rotate(&beach, None, true);
    assert_eq!(c.rotation, 1);
    assert_eq!(c.scroll, (-1312, 480));
    assert_eq!(c.selection, (14, 39));
}

#[test]
fn a_zoom_change_centres_the_tile_too() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (1216, 16), 1, BEACH);
    c.zoom(&beach, None, true);
    assert_eq!((c.zoom, c.scroll), (2, (2944, 416)));
    c.zoom(&beach, None, true);
    assert_eq!(c.zoom, 2, "the button is disabled at the limit");
    let mut c = camera(0, 0, (1216, 16), 1, BEACH);
    c.zoom(&beach, None, false);
    assert_eq!((c.zoom, c.scroll), (-2, (352, -184)));
    c.zoom(&beach, None, false);
    assert_eq!(c.zoom, -2);
}

#[test]
fn only_a_zoom_or_a_turn_that_changes_the_value_is_told() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (1216, 16), 1, BEACH);
    assert!(!c.take_viewed(), "a restored view is not a change");
    c.rotate(&beach, None, true);
    assert!(c.take_viewed(), "a turn is told");
    c.rotate(&beach, None, false);
    assert!(c.take_viewed(), "a turn back too");
    c.zoom(&beach, None, true);
    assert!(c.take_viewed());
    assert!(!c.take_viewed(), "told once");
    c.zoom(&beach, None, true);
    assert!(!c.take_viewed(), "refused at the limit");
}

#[test]
fn a_zoom_change_keeps_the_scroll_when_the_tile_stays_in_the_window() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 1, (208, 84), 1, (800, 600));
    c.selection = (21, 2);
    assert_eq!(c.centre_point(&beach), (1384, 168, 0));
    c.zoom(&beach, None, false);
    assert_eq!((c.zoom, c.scroll), (-2, (208, 84)));
}

#[test]
fn four_quarter_turns_do_not_come_back_to_the_same_scroll() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (3764, -187), 1, BEACH);
    for _ in 0..4 {
        c.rotate(&beach, None, true);
    }
    assert_eq!((c.rotation, c.scroll), (0, (3744, -192)));
}

#[test]
fn a_selected_entity_gives_the_tile_and_the_selection_stays_inside_the_map() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (1216, 16), 3, BEACH);
    assert_eq!(c.brush, 3);
    c.rotate(&beach, Some((10, 64 * 74 + 5)), false);
    assert_eq!((c.rotation, c.selection), (3, (0, 72)));
}

#[test]
fn a_map_is_opened_as_stored() {
    let view = View {
        zoom: 2,
        rotation: 7,
        scroll: (-3000, -3000),
        brush: 0x104,
    };
    let c = Camera::open(&view, BEACH, Settings::default());
    assert_eq!(
        (c.zoom, c.rotation, c.scroll, c.brush),
        (2, 0, (-3000, -3000), 4)
    );
    for (stored, want) in [(0, 1), (1, 1), (2, 2), (4, 4), (5, 5), (9, 5)] {
        let view = View {
            brush: stored,
            ..view
        };
        assert_eq!(Camera::open(&view, BEACH, Settings::default()).brush, want);
    }
    // The first key press applies the range check to a view outside the map.
    let beach = map(75, 75, 0);
    let mut c = Camera::open(&view, BEACH, Settings::default());
    c.key_scroll(&beach, (1, 0));
    assert_ne!(c.scroll.0, -3000 + 64);
    let (wx, wy, _) = c.centre_point(&beach);
    assert!((64..4800 - 64).contains(&wx) && (64..4800 - 64).contains(&wy));
}

#[test]
fn edge_scrolling_uses_the_band_the_step_and_the_delay() {
    let beach = map(75, 75, 0);
    let start = (1888, -384);
    let at = |pointer, now, delay| {
        let mut c = camera(0, 0, start, 1, BEACH);
        c.settings.delay = delay;
        c.edge_scroll(&beach, now, pointer);
        c.scroll
    };
    let (x, y) = start;
    assert_eq!(at(Some((0, 300)), 0, 1), (x - 32, y));
    assert_eq!(at(Some((7, 300)), 0, 1), (x - 32, y));
    assert_eq!(at(Some((8, 300)), 0, 1), start);
    assert_eq!(at(Some((1016, 300)), 0, 1), start);
    assert_eq!(at(Some((1017, 300)), 0, 1), (x + 32, y));
    assert_eq!(at(Some((300, 7)), 0, 1), (x, y - 32));
    assert_eq!(at(Some((300, 761)), 0, 1), (x, y + 32));
    assert_eq!(at(Some((1023, 767)), 0, 1), (x + 32, y + 32));
    assert_eq!(at(Some((0, 0)), 0, 1), (x - 32, y - 32));
    assert_eq!(at(Some((1024, 300)), 0, 1), start, "outside the window");
    assert_eq!(at(None, 0, 1), start);

    // The steps fall on the first pass at or after the next allowed time.
    let mut c = camera(0, 0, start, 1, BEACH);
    c.settings.delay = 200;
    let mut steps = Vec::new();
    for pass in 0..9u64 {
        let before = c.scroll.0;
        c.edge_scroll(&beach, pass * 66, Some((1023, 300)));
        if c.scroll.0 != before {
            steps.push(pass * 66);
        }
    }
    assert_eq!(steps, [0, 264, 528]);
}

#[test]
fn the_settings_come_from_the_ini_with_the_shipped_values_as_defaults() {
    let shipped = Settings::default();
    assert_eq!(
        (shipped.key, shipped.mouse, shipped.delay),
        ((64, 64), 32, 1)
    );
    let ini = Config::parse(
        b"[UI]\nkeyScrollX=30\nkeyScrollY=50\nmouseScrollX=10\nmouseScrollY=20\nmouseScrollDelay=200\n",
    )
    .unwrap();
    let s = Settings::from_config(&ini);
    assert_eq!((s.key, s.mouse, s.delay), ((30, 50), 10, 200));
    assert_eq!(
        Settings::from_config(&Config::parse(b"[UI]\n").unwrap()),
        shipped
    );
    assert_eq!(Settings::from_config(&Config::default()), shipped);
    let ini = Config::parse(b"[ui]\nKEYSCROLLX=30\nkeyScrollY=0x20\n").unwrap();
    assert_eq!(Settings::from_config(&ini).key, (30, 0));

    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (1888, -384), 1, BEACH);
    c.settings = s;
    c.key_scroll(&beach, (1, -1));
    assert_eq!(c.scroll, (1918, -434), "the key steps are in view pixels");
    let mut c = camera(-2, 0, (944, -192), 1, BEACH);
    c.settings = s;
    c.key_scroll(&beach, (-1, 1));
    assert_eq!(c.scroll, (914, -142), "whatever the zoom");
}

#[test]
fn absurd_values_never_panic() {
    let tiny = map(1, 1, 0);
    let empty = map(0, 0, 0);
    for m in [&tiny, &empty] {
        for scroll in [(i32::MIN, i32::MAX), (i32::MAX, i32::MAX), (0, 0)] {
            for (zoom, rotation) in [(-9, 3), (9, 2), (0, 1)] {
                let mut c = camera(zoom, rotation, scroll, u32::MAX, (0, 0));
                c.key_scroll(m, (1, 1));
                c.edge_scroll(m, u64::MAX, Some((0, 0)));
                c.rotate(m, Some((i32::MIN, i32::MAX)), true);
                c.zoom(m, None, false);
                c.zoom(m, None, true);
            }
        }
    }
}

#[test]
fn a_scroll_by_zero_does_nothing_not_even_the_range_check() {
    let beach = map(75, 75, 0);
    let off_map = |key| {
        let view = View {
            zoom: 0,
            rotation: 0,
            scroll: (-3000, -3000),
            brush: 1,
        };
        Camera::open(
            &view,
            BEACH,
            Settings {
                key,
                delay: 1,
                ..Settings::default()
            },
        )
    };
    let mut c = off_map((0, 64));
    c.key_scroll(&beach, (1, 0));
    assert_eq!(c.scroll, (-3000, -3000));
    // Pointer inside the window, outside the band.
    let mut c = off_map((64, 64));
    c.edge_scroll(&beach, 1000, Some((512, 384)));
    assert_eq!(c.scroll, (-3000, -3000));
}

#[test]
fn the_zoom_value_is_the_factor() {
    // The point (3, 7) is at (5, 1) before the zoom; 2.4: divide by -z below -1, multiply by z above 1.
    for (zoom, want) in [
        (-4, (1, 0)),
        (-3, (1, 0)),
        (-2, (2, 0)),
        (-1, (5, 1)),
        (1, (5, 1)),
        (2, (10, 2)),
        (4, (20, 4)),
    ] {
        assert_eq!(project_zoomed(0, zoom, 3, 7, 0), want, "zoom {zoom}");
    }
    // The picking does the reverse: at zoom 4 the view point (2000, 0) is the one at zoom 0 (500, 0).
    let beach = map(75, 75, 0);
    let at = |zoom, scroll| camera(zoom, 0, scroll, 1, (0, 0)).centre_point(&beach);
    assert_eq!(at(4, (2000, 0)), at(0, (500, 0)));
    assert_eq!(at(-4, (500, 0)), at(0, (2000, 0)));
}

#[test]
fn full_screen_has_a_band_of_two_pixels() {
    let beach = map(75, 75, 0);
    let start = (1888, -384);
    let at = |pointer, fullscreen| {
        let mut c = camera(0, 0, start, 1, BEACH);
        c.set_fullscreen(&beach, None, fullscreen);
        c.edge_scroll(&beach, 0, pointer);
        c.scroll
    };
    let (x, y) = start;
    assert_eq!(at(Some((2, 300)), true), (x - 32, y));
    assert_eq!(at(Some((3, 300)), true), start);
    assert_eq!(at(Some((1021, 300)), true), start);
    assert_eq!(at(Some((1022, 300)), true), (x + 32, y));
    assert_eq!(at(Some((300, 765)), true), start);
    assert_eq!(at(Some((300, 766)), true), (x, y + 32));
    assert_eq!(at(Some((3, 300)), false), (x - 32, y), "windowed: 7");
    assert_eq!(at(Some((1021, 300)), false), (x + 32, y));
}

#[test]
fn full_screen_at_800_wide_does_not_zoom_in() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (1216, 16), 1, (800, 600));
    c.set_fullscreen(&beach, None, true);
    c.zoom(&beach, None, true);
    assert_eq!(c.zoom, 0, "refused at zoom 0");
    c.zoom(&beach, None, false);
    c.zoom(&beach, None, true);
    assert_eq!(c.zoom, 0);
    // Windowed again, zoom 2 is offered.
    c.set_fullscreen(&beach, None, false);
    c.zoom(&beach, None, true);
    assert_eq!(c.zoom, 2);
    // Going to full screen zooms a view at zoom 2 out to 0, with the steps of a zoom change.
    let mut want = camera(2, 0, c.scroll, 1, (800, 600));
    want.zoom(&beach, None, false);
    c.set_fullscreen(&beach, None, true);
    assert_eq!((c.zoom, c.scroll), (want.zoom, want.scroll));
    assert_eq!(c.zoom, 0);
    // Other widths are not affected, nor is zoom out.
    let mut c = camera(0, 0, (1216, 16), 1, BEACH);
    c.set_fullscreen(&beach, None, true);
    c.zoom(&beach, None, true);
    assert_eq!(c.zoom, 2);
    c.set_fullscreen(&beach, None, true);
    assert_eq!(c.zoom, 2, "only at 800");
    let mut c = camera(0, 0, (1216, 16), 1, (800, 600));
    c.set_fullscreen(&beach, None, true);
    c.zoom(&beach, None, false);
    assert_eq!(c.zoom, -2);
}

#[test]
fn full_screen_zoom_out_keeps_the_selected_entity() {
    let beach = map(75, 75, 0);
    let unit = Some((64 * 60 + 5, 64 * 10 + 5));
    let mut c = camera(2, 0, (1216, 16), 1, (800, 600));
    let mut want = c.clone();
    want.zoom(&beach, unit, false);
    c.set_fullscreen(&beach, unit, true);
    assert_eq!((c.zoom, c.scroll, c.selection), (0, want.scroll, (60, 10)));
}

/// A 12 by 12 map with a hill of two plateau tiles (one and two steps) on flat ground.
fn hill() -> Zoo {
    let mut zoo = map(12, 12, 0);
    zoo.tiles[5 * 12 + 5].elevation = 1;
    zoo.tiles[5 * 12 + 6].elevation = 2;
    zoo
}

/// The window point of the middle of a tile, at the ground height there.
fn window_point(c: &Camera, zoo: &Zoo, tx: u32, ty: u32) -> (i32, i32) {
    let z = ground_height(zoo.tile(tx, ty).unwrap(), 32, 32);
    let (px, py) = project_zoomed(
        c.rotation,
        c.zoom,
        64 * tx as i32 + 32,
        64 * ty as i32 + 32,
        z,
    );
    (
        (px - i64::from(c.scroll.0)) as i32,
        (py - i64::from(c.scroll.1)) as i32,
    )
}

#[test]
fn centring_puts_the_middle_of_a_tile_at_the_centre_of_the_view() {
    let hill = hill();
    for (zoom, rotation) in [(0, 0), (2, 1), (-2, 3)] {
        let mut c = camera(zoom, rotation, (0, 0), 1, BEACH);
        c.centre_on(&hill, 3, 2);
        assert_eq!(
            window_point(&c, &hill, 3, 2),
            (BEACH.0 / 2, BEACH.1 / 2),
            "zoom {zoom} rotation {rotation}"
        );
    }
    // A tile off the map is the height 0 and never panics.
    let mut c = camera(0, 0, (0, 0), 1, BEACH);
    c.centre_on(&hill, u32::MAX, u32::MAX);
}

#[test]
fn a_window_point_picks_the_tile_it_was_projected_from_at_every_rotation_and_zoom() {
    for zoo in [map(12, 12, 0), map(12, 12, 3), hill()] {
        for rotation in 0..4 {
            for zoom in [-2, 0, 2] {
                let c = camera(zoom, rotation, (-300, -200), 1, BEACH);
                // A hill hides what is behind it: only the tiles in the open and the plateaus
                // themselves are asked for.
                for (tx, ty) in [(0, 0), (11, 0), (0, 11), (11, 11), (3, 8), (8, 3), (6, 5)] {
                    let at = window_point(&c, &zoo, tx, ty);
                    assert_eq!(
                        c.tile_under(&zoo, at),
                        Some((tx, ty)),
                        "tile {tx},{ty} rotation {rotation} zoom {zoom}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_picked_height_is_the_ground_and_the_centre_is_the_pick_of_the_middle() {
    let zoo = hill();
    let c = camera(0, 0, (-300, -200), 1, BEACH);
    let at = window_point(&c, &zoo, 6, 5);
    assert_eq!(c.pick(&zoo, at).2, 32, "two steps");
    assert_eq!(
        c.pick(&zoo, (BEACH.0 / 2, BEACH.1 / 2)),
        c.centre_point(&zoo)
    );
}

#[test]
fn a_point_off_the_map_picks_no_tile() {
    let zoo = map(12, 12, 0);
    let c = camera(0, 0, (-300, -200), 1, BEACH);
    for at in [
        (-5000, 0),
        (0, -5000),
        (i32::MIN, i32::MIN),
        (i32::MAX, i32::MAX),
        (0, i32::MAX),
    ] {
        assert_eq!(c.tile_under(&zoo, at), None, "{at:?}");
    }
}

/// The screen box of a map at height 0: `(x0, x1, y0, y1)`.
fn the_box(map: &Zoo, c: &Camera) -> (i64, i64, i64, i64) {
    let (w, h) = (i64::from(map.width) * 64, i64::from(map.height) * 64);
    let p = [(0, 0), (w, 0), (0, h), (w, h)]
        .map(|(x, y)| project_zoomed(c.rotation, c.zoom, x as i32, y as i32, 0));
    let (xs, ys) = (p.map(|p| p.0), p.map(|p| p.1));
    (
        *xs.iter().min().unwrap(),
        *xs.iter().max().unwrap(),
        *ys.iter().min().unwrap(),
        *ys.iter().max().unwrap(),
    )
}

/// A camera of the enhanced profile.
fn inside(zoom: i32, rotation: i32, scroll: (i32, i32), size: (i32, i32), map: &Zoo) -> Camera {
    let mut c = camera(zoom, rotation, scroll, 1, size);
    c.set_inside(map, true);
    c
}

#[test]
fn a_wide_view_stays_inside_the_map_box_at_each_edge_rotation_and_zoom() {
    let beach = map(75, 75, 0);
    let wide = (1600, 900);
    for zoom in [-2, 0, 2] {
        for rotation in 0..4 {
            let mut c = inside(zoom, rotation, (0, 0), wide, &beach);
            let (x0, x1, y0, y1) = the_box(&beach, &c);
            // At zoom 2 the box (9600 x 4800) is the larger one; at all three the view is smaller.
            for dir in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (1, -1)] {
                for _ in 0..300 {
                    c.key_scroll(&beach, dir);
                }
                let (sx, sy) = (i64::from(c.scroll.0), i64::from(c.scroll.1));
                let ok = x0 <= sx && sx + 1600 <= x1 && y0 <= sy && sy + 900 <= y1;
                assert!(
                    ok,
                    "zoom {zoom} rotation {rotation} dir {dir:?}: {:?}",
                    c.scroll
                );
            }
        }
    }
    // Rotation 0, zoom 0: the box is 0..4800 by -1200..1200.
    let mut c = inside(0, 0, (1000, 0), wide, &beach);
    for _ in 0..200 {
        c.key_scroll(&beach, (-1, 0));
    }
    assert_eq!(c.scroll.0, 0);
    for _ in 0..200 {
        c.key_scroll(&beach, (1, 0));
    }
    assert_eq!(c.scroll.0, 4800 - 1600);
}

#[test]
fn a_view_larger_than_the_map_is_centred_on_its_box() {
    let small = map(10, 10, 0);
    // The box at rotation 0, zoom 0 is 0..640 by -160..160: the 1024x768 view is centred on it.
    let mut c = inside(0, 0, (5000, 5000), (1024, 768), &small);
    assert_eq!(c.scroll, ((640 - 1024) / 2, (0 - 768) / 2));
    c.key_scroll(&small, (1, 1));
    assert_eq!(c.scroll, ((640 - 1024) / 2, (0 - 768) / 2));
    // One axis only: a view 300 pixels wide is clamped in x and centred in y.
    let c = inside(0, 0, (5000, 5000), (300, 768), &small);
    assert_eq!(c.scroll, (640 - 300, (0 - 768) / 2));
}

#[test]
fn every_move_of_the_camera_keeps_the_view_inside() {
    let beach = map(75, 75, 0);
    let mut c = inside(0, 0, (0, 0), (1600, 900), &beach);
    let ok = |c: &Camera| {
        let (x0, x1, y0, y1) = the_box(&beach, c);
        let (sx, sy) = (i64::from(c.scroll.0), i64::from(c.scroll.1));
        x0 <= sx && sx + i64::from(c.size.0) <= x1 && y0 <= sy && sy + i64::from(c.size.1) <= y1
    };
    c.centre_on(&beach, 0, 0);
    assert!(ok(&c), "{:?}", c.scroll);
    c.centre_on_point(&beach, (0, 0, 0));
    assert!(ok(&c));
    c.rotate(&beach, None, true);
    assert!(ok(&c));
    c.zoom(&beach, None, true);
    assert!(ok(&c));
    c.resize(&beach, (3000, 1800));
    assert!(ok(&c));
    c.resize(&beach, (800, 600));
    assert!(ok(&c));
    // A stored view outside the map is brought in when the rule turns on, never before.
    let mut c = camera(0, 0, (-3000, -3000), 1, BEACH);
    c.centre_on(&beach, 74, 74);
    let kept = c.scroll;
    c.set_inside(&beach, true);
    assert!(ok(&Camera {
        size: BEACH,
        ..c.clone()
    }));
    c.set_inside(&beach, false);
    assert_ne!(c.scroll, kept);
}

/// A map of the beach's size whose edge tiles stand at `elevation`.
fn raised_edge(elevation: i32) -> Zoo {
    let mut zoo = map(75, 75, 0);
    for i in 0..75 {
        for (x, y) in [(i, 0), (i, 74), (0, i), (74, i)] {
            zoo.tiles[y * 75 + x].elevation = elevation;
        }
    }
    zoo
}

#[test]
fn a_raised_edge_lets_the_view_go_higher_by_its_height() {
    let wide = (1600, 900);
    let top = |zoo: &Zoo, rotation| {
        let mut c = inside(0, rotation, (2000, 0), wide, zoo);
        for _ in 0..300 {
            c.key_scroll(zoo, (0, -1));
        }
        c.scroll.1
    };
    let (flat, raised) = (map(75, 75, 0), raised_edge(3));
    // Rotation 0: the box top is the corner at -1200; the edge stands 3 steps of 16 high.
    assert_eq!((top(&flat, 0), top(&raised, 0)), (-1200, -1248));
    // The box stays the same at the other rotations (a square map), and so the lift does.
    assert_eq!(top(&raised, 2), top(&flat, 2) - 48);
    // Ground below height 0 does not lower the top.
    assert_eq!(top(&raised_edge(-2), 0), -1200);
}

#[test]
fn the_edge_height_follows_a_terrain_edit_when_the_count_moves() {
    let mut zoo = map(75, 75, 0);
    let mut c = inside(0, 0, (2000, 0), (1600, 900), &zoo);
    c.follow_terrain(&zoo, 7);
    zoo.tiles[5].elevation = 2;
    c.follow_terrain(&zoo, 7);
    assert_eq!(c.lift, 0, "the count did not move: the cached height stays");
    c.follow_terrain(&zoo, 8);
    assert_eq!(c.lift, 32);
    zoo.tiles[5].elevation = 0;
    c.follow_terrain(&zoo, 9);
    assert_eq!(c.lift, 0);
    // The faithful camera does not look.
    let mut c = camera(0, 0, (2000, 0), 1, (1600, 900));
    zoo.tiles[5].elevation = 2;
    c.follow_terrain(&zoo, 1);
    assert_eq!(c.lift, 0);
}

#[test]
fn the_faithful_camera_goes_past_the_box() {
    let beach = map(75, 75, 0);
    let wide = (1600, 900);
    let mut faithful = camera(0, 0, (1000, 0), 1, wide);
    let mut enhanced = inside(0, 0, (1000, 0), wide, &beach);
    for _ in 0..200 {
        faithful.key_scroll(&beach, (-1, 0));
        enhanced.key_scroll(&beach, (-1, 0));
    }
    assert!(faithful.scroll.0 < -300, "{:?}", faithful.scroll);
    assert_eq!(enhanced.scroll.0, 0);
    // A size change, a centring and a follow leave the faithful scroll alone.
    faithful.scroll = (-5000, 77);
    faithful.resize(&beach, (1800, 900));
    faithful.centre_on_point(&beach, (0, 0, 0));
    assert_eq!(faithful.scroll, faithful.scroll_for(0, 0));
    assert!(!faithful.inside);
}

/// The scroll of one edge step with the pointer at `pointer`, from the middle of the beach map.
fn edge_delta(fixes: bool, s: Settings, pointer: (i32, i32)) -> (i32, i32) {
    let beach = map(75, 75, 0);
    let start = (1888, -384);
    let mut c = camera(0, 0, start, 1, BEACH);
    c.settings = s;
    c.set_fixes(fixes);
    c.edge_scroll(&beach, 0, Some(pointer));
    (c.scroll.0 - start.0, c.scroll.1 - start.1)
}

#[test]
fn the_enhanced_edge_scroll_steps_vertically_by_mouse_scroll_y() {
    let s = Settings {
        mouse: 10,
        mouse_y: 20,
        ..Settings::default()
    };
    for (pointer, faithful, enhanced) in [
        ((512, 0), (0, -10), (0, -20)),
        ((512, 767), (0, 10), (0, 20)),
        ((0, 300), (-10, 0), (-10, 0)),
        ((1023, 0), (10, -10), (10, -20)),
    ] {
        assert_eq!(edge_delta(false, s, pointer), faithful, "{pointer:?}");
        assert_eq!(edge_delta(true, s, pointer), enhanced, "{pointer:?}");
    }
    let ini = Config::parse(b"[UI]\nmouseScrollX=10\nmouseScrollY=20\n").unwrap();
    assert_eq!(Settings::from_config(&ini).mouse_y, 20);
    assert_eq!(
        Settings::from_config(&Config::default()).mouse_y,
        32,
        "missing"
    );
}

#[test]
fn the_enhanced_edge_band_is_symmetric_and_as_wide_as_mouse_scroll_threshold() {
    let with = |threshold| Settings {
        threshold,
        ..Settings::default()
    };
    let hit = |fixes, t, x| edge_delta(fixes, with(t), (x, 300)).0;
    // The original: 8 pixels on the left, 7 on the right, whatever the threshold.
    for t in [0, 1, 3] {
        assert_eq!([hit(false, t, 7), hit(false, t, 8)], [-32, 0]);
        assert_eq!([hit(false, t, 1016), hit(false, t, 1017)], [0, 32]);
    }
    // Never narrower than the original's right and bottom band (7): the shipped 1, 0 and
    // negative values give 7 pixels on all four sides; a larger value widens it.
    for t in [0, 1, 7, -5, i32::MIN] {
        assert_eq!(
            [6, 7, 1016, 1017].map(|x| hit(true, t, x)),
            [-32, 0, 0, 32],
            "{t}"
        );
    }
    assert_eq!(
        [9, 10, 1013, 1014].map(|x| hit(true, 10, x)),
        [-32, 0, 0, 32]
    );
    // A band wider than the view covers it all, the left side first; nothing panics.
    assert_eq!([0, 500, 1023].map(|x| hit(true, i32::MAX, x)), [-32; 3]);
    assert_eq!(
        Settings::from_config(&Config::default()).threshold,
        1,
        "missing"
    );
    let ini = Config::parse(b"[UI]\nmouseScrollThreshold=4\n").unwrap();
    assert_eq!(Settings::from_config(&ini).threshold, 4);
}

#[test]
fn the_enhanced_full_screen_band_is_never_narrower_than_two_pixels() {
    let beach = map(75, 75, 0);
    let start = (1888, -384);
    let hit = |threshold, x| {
        let mut c = camera(0, 0, start, 1, BEACH);
        c.settings.threshold = threshold;
        c.set_fixes(true);
        c.set_fullscreen(&beach, None, true);
        c.edge_scroll(&beach, 0, Some((x, 300)));
        c.scroll.0 - start.0
    };
    for t in [0, 1, 2, -5] {
        assert_eq!(
            [1, 2, 1021, 1022].map(|x| hit(t, x)),
            [-32, 0, 0, 32],
            "{t}"
        );
    }
    assert_eq!([4, 5, 1018, 1019].map(|x| hit(5, x)), [-32, 0, 0, 32]);
}
