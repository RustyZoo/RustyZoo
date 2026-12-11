//! The tank tab's buttons through the app: what a wall step, a fill and a drain pay, change and
//! tell, on the made-up map of the bulldozer tests (a tank of one tile at 20,20).

use super::bulldozer_tests::{Session, with_game};
use crate::exhibit::TankConfig;
use crate::ui::layout::{DISABLED, HIDDEN};

/// Shipped numbers, but the walls cost 100 a piece (4 pieces over the divisor 5: 80 a step).
fn config() -> TankConfig {
    TankConfig {
        height: [5, 9],
        filled: true,
        salt: true,
        offset: -1,
        limit: 8,
        water: [1.5, 1.0],
        divisor: 5.0,
        ..TankConfig::default()
    }
}

/// The tank at 20,20 with its panel on it, in a game that has the config. It has no gate; the
/// piece on its first side is returned.
fn tank(s: &mut Session) -> u32 {
    let game = s.app.game.as_mut().unwrap();
    game.world.set_tank_config(config());
    game.world.begin();
    let pieces = [0, 2, 4, 6].map(|side| s.fence(5, 20, 20, side));
    s.app.exhibits_told();
    let game = s.app.game.as_mut().unwrap();
    assert_eq!(game.world.tank(1).map(|t| t.height), Some(5));
    game.panel.current = Some(1);
    pieces[0]
}

/// The tank with a gate, where the water messages are shown.
fn gated(s: &mut Session) {
    let piece = tank(s);
    let world = &mut s.app.game.as_mut().unwrap().world;
    world.exhibits_mut().get_mut(1).unwrap().gate = Some(piece);
}

fn set_cash(s: &mut Session, cash: f32) {
    s.app.game.as_mut().unwrap().money.set_cash(cash);
}

fn water(s: &Session) -> (u32, u32, bool, bool) {
    let t = s.app.game.as_ref().unwrap().world.tank(1).unwrap();
    (t.height, t.level, t.filled, t.salt)
}

/// The messages the buttons told since the last call.
fn told(s: &mut Session) -> Vec<String> {
    std::mem::take(&mut s.app.lines.tool)
        .into_iter()
        .filter(|l| l.starts_with("tool message"))
        .collect()
}

#[test]
fn a_wall_step_pays_its_price_and_a_lowering_gives_it_back() {
    with_game("tank-wall", "", |s| {
        tank(s);
        // Filled: 4 pieces of 100 over 5, and 1.5 for the one tile's water.
        s.app.tank_wall(true);
        assert_eq!((water(s).0, s.cash()), (6, 50_000.0 - 81.5));
        s.app.tank_wall(false);
        assert_eq!((water(s).0, s.cash()), (5, 50_000.0));
        // At or below the initial height the steps are free, down to the lowest of 2.
        for _ in 0..5 {
            s.app.tank_wall(false);
        }
        assert_eq!((water(s).0, s.cash()), (2, 50_000.0));
        // And up to the highest of tanks.cfg, 8, where a press changes and costs nothing.
        for _ in 0..9 {
            s.app.tank_wall(true);
        }
        assert_eq!((water(s).0, s.cash()), (8, 50_000.0 - 3.0 * 81.5));
    });
}

#[test]
fn a_raise_the_cash_does_not_cover_is_refused_with_10002_and_books_nothing() {
    with_game("tank-wall-poor", "", |s| {
        tank(s);
        set_cash(s, 81.0);
        s.app.tank_wall(true);
        assert_eq!((water(s).0, s.cash()), (5, 81.0));
        assert_eq!(told(s), ["tool message 10002"]);
        // A lowering never asks for cash.
        set_cash(s, 0.0);
        s.app.tank_wall(false);
        assert_eq!(water(s).0, 4);
    });
}

#[test]
fn a_fill_pays_by_height_and_tiles_and_only_an_empty_tank_takes_one() {
    with_game("tank-fill", "", |s| {
        tank(s);
        s.app.game.as_mut().unwrap().world.set_paused(true);
        // Water above 0: the buttons do nothing.
        s.app.game.as_mut().unwrap().world.drain(1);
        s.app.game.as_mut().unwrap().world.fill(1);
        assert_eq!(water(s), (5, 4, true, true));
        s.app.tank_fill(false);
        assert_eq!((water(s), s.cash()), ((5, 4, true, true), 50_000.0));
        // Empty: fresh water costs 5 x 1 tile x 1.0 and turns the water fresh, full at once while paused.
        s.app.game.as_mut().unwrap().world.drain(1);
        s.app.tank_fill(false);
        assert_eq!((water(s), s.cash()), ((5, 4, true, false), 49_995.0));
        s.app.game.as_mut().unwrap().world.drain(1);
        s.app.tank_fill(true);
        assert_eq!((water(s), s.cash()), ((5, 4, true, true), 49_995.0 - 7.5));
    });
}

#[test]
fn a_fill_the_cash_does_not_cover_is_refused_with_10002() {
    with_game("tank-fill-poor", "", |s| {
        tank(s);
        s.app.game.as_mut().unwrap().world.set_paused(true);
        s.app.game.as_mut().unwrap().world.drain(1);
        set_cash(s, 7.0);
        s.app.tank_fill(true);
        assert_eq!((water(s), s.cash()), ((5, 0, false, true), 7.0));
        assert_eq!(told(s), ["tool message 10002"]);
    });
}

#[test]
fn an_object_that_cannot_be_in_water_refuses_the_fill_and_keeps_the_price() {
    with_game("tank-fill-bench", "", |s| {
        gated(s);
        s.app.game.as_mut().unwrap().world.drain(1);
        s.add(8, 20 * 64 + 16, 20 * 64 + 16, 0);
        s.app.tank_fill(true);
        assert_eq!((water(s), s.cash()), ((5, 0, false, true), 50_000.0 - 7.5));
        assert!(told(s).contains(&"tool message 10550".to_string()));
    });
}

/// The enhanced build checks the tank first and charges only when the fill starts.
#[test]
fn the_enhanced_build_charges_a_refused_fill_nothing() {
    for (fixes, cash) in [(false, 50_000.0 - 7.5), (true, 50_000.0)] {
        with_game("tank-fill-bench-fixed", "", |s| {
            s.app.fix_original_bugs(fixes);
            gated(s);
            s.app.game.as_mut().unwrap().world.drain(1);
            s.add(8, 20 * 64 + 16, 20 * 64 + 16, 0);
            s.app.tank_fill(true);
            assert_eq!((water(s), s.cash()), ((5, 0, false, true), cash), "{fixes}");
            assert!(told(s).contains(&"tool message 10550".to_string()));
        });
    }
}

#[test]
fn an_animal_in_the_tank_refuses_the_drain_with_10551() {
    with_game("tank-drain", "", |s| {
        gated(s);
        s.app.tank_drain();
        assert!(!water(s).2, "free, with no animal in it");
        s.app.game.as_mut().unwrap().world.fill(1);
        s.add(13, 20 * 64 + 40, 20 * 64 + 40, 0);
        s.app.tank_drain();
        assert!(water(s).2);
        assert_eq!(told(s), ["tool message 10551"]);
        assert_eq!(s.cash(), 50_000.0);
    });
}

#[test]
fn a_tank_without_a_gate_refuses_the_water_silently() {
    with_game("tank-no-gate", "", |s| {
        tank(s);
        s.app.game.as_mut().unwrap().world.drain(1);
        s.add(8, 20 * 64 + 16, 20 * 64 + 16, 0);
        s.app.tank_fill(true);
        assert_eq!((water(s), s.cash()), ((5, 0, false, true), 50_000.0 - 7.5));
        s.add(17, 20 * 64 + 40, 20 * 64 + 40, 0);
        s.app.game.as_mut().unwrap().world.fill(1);
        s.app.tank_drain();
        assert!(told(s).is_empty());
    });
}

#[test]
fn the_tab_tells_the_walls_the_limits_and_the_prices() {
    with_game("tank-tab", "", |s| {
        tank(s);
        let game = s.app.game.as_mut().unwrap();
        let ui = s.app.ui.as_mut().unwrap();
        let (vfs, cat) = (s.app.renderer.vfs(), s.app.renderer.catalogue());
        let lines = game.panel.refresh(ui, &game.world, cat, vfs);
        let tab = lines.iter().find(|l| l.starts_with("tank 1")).unwrap();
        assert_eq!(
            tab,
            "tank 1 walls 5 level 0 min 2 max 8 next $82 water salt fill $8 $5"
        );
    });
}

#[test]
fn a_new_salinity_on_an_empty_tank_with_an_animal_says_10551_and_still_fills_and_charges() {
    with_game("tank-fill-animal", "", |s| {
        gated(s);
        s.app.game.as_mut().unwrap().world.drain(1);
        s.add(17, 20 * 64 + 40, 20 * 64 + 40, 0);
        s.app.tank_fill(false);
        assert_eq!((water(s), s.cash()), ((5, 0, true, false), 50_000.0 - 5.0));
        assert_eq!(told(s), ["tool message 10551"]);
    });
}

/// The state of the elements: (hidden, disabled) by id.
fn state(s: &Session, ids: &[i32]) -> Vec<(bool, bool)> {
    let ui = s.app.ui.as_ref().unwrap();
    let at = |id| ui.tree.elements[ui.tree.find(id).unwrap()].state;
    ids.iter()
        .map(|&id| (at(id) & HIDDEN != 0, at(id) & DISABLED != 0))
        .collect()
}

fn refresh(s: &mut Session) {
    let game = s.app.game.as_mut().unwrap();
    let ui = s.app.ui.as_mut().unwrap();
    let (vfs, cat) = (s.app.renderer.vfs(), s.app.renderer.catalogue());
    game.panel.refresh(ui, &game.world, cat, vfs);
}

#[test]
fn the_tab_shows_the_drain_group_while_filled_and_the_fill_group_while_not() {
    with_game("tank-groups", "", |s| {
        tank(s);
        // The fill label, the water labels, the fill buttons and the prices; the water name, the
        // drain label and the drain button.
        let fill = [4881, 4891, 4893, 4869, 4870, 4871, 4872];
        let drain = [4868, 4883, 4885];
        let shown =
            |s: &Session, ids: &[i32]| state(s, ids).iter().map(|e| !e.0).collect::<Vec<_>>();
        refresh(s);
        assert_eq!(shown(s, &fill), [false; 7]);
        assert_eq!(state(s, &drain), [(false, false); 3]);
        // The flag clear: the other group, also while the level falls (buttons greyed).
        let world = &mut s.app.game.as_mut().unwrap().world;
        world.step_water();
        world.step_water();
        world.drain(1);
        refresh(s);
        assert_eq!(water(s).1, 2);
        assert!(!water(s).2);
        assert_eq!(shown(s, &fill), [true; 7]);
        assert_eq!(state(s, &[4869, 4870]), [(false, true); 2]);
        assert_eq!(shown(s, &drain), [false; 3]);
        // Empty: the fill buttons work.
        s.app.game.as_mut().unwrap().world.set_paused(true);
        s.app.game.as_mut().unwrap().world.drain(1);
        refresh(s);
        assert_eq!(state(s, &[4869, 4870]), [(false, false); 2]);
    });
}

#[test]
fn a_fill_press_while_the_flag_is_set_pays_nothing() {
    with_game("tank-fill-set", "", |s| {
        tank(s);
        assert_eq!(water(s), (5, 0, true, true));
        s.app.tank_fill(false);
        assert_eq!((water(s), s.cash()), ((5, 0, true, true), 50_000.0));
        assert!(told(s).is_empty());
    });
}

fn ground(s: &Session) -> i32 {
    s.app.game.as_ref().unwrap().world.ground(1).unwrap()
}

fn set_ground(s: &mut Session, level: i32) {
    s.app.game.as_mut().unwrap().world.flatten(1, level, false);
}

#[test]
fn a_ground_step_pays_the_tiles_times_the_elevation_price_both_ways() {
    with_game("tank-ground", "", |s| {
        tank(s);
        let start = ground(s);
        s.app.tank_ground(true);
        assert_eq!((ground(s), s.cash()), (start + 1, 50_000.0 - 8.0));
        // A lowering is paid too, nothing is given back.
        s.app.tank_ground(false);
        s.app.tank_ground(false);
        assert_eq!((ground(s), s.cash()), (start - 1, 50_000.0 - 24.0));
    });
}

#[test]
fn the_ground_stops_at_plus_and_minus_12_and_a_press_there_costs_nothing() {
    with_game("tank-ground-limit", "", |s| {
        tank(s);
        set_ground(s, 12);
        s.app.tank_ground(true);
        assert_eq!((ground(s), s.cash()), (12, 50_000.0));
        set_ground(s, -12);
        s.app.tank_ground(false);
        assert_eq!((ground(s), s.cash()), (-12, 50_000.0));
        s.app.tank_ground(true);
        assert_eq!((ground(s), s.cash()), (-11, 50_000.0 - 8.0));
    });
}

#[test]
fn a_ground_step_the_cash_does_not_cover_is_refused_with_10002() {
    with_game("tank-ground-poor", "", |s| {
        tank(s);
        let start = ground(s);
        set_cash(s, 7.0);
        s.app.tank_ground(true);
        assert_eq!((ground(s), s.cash()), (start, 7.0));
        assert_eq!(told(s), ["tool message 10002"]);
    });
}

#[test]
fn the_tab_writes_the_ground_price_and_the_ground_buttons_stop_at_the_limits() {
    with_game("tank-ground-tab", "", |s| {
        tank(s);
        refresh(s);
        let ui = s.app.ui.as_ref().unwrap();
        let text = &ui.tree.elements[ui.tree.find(4882).unwrap()].text;
        assert_eq!(text.as_deref(), Some(&b"$8"[..]));
        // 4879 lowers, 4880 raises (disabled flags only: the tab itself is hidden here).
        let off =
            |s: &Session| -> Vec<bool> { state(s, &[4879, 4880]).iter().map(|e| e.1).collect() };
        assert_eq!(off(s), vec![false, false]);
        set_ground(s, 12);
        refresh(s);
        assert_eq!(off(s), vec![false, true]);
        set_ground(s, -12);
        refresh(s);
        assert_eq!(off(s), vec![true, false]);
    });
}

#[test]
fn the_ground_price_comes_from_the_ini_not_from_tanks_cfg() {
    for (ini, price) in [
        ("[Map]\nelevationCost=12\n", 12.0),
        ("[Map]\nelevationCost=0\n", 0.0),
        ("[Map]\nelevationCost=-3\n", 8.0),
        ("[Map]\nelevationCost=1e30\n", 8.0),
        ("", 8.0),
    ] {
        with_game("tank-ground-ini", ini, |s| {
            let config = TankConfig::load(s.app.renderer.vfs());
            assert_eq!(config.ground, price, "{ini:?}");
        });
    }
}

/// A gated tank, drained, with an animal that may not be in water or a bench in it.
fn drained_with(s: &mut Session, kind: usize) {
    gated(s);
    s.app.game.as_mut().unwrap().world.drain(1);
    s.add(kind, 20 * 64 + 16, 20 * 64 + 16, 0);
}

#[test]
fn undoing_a_refused_fill_drains_with_its_message_and_gives_the_price_back() {
    with_game("tank-undo-refused", "", |s| {
        drained_with(s, 13);
        s.app.tank_fill(true);
        assert_eq!((water(s), s.cash()), ((5, 0, false, true), 50_000.0 - 7.5));
        assert_eq!(told(s), ["tool message 10550"]);
        s.app.undo();
        assert_eq!(told(s), ["tool message 10551"]);
        assert_eq!((water(s), s.cash()), ((5, 0, false, true), 50_000.0));
    });
}

#[test]
fn undoing_a_fill_drains_and_gives_the_price_back_and_a_drain_undone_fills_again() {
    with_game("tank-undo-fill", "", |s| {
        gated(s);
        s.app.game.as_mut().unwrap().world.drain(1);
        s.app.tank_fill(true);
        assert!(water(s).2);
        s.app.undo();
        assert_eq!((water(s).2, s.cash()), (false, 50_000.0));
        assert!(told(s).is_empty());
        s.app.game.as_mut().unwrap().world.fill(1);
        s.app.tank_drain();
        assert!(!water(s).2);
        s.app.undo();
        assert_eq!((water(s).2, s.cash()), (true, 50_000.0));
    });
}

#[test]
fn undoing_a_fill_the_drain_refuses_keeps_the_price_paid() {
    with_game("tank-undo-kept", "", |s| {
        gated(s);
        s.app.game.as_mut().unwrap().world.drain(1);
        s.app.tank_fill(true);
        // The animal came in by itself: it is not in the undo list.
        let (entity, shape) = s.entity(13, 20 * 64 + 40, 20 * 64 + 40, 0);
        let world = &mut s.app.game.as_mut().unwrap().world;
        world.unrecorded(|w| w.add(entity, shape));
        s.app.undo();
        assert_eq!(told(s), ["tool message 10551"]);
        assert_eq!((water(s).2, s.cash()), (true, 50_000.0 - 7.5));
    });
}

#[test]
fn the_water_tools_of_a_tank_without_a_gate_record_nothing_to_undo() {
    with_game("tank-undo-no-gate", "", |s| {
        tank(s);
        s.app.game.as_mut().unwrap().world.drain(1);
        s.app.tank_fill(true);
        assert!(!s.app.game.as_ref().unwrap().world.can_undo());
    });
}

#[test]
fn undo_of_a_gate_on_another_tank_acts_on_that_tank() {
    with_game("tank-undo-other", "", |s| {
        tank(s);
        let other = s.fence(5, 30, 20, 0);
        for side in [2, 4, 6] {
            s.fence(5, 30, 20, side);
        }
        let world = &mut s.app.game.as_mut().unwrap().world;
        assert!(world.tank(2).is_some_and(|t| t.filled));
        world.exhibits_mut().get_mut(1).unwrap().gate = Some(other);
        world.drain(1);
        s.app.tank_fill(true);
        s.app.undo();
        let world = &s.app.game.as_ref().unwrap().world;
        assert!(!world.tank(2).unwrap().filled && world.tank(1).unwrap().filled);
        assert_eq!(s.cash(), 50_000.0);
    });
}

#[test]
fn undoing_a_purity_change_into_extremely_murky_water_goes_through_the_setter() {
    with_game("tank-undo-murky", "", |s| {
        gated(s);
        let game = s.app.game.as_mut().unwrap();
        game.world.set_tank_config(TankConfig {
            purity: 100,
            ..config()
        });
        game.world.set_purity(1, 0);
        game.world.note_water(1, Some(0), true, 0.0);
        game.world.set_purity(1, 100);
        game.world.units.take_messages();
        s.app.undo();
        let game = s.app.game.as_mut().unwrap();
        assert_eq!(game.world.tank(1).map(|t| t.purity), Some(0));
        let told = game.world.units.take_messages();
        assert_eq!(told.iter().map(|m| m.0).collect::<Vec<_>>(), [10549]);
    });
}
