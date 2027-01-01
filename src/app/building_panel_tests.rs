//! Which buildings open a panel and which one (guest buildings 10.3.2), on the map of the
//! bulldozer tests with a made-up charging layout.

use super::bulldozer_tests::{ROOT, Session, catalogue, ty, with_game_of};
use crate::entity::EntityType;
use crate::panel::building::{CHARGING, PLAIN};
use crate::ui::layout::{DISABLED, HIDDEN};

const CHARGING_LAYOUT: &str = "[LayoutInfo]\nid=21\nlayer=7\nx=0\ny=0\ndx=60\ndy=60\n\
    [a]\ntype=UIEditableText\nid=4502\ndx=8\ndy=8\n[b]\ntype=UIEditableText\nid=4555\ndx=8\ndy=8\n\
    [c]\ntype=UIButton\nid=4557\ndx=8\ndy=8\n[d]\ntype=UIButton\nid=4556\ndx=8\ndy=8\n\
    [e]\ntype=UIButton\nid=4516\ndx=8\ndy=8\n[f]\ntype=UIButton\nid=4580\ndx=8\ndy=8\n\
    [g]\ntype=UIText\nid=4531\ndx=8\ndy=8\n[h]\ntype=UIText\nid=4533\ndx=8\ndy=8\n\
    [i]\ntype=UIText\nid=4535\ndx=8\ndy=8\n[j]\ntype=UIText\nid=4559\ndx=8\ndy=8\n\
    [k]\ntype=UIText\nid=4561\ndx=8\ndy=8\n[l]\ntype=UIText\nid=4591\ndx=8\ndy=8\n\
    [m]\ntype=UIText\nid=4573\ndx=8\ndy=8\n\
    [n]\ntype=UIText\nid=4512\ndx=8\ndy=8\n";
const PLAIN_LAYOUT: &str = "[LayoutInfo]\nid=20\nlayer=7\nx=0\ny=0\ndx=60\ndy=60\n\
    [a]\ntype=UIEditableText\nid=4602\ndx=8\ndy=8\n\
    [b]\ntype=UIText\nid=4664\ndx=8\ndy=8\n[c]\ntype=UIText\nid=4666\ndx=8\ndy=8\n\
    [d]\ntype=UIText\nid=4662\ndx=8\ndy=8\n[e]\ntype=UIText\nid=4668\ndx=8\ndy=8\n";

/// The types after the bulldozer's, each with the panel a click on it opens: a value of
/// `cSelectable` counts only when it is exactly 1 (guest buildings 10.3.2 points 1, 2, 4, 7).
const KINDS: [(&str, i32, &str, Option<i32>); 14] = [
    // 20 the compost: it charges, its price is fixed, and it satisfies no `building` need.
    (
        "compost",
        8026,
        "cCommerce=1\ncSelectable=1\ncHideCostChange=1\n[Satisfies]\ncompost\n",
        Some(CHARGING),
    ),
    // 21 a shop that charges, 22 a building that charges nothing.
    (
        "stand",
        9001,
        "cCommerce=1\ncSelectable=1\n[Sells]\nburger\n",
        Some(CHARGING),
    ),
    ("hall", 9001, "cSelectable=1\n", Some(PLAIN)),
    // 23 a bench (no key), 24 a moveable shelter, 25 to 28 other values, all of them ignored.
    ("bench", 9001, "", None),
    ("shelter", 9001, "cSelectable=0\ncMoveable=1\n", None),
    ("can", 9001, "cSelectable=2\n", None),
    ("neg", 9001, "cSelectable=-1\n", None),
    ("huge", 9001, "cSelectable=2147483647\n", None),
    ("frac", 9001, "cSelectable=1.5\n", None),
    // 29 a stage piece: selectable, plain; 30 the helicopter base and 31 an entrance have their own.
    (
        "stage",
        6479,
        "cSelectable=1\ncHideRegularInfo=1\n",
        Some(PLAIN),
    ),
    ("helibase", 8031, "cSelectable=1\ncCommerce=1\n", None),
    ("gate", 6002, "cSelectable=1\ncCommerce=1\n", None),
    // 32 a selectable object that is no building, 33 a charging building that is not selectable.
    ("object", 9001, "cSelectable=1\n", None),
    ("shop2", 9001, "cCommerce=1\n", None),
];

fn with_kinds(name: &str, body: impl FnOnce(&mut Session)) {
    let mut cat = catalogue();
    for (name, id, ini, _) in KINDS {
        let class = if name == "object" {
            "objects"
        } else {
            "building"
        };
        let ini = format!(
            "[Characteristics/Integers]\n{ini}[Characteristics/Floats]\ncDefaultCost=50\ncUpkeep=50\n"
        );
        // Every one of them but the compost and the types named by `KINDS` as other things
        // satisfies the need `building`, as benches and shelters do.
        let ini = match ["compost", "stage", "helibase", "gate", "object"].contains(&name) {
            true => ini,
            false => format!("{ini}[Satisfies]\nbuilding\n"),
        };
        cat.push(EntityType {
            name_id: id,
            ..ty(class, name.as_bytes(), b"", &ini, [2, 2, 1])
        });
    }
    let root = format!(
        "{ROOT}[k]\ntype=UILayout\nlayout=ui/c.lyt\nstate=1\n[l]\ntype=UILayout\nlayout=ui/p.lyt\nstate=1\n"
    );
    let files = [
        ("ui/c.lyt", CHARGING_LAYOUT.as_bytes().to_vec()),
        ("ui/p.lyt", PLAIN_LAYOUT.as_bytes().to_vec()),
    ];
    with_game_of(name, "", (cat, &root, &files), body);
}

const COMPOST: usize = 20;

#[test]
fn only_a_selectable_building_has_a_panel_and_a_charging_one_has_the_charging_layout() {
    with_kinds("building-rule", |s| {
        for (n, (name, _, _, want)) in KINDS.iter().enumerate() {
            let id = s.add(COMPOST + n, 20 * 64 + 32, 20 * 64 + 32, 0);
            assert_eq!(s.app.building_layout(id), *want, "{name}");
            s.app.game.as_mut().unwrap().world.remove(id);
        }
    });
}

fn text(s: &Session, id: i32) -> String {
    let bytes = s.app.ui.as_ref().unwrap().text(id).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn state(s: &Session, id: i32) -> u32 {
    let ui = s.app.ui.as_ref().unwrap();
    ui.tree.elements[ui.tree.find(id).unwrap()].state
}

#[test]
fn a_click_on_a_compost_opens_the_charging_panel_with_its_figures() {
    with_kinds("compost-panel", |s| {
        let id = s.add(COMPOST, 20 * 64 + 32, 20 * 64 + 32, 0);
        // Seven piles recycled: income 350, no upkeep.
        let w = &mut s.app.game.as_mut().unwrap().world;
        let kind = crate::building::Kind::of(&s.app.renderer.catalogue().types[COMPOST], 1.0);
        let live = crate::building::Live {
            income: [0.0, 0.0, 350.0],
            built: 0,
            ..crate::building::Live::new(&kind)
        };
        w.units.buildings.insert(id, live);
        s.pass(&[]);
        s.click(s.at(20, 20, 32, 32));
        (0..4).for_each(|_| _ = s.pass(&[]));
        assert_eq!(s.app.game.as_ref().unwrap().selected, Some(id));
        let ui = s.app.ui.as_ref().unwrap();
        assert!(ui.shown(CHARGING) && !ui.shown(PLAIN));
        // Income and profit 350, upkeep 0; one month open at game time 0.
        let figures = [4531, 4533, 4535, 4559, 4561, 4591, 4573].map(|f| text(s, f));
        assert_eq!(figures, ["$350", "$0", "$350", "$350", "$0", "$350", "1"]);
        assert_eq!(text(s, 4555), "$50.00");
        // The price is fixed (buttons hidden, field disabled); sell is shown, pick-up is not.
        assert_ne!(state(s, 4557) & HIDDEN, 0);
        assert_ne!(state(s, 4555) & DISABLED, 0);
        assert_eq!(state(s, 4516) & HIDDEN, 0);
        assert_ne!(state(s, 4580) & HIDDEN, 0);
        // It sells nothing: the group of the items is hidden. A shop opened after it shows it.
        assert_ne!(state(s, 4512) & HIDDEN, 0);
        let shop = s.add(COMPOST + 1, 20 * 64 + 32, 23 * 64 + 32, 0);
        s.pass(&[]);
        s.click(s.at(20, 23, 32, 32));
        (0..4).for_each(|_| _ = s.pass(&[]));
        assert_eq!(s.app.game.as_ref().unwrap().selected, Some(shop));
        assert_eq!(state(s, 4512) & HIDDEN, 0);
    });
}

#[test]
fn a_click_on_a_bench_a_shelter_or_an_entrance_opens_no_panel() {
    with_kinds("no-panel", |s| {
        let ids: Vec<u32> = [23, 24, 25, 31]
            .iter()
            .enumerate()
            .map(|(n, &ty)| s.add(ty, (20 + 2 * n as i32) * 64 + 32, 20 * 64 + 32, 0))
            .collect();
        s.pass(&[]);
        for (n, id) in ids.into_iter().enumerate() {
            s.click(s.at(20 + 2 * n as i32, 20, 32, 32));
            (0..4).for_each(|_| _ = s.pass(&[]));
            let game = s.app.game.as_ref().unwrap();
            assert_ne!(game.selected, Some(id), "{n}");
            let ui = s.app.ui.as_ref().unwrap();
            assert!(!ui.shown(CHARGING) && !ui.shown(PLAIN), "{n}");
        }
    });
}

#[test]
fn the_panel_of_a_building_that_charges_nothing_follows_its_figures_every_5_s() {
    with_kinds("plain-clock", |s| {
        let hall = s.add(COMPOST + 2, 20 * 64 + 32, 20 * 64 + 32, 0);
        s.pass(&[]);
        s.click(s.at(20, 20, 32, 32));
        (0..4).for_each(|_| _ = s.pass(&[]));
        assert!(s.app.ui.as_ref().unwrap().shown(PLAIN));
        assert_eq!(text(s, 4662), "0");
        let kind = crate::building::Kind::of(&s.app.renderer.catalogue().types[COMPOST + 2], 1.0);
        let live = crate::building::Live {
            guests: [3, 2, 9],
            ..crate::building::Live::new(&kind)
        };
        s.app
            .game
            .as_mut()
            .unwrap()
            .world
            .units
            .buildings
            .insert(hall, live);
        // Not at once, but within 5 s.
        (0..50).for_each(|_| _ = s.pass(&[]));
        assert_eq!(text(s, 4662), "0");
        (0..260).for_each(|_| _ = s.pass(&[]));
        assert_eq!(text(s, 4662), "9");
    });
}
