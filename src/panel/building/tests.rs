use super::*;

#[test]
fn months_open_are_the_whole_days_plus_29_over_30() {
    let day = DAY_MS as i64;
    // Built today: one month, and until day 30; day 31 is the second month (guest buildings 10.3).
    assert_eq!(months(0, 0), 1);
    assert_eq!(months(5 * day, 5 * day + day / 10), 1);
    assert_eq!(months(0, 30 * day), 1);
    assert_eq!(months(0, 31 * day - 1), 1);
    assert_eq!(months(0, 31 * day), 2);
    assert_eq!(months(0, 60 * day), 2);
    assert_eq!(months(0, 61 * day), 3);
    // A building "built" after now, and a huge time, never panic or give less than 1.
    assert_eq!(months(10, 0), 1);
    assert!(months(0, i64::MAX) > 1);
    // A construction date before the calendar's start counts the days before it too, and the
    // extremes do not overflow.
    let before = |days: i64, now| super::months(-days * DAY_MS as i64, now);
    assert_eq!(before(30, 0), 1);
    assert_eq!(before(31, 0), 2);
    assert_eq!(
        super::months(i64::MIN, i64::MAX),
        super::months(i64::MIN, 0)
    );
    assert_eq!(super::months(i64::MAX, 0), 1);
}

#[test]
fn the_figures_are_cut_toward_zero_and_divided_whole() {
    let live = Live {
        income: [0.0, 0.0, 10.9],
        upkeep: 50.6,
        ..Live::default()
    };
    // 10 - 50 = -40; per month of 3: truncated towards zero.
    assert_eq!(figures(&live, 1), ([10, 50, -40], [10, 50, -40]));
    assert_eq!(figures(&live, 3), ([10, 50, -40], [3, 16, -13]));
    // Halves are cut too: 0.5 is 0, 1.5 is 1, 3.5 is 3.
    let half = |v: f32| {
        figures(
            &Live {
                income: [0.0, 0.0, v],
                ..Live::default()
            },
            1,
        )
        .0[0]
    };
    assert_eq!([half(0.5), half(1.5), half(2.5), half(3.5)], [0, 1, 2, 3]);
    // Not numbers and huge values give no panic.
    for v in [f32::NAN, f32::INFINITY, f32::MIN, f32::MAX] {
        figures(
            &Live {
                income: [0.0, 0.0, v],
                upkeep: v,
                ..Live::default()
            },
            1,
        );
    }
}

#[test]
fn the_typed_text_loses_the_first_symbol_and_separator_and_reads_as_atof() {
    let t = |text: &str| typed(text.as_bytes(), b"$", b",", b"");
    assert_eq!([t("$4.25"), t("  4.25"), t("4.25$")], [4.25; 3]);
    // Only the first symbol and the first separator are cut: the second ones end the number.
    assert_eq!([t("$1,234.5"), t("1,2,3"), t("$$5")], [1234.5, 12.0, 0.0]);
    // No number, nothing, a symbol alone and a huge number.
    assert_eq!([t("abc"), t(""), t("$")], [0.0; 3]);
    assert!(t("1e999").is_infinite());
    // An empty symbol cuts nothing.
    assert_eq!(typed(b"$5", b"", b",", b""), 0.0);
}

#[test]
fn a_typed_price_cuts_the_host_money_group_not_a_comma() {
    // A French host: the group is a no-break space, the comma stays a decimal mark read as atof.
    let t = |text: &[u8], group: &[u8]| typed(text, b"$", group, b"");
    assert_eq!(t(b"12,50\xa0$", b"\xa0"), 12.0);
    assert_eq!(t(b"1\xa0234", b"\xa0"), 1234.0);
    // A group that is not there or is empty cuts nothing.
    assert_eq!([t(b"12,50", b"\xa0"), t(b"1,234", b"")], [12.0, 1.0]);
    // The US group is the comma.
    assert_eq!(t(b"1,234.5", b","), 1234.5);
}

use crate::config::Config;
use crate::entity::EntityType;
use crate::fixtures::Install;
use crate::panel::follow::tests as follow;
use crate::ui::draw::Strings;
use crate::ui::layout::{DISABLED, HIDDEN, SELECTED, Tree};
use crate::unit::testing::{centre, entity, world};

struct Texts;

impl Strings for Texts {
    fn string(&self, id: i32) -> String {
        match id {
            2300 => "Roof".into(),
            8001 => "Building".into(),
            8002 => "Stage".into(),
            _ => String::new(),
        }
    }

    fn text_entry(&self, _: &[u8]) -> Vec<u8> {
        vec![]
    }
}

/// The shared colour groups: `a` has four variants, two of them (`ra`, the first and the fourth)
/// with the same swatch, which sort after `rb` and `rc`.
const BUILDING_AI: &str = "[cr_a]\nncolors=4\npal=p/a.pal\nui_info=ra\npal=p/b.pal\nui_info=rb\n\
    pal=p/c.pal\nui_info=rc\npal=p/d.pal\nui_info=ra\n\
    [cr_b]\nncolors=2\npal=p/a.pal\nui_info=ra\n\
    [ra]\nforecolor=200\nforecolor=0\nforecolor=0\n\
    [rb]\nforecolor=10\nforecolor=50\nforecolor=0\n\
    [rc]\nforecolor=10\nforecolor=20\nforecolor=99\n";

/// The panel `layout` with the elements the refresh fills, a map with one building (entity 1) of
/// a type with the idle animation of [`follow::members`] and the integer settings `ints`.
fn panel_in(name: &str, layout: i32, ints: &str) -> (Interface, Vfs, World, Catalogue) {
    let ids = [
        ("UIImage", [4550, 4650, 4567, 4568, 4647, 4648].as_slice()),
        ("UIEditableText", &[4502, 4602, 4555]),
        (
            "UIButton",
            &[
                4557, 4556, 4516, 4580, 4616, 4575, 4576, 4577, 4678, 4631, 4632, 4633, 4634, 4635,
                4675, 4677, 2461, 2462, 2401, 2402, 2403, 2404, 2405, 2406, 2407, 2408, 2409, 2410,
                2411, 2412, 2413, 2414, 2415, 2416, 2417, 2418, 2419, 2420, 2421, 2422, 2423, 2424,
            ],
        ),
        (
            "UIText",
            &[
                4531, 4533, 4535, 4559, 4561, 4591, 4573, 4563, 4565, 4592, 4664, 4666, 4662, 4668,
                4696, 4642, 4643, 4644, 4645, 4646, 2451, 2452, 4620,
            ],
        ),
    ];
    let elements: String = ids
        .iter()
        .flat_map(|(kind, ids)| ids.iter().map(move |id| (kind, id)))
        .map(|(kind, id)| {
            // The tab buttons stay down when pressed.
            let sticky = if [4675, 4677].contains(id) {
                "state=4096\n"
            } else {
                ""
            };
            let title = if *id == 4620 {
                "textid=8001\ntextid=8002\n"
            } else {
                ""
            };
            format!("[e{id}]\ntype={kind}\nid={id}\nx=0\ny=0\ndx=10\ndy=4\n{sticky}{title}")
        })
        .collect();
    // The tabs of the plain panel are a radio set, and the palette is a layout of its own.
    let tabs = "[t]\ntype=UIRadioSet\nid=4674\nbutton=4675\nbutton=4677\n";
    let text = format!("[LayoutInfo]\nid={layout}\nx=0\ny=0\ndx=90\ndy=90\n{elements}{tabs}");
    let root = "[LayoutInfo]\nid=1\nx=0\ny=0\ndx=whole\ndy=whole\n\
        [a]\ntype=ZTMapView\nid=7000\ndx=whole\ndy=whole\n[b]\ntype=UILayout\nlayout=ui/p.lyt\n\
        [c]\ntype=UILayout\nlayout=ui/c.lyt\nstate=1\n";
    let palette = "[LayoutInfo]\nid=37\nx=0\ny=0\ndx=20\ndy=20\n";
    let mut files = vec![
        ("ui/root.lyt", root.as_bytes().to_vec()),
        ("ui/p.lyt", text.into_bytes()),
        ("ui/c.lyt", palette.as_bytes().to_vec()),
        ("building.ai", BUILDING_AI.as_bytes().to_vec()),
    ];
    let members = follow::members();
    files.extend(members.iter().map(|(n, b)| (n.as_str(), b.clone())));
    let install = Install::new(name, &files);
    let vfs = Vfs::open(&install.0).unwrap();
    let mut tree = Tree::load(&vfs, "ui/root.lyt", 0);
    tree.resolve(200, 120, |_| 12);
    let mut ui = Interface::new(tree, Box::new(Texts));
    ui.show(layout);
    let text = format!(
        "[Characteristics/Integers]\n{ints}[Characteristics/Floats]\ncDefaultCost=2\ncHighCost=150\n\
         [Characteristics/Strings]\ncInfoImageName = ui/z/z\n[Animations]\nidle = ui/z/z.ani\n"
    );
    let mut cat = Catalogue::default();
    cat.push(EntityType {
        class: "building",
        type_name: b"stand".to_vec(),
        subtype: Vec::new(),
        file: None,
        config: Some(std::sync::Arc::new(Config::parse(text.as_bytes()).unwrap())),
        name_id: 0,
        footprint: [1, 1, 1],
        height: 0,
    });
    let world = world((4, 4), |_, e| {
        e.push(entity("building", "stand", 1, centre((1, 1)), 0));
    });
    (ui, vfs, world, cat)
}

fn state(ui: &Interface, id: i32) -> u32 {
    ui.tree.elements[ui.tree.find(id).unwrap()].state
}

#[test]
fn both_panels_show_the_types_information_image_when_shown_only() {
    for (layout, picture) in [(CHARGING, PICTURE), (PLAIN, PLAIN_PICTURE)] {
        let (mut ui, vfs, world, cat) = panel_in("building-panel-picture", layout, "");
        let mut panel = Panel::default();
        panel.select(1, layout);
        let at = ui.tree.find(picture).unwrap();
        let animated = |ui: &Interface| {
            let e = &ui.tree.elements[at];
            (
                e.state & HIDDEN == 0,
                e.look.animation.first().copied().flatten().is_some(),
            )
        };
        panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
        assert_eq!(
            animated(&ui),
            (true, true),
            "the animation named by the type"
        );
        // The element keeps its place and takes the size of the animation.
        let placed = ui.tree.elements[at].placed.unwrap();
        assert_eq!((placed.x, placed.y), (0, 0));
        assert!(placed.dx > 0 && placed.dy > 0);
        // A refresh of the clock leaves it; showing the panel again sets it again.
        ui.set_picture(picture, None);
        panel.clock.force = true;
        panel.refresh(&mut ui, &world, &cat, &vfs, 0);
        assert!(!animated(&ui).0, "a refresh leaves it hidden");
        panel.reselect();
        panel.refresh(&mut ui, &world, &cat, &vfs, 0);
        assert_eq!(animated(&ui), (true, true));
    }
}

#[test]
fn a_type_with_no_information_image_or_a_missing_one_shows_no_picture() {
    let (mut ui, vfs, world, mut cat) = panel_in("building-panel-no-image", CHARGING, "");
    let at = ui.tree.find(PICTURE).unwrap();
    for text in [
        "",
        "[Characteristics/Strings]\ncInfoImageName =\n",
        "[Characteristics/Strings]\ncInfoImageName = ui/nothing/here\n",
    ] {
        cat.types[0].config = Some(std::sync::Arc::new(Config::parse(text.as_bytes()).unwrap()));
        let mut panel = Panel::default();
        panel.select(1, CHARGING);
        let shown = ui.tree.picture(&vfs, "ui/z/z");
        ui.set_picture(PICTURE, shown);
        panel.refresh(&mut ui, &world, &cat, &vfs, 0);
        assert_ne!(ui.tree.elements[at].state & HIDDEN, 0, "{text:?}");
    }
}

#[test]
fn the_name_field_shows_the_stored_name_again_after_a_reselect() {
    let (mut ui, vfs, mut world, cat) = panel_in("building-panel-name", CHARGING, "");
    let mut panel = Panel::default();
    panel.select(1, CHARGING);
    let told = panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
    assert!(told.starts_with("building 1 \"\" "), "{told}");
    let at = world.find(1).unwrap();
    world.zoo.entities[at].common.as_mut().unwrap().name = "Snacks".into();
    ui.set_text(NAME, b"typed");
    panel.reselect();
    let told = panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
    assert!(told.starts_with("building 1 \"Snacks\" "), "{told}");
    assert_eq!(ui.text(NAME).unwrap(), b"Snacks");
    // Nothing selected, nothing to show again.
    panel.deselect();
    panel.reselect();
    assert_eq!(panel.refresh(&mut ui, &world, &cat, &vfs, 0), None);
}

#[test]
fn hiding_the_cost_change_hides_the_buttons_and_disables_the_field() {
    let hidden = |ints: &str, name: &str| {
        let (mut ui, vfs, world, cat) = panel_in(name, CHARGING, ints);
        let mut panel = Panel::default();
        panel.select(1, CHARGING);
        panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
        [UP, DOWN, PRICE].map(|id| (state(&ui, id) & HIDDEN != 0, state(&ui, id) & DISABLED != 0))
    };
    let normal = hidden("cCommerce = 1\n", "building-panel-cost");
    assert_eq!(normal, [(false, false), (false, false), (false, false)]);
    let fixed = hidden(
        "cCommerce = 1\ncHideCostChange = 1\n",
        "building-panel-cost-hidden",
    );
    assert_eq!(fixed, [(true, false), (true, false), (false, true)]);
    let (mut ui, vfs, world, cat) = panel_in(
        "building-panel-fixed-line",
        CHARGING,
        "cCommerce = 1\ncHideCostChange = 1\n",
    );
    let mut panel = Panel::default();
    panel.select(1, CHARGING);
    let told = panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
    assert!(told.contains(" price $2.00 fixed income "), "{told}");
}

#[test]
fn sell_is_always_on_and_pick_up_shows_for_a_moveable_type_only() {
    let buttons = |ints: &str, name: &str, layout| {
        let (mut ui, vfs, world, cat) = panel_in(name, layout, ints);
        let mut panel = Panel::default();
        panel.select(1, layout);
        panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
        [SELL, PLAIN_SELL, PICK_UP].map(|id| {
            let s = state(&ui, id);
            (s & HIDDEN != 0, s & DISABLED != 0)
        })
    };
    let (on, off) = ((false, false), (true, true));
    for (ints, pick) in [
        ("cCommerce = 1\ncMoveable = 1\n", on),
        ("cCommerce = 1\n", off),
        ("cCommerce = 1\ncMoveable = 0\n", off),
        ("cCommerce = 1\ncMoveable = -7\n", off),
        ("cCommerce = 1\ncMoveable = 99999999999\n", off),
    ] {
        let name = format!("building-panel-move-{}", ints.len());
        let got = buttons(ints, &name, CHARGING);
        assert_eq!(got, [on, on, pick], "{ints:?}");
    }
    // The panel of a building that charges nothing has the same rule.
    assert_eq!(
        buttons("cMoveable = 1\n", "building-panel-move-plain", PLAIN),
        [on, on, on]
    );
}

#[test]
fn the_up_button_is_enabled_at_the_economy_maximum_and_not_above() {
    let (mut ui, vfs, mut world, cat) = panel_in("building-panel-max", CHARGING, "cCommerce = 1\n");
    let mut panel = Panel::default();
    panel.select(1, CHARGING);
    for (price, off) in [(100.0, false), (100.25, true)] {
        let live = Live {
            price,
            ..Live::default()
        };
        world.units.buildings.insert(1, live);
        panel.clock.force = true;
        panel.refresh(&mut ui, &world, &cat, &vfs, 0);
        assert_eq!(state(&ui, UP) & DISABLED != 0, off, "{price}");
    }
}

#[test]
fn hiding_the_commerce_info_leaves_everything_below_the_price_alone() {
    let run = |ints: &str, name: &str| {
        let (mut ui, vfs, mut world, mut cat) = panel_in(name, CHARGING, ints);
        // The building sells an item with an icon.
        cat.types[0].config = {
            let text = format!(
                "[Characteristics/Integers]\n{ints}[Sells]\nhotdog\n[Characteristics/Floats]\n\
                 cDefaultCost=2\ncHighCost=150\n[Characteristics/Strings]\ncInfoImageName = ui/z/z\n"
            );
            Some(std::sync::Arc::new(Config::parse(text.as_bytes()).unwrap()))
        };
        cat.items.insert(
            "hotdog".into(),
            crate::building::items::Item {
                id: 6303,
                icon: "ui/z/z".into(),
                ..Default::default()
            },
        );
        world.units.buildings.clear();
        let ids = [TOTALS, MONTHLY].concat();
        for id in ids.iter().chain(&GUESTS).chain([&MONTHS]) {
            ui.set_text(*id, b"layout");
        }
        ui.set_hidden(ITEMS[0], true);
        let mut panel = Panel::default();
        panel.select(1, CHARGING);
        let told = panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
        let texts = ids.iter().chain(&GUESTS).chain([&MONTHS]);
        let kept = texts
            .map(|&id| ui.text(id).unwrap())
            .all(|t| t == b"layout");
        let items = state(&ui, ITEMS[0]) & HIDDEN != 0;
        let tabs = [4575, 4576, 4577]
            .map(|id| (state(&ui, id) & HIDDEN != 0, state(&ui, id) & DISABLED != 0));
        (told, kept, items, tabs)
    };
    let (told, kept, items, tabs) = run(
        "cCommerce = 1\ncIsColorReplaced = 1\n",
        "building-panel-info",
    );
    assert!(!kept && told.contains(" income $0 "), "{told}");
    assert!(!items, "the item icon is shown");
    assert_eq!(tabs, [(false, false); 3]);
    let (told, kept, items, tabs) = run(
        "cCommerce = 1\ncIsColorReplaced = 1\ncHideCommerceInfo = 1\n",
        "building-panel-info-hidden",
    );
    assert!(kept, "the layout's text stays");
    assert!(items, "the item row is not touched");
    assert_eq!(told, "building 1 \"\" price $2.00");
    // The status and finance tabs are hidden and disabled; the colour tab of a colour type stays.
    assert_eq!(tabs, [(true, true), (true, true), (false, false)]);
}

#[test]
fn the_panel_of_a_building_that_charges_nothing_does_not_test_the_commerce_flag() {
    let (mut ui, vfs, world, cat) = panel_in(
        "building-panel-plain-info",
        PLAIN,
        "cHideCommerceInfo = 1\ncHideCostChange = 1\n",
    );
    let mut panel = Panel::default();
    panel.select(1, PLAIN);
    let told = panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
    assert!(told.contains(" months 1"), "{told}");
    assert_eq!(ui.text(PLAIN_MONTHS).unwrap(), b"1");
    assert_eq!(ui.text(PLAIN_GUESTS[0]).unwrap(), b"0");
}

#[test]
fn the_programs_tab_shows_the_upgrades_of_the_type_and_the_current_one() {
    let (mut ui, vfs, mut world, cat) = panel_in("building-panel-programs", PLAIN, "");
    let mut panel = Panel::default();
    let hidden = |ui: &Interface, id| state(ui, id) & HIDDEN != 0;
    // No upgrade: the tab and the buttons are hidden.
    panel.select(1, PLAIN);
    let told = panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
    assert!(hidden(&ui, PROGRAMS_TAB) && UPGRADES.iter().all(|&b| hidden(&ui, b)));
    assert!(!told.contains("upgrades"), "{told}");
    let up = |name, upkeep, adult, child| upgrade::Upgrade {
        name,
        icon: "ui/z/z".into(),
        upkeep,
        adult,
        child,
    };
    upgrade::add(&mut world.units.upgrades, 0, up(31, 0, 5, 3));
    upgrade::add(&mut world.units.upgrades, 0, up(32, 200, 10, -1));
    panel.select(1, PLAIN);
    let told = panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
    // The first is current: its upkeep (also in the panel's own field), both bonuses.
    assert!(
        told.ends_with(" upgrades 2 current 0 upkeep 0 adult 5 child 3"),
        "{told}"
    );
    assert!(!hidden(&ui, PROGRAMS_TAB));
    let pressed = |ui: &Interface| UPGRADES.map(|b| state(ui, b) & SELECTED != 0);
    assert_eq!(pressed(&ui), [true, false, false, false, false]);
    assert_eq!(
        UPGRADES.map(|b| hidden(&ui, b)),
        [false, false, true, true, true]
    );
    assert_eq!(ui.text(PLAIN_UPKEEP).unwrap(), b"$0.00");
    assert_eq!(ui.text(BONUS[0][0]).unwrap(), b"5");
    assert_eq!(ui.text(BONUS[1][0]).unwrap(), b"3");
    // The second: its own numbers, and the child bonus of -1 is hidden with its label and icon.
    assert!(upgrade::choose(&mut world.units, 0, 1, 1));
    panel.clock.force = true;
    let told = panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
    assert!(
        told.contains(" current 1 upkeep 200 adult 10 child -1"),
        "{told}"
    );
    assert_eq!(pressed(&ui), [false, true, false, false, false]);
    assert_eq!(ui.text(PLAIN_UPKEEP).unwrap(), b"$200.00");
    assert_eq!(ui.text(UPGRADE_UPKEEP).unwrap(), b"$200.00");
    assert!(BONUS[0].iter().all(|&e| !hidden(&ui, e)));
    assert!(BONUS[1].iter().all(|&e| hidden(&ui, e)));
    // An index past the list has no current upgrade: nothing is pressed and no bonus is shown.
    world.units.upgrade_index.insert(1, u32::MAX);
    let told = panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
    assert!(told.ends_with(" upgrades 2 current none"), "{told}");
    assert_eq!(pressed(&ui), [false; 5]);
    assert!(BONUS.iter().flatten().all(|&e| hidden(&ui, e)));
}

/// `ints` and the colour page `rep` of a type of the colour groups of [`BUILDING_AI`].
fn coloured(ints: &str, rep: &str) -> String {
    format!(
        "{ints}[colorrep]\ncolor = cr_color\n{rep}[Characteristics/Strings]\ncInfoImageName = ui/z/z\n"
    )
}

const ONE_GROUP: &str = "replace = cr_a\ntitle = 2300\ndefaultpal = p/b.pal\n";
const TWO_GROUPS: &str =
    "replace = cr_a\ntitle = 2300\ndefaultpal = p/b.pal\nreplace = cr_b\ntitle = 2301\n";

/// The panel of a type given as a whole file, selected and refreshed.
fn colour_panel(
    name: &str,
    layout: i32,
    ints: &str,
    rep: &str,
) -> (Interface, Vfs, World, Catalogue, Panel) {
    let (mut ui, vfs, world, mut cat) = panel_in(name, layout, "");
    let text = coloured(&format!("[Characteristics/Integers]\n{ints}"), rep);
    cat.types[0].config = Some(std::sync::Arc::new(Config::parse(text.as_bytes()).unwrap()));
    let mut panel = Panel::default();
    panel.select(1, layout);
    panel.refresh(&mut ui, &world, &cat, &vfs, 0);
    (ui, vfs, world, cat, panel)
}

fn off(ui: &Interface, id: i32) -> (bool, bool) {
    (state(ui, id) & HIDDEN != 0, state(ui, id) & DISABLED != 0)
}

#[test]
fn the_colour_tab_shows_for_a_type_with_colour_replacement_only() {
    for (layout, tab) in [(CHARGING, 4577), (PLAIN, 4677)] {
        for (ints, shown) in [
            ("cIsColorReplaced = 1\n", true),
            ("cIsColorReplaced = 0\n", false),
            ("", false),
            ("cIsColorReplaced = 2\n", false),
            ("cIsColorReplaced = -1\n", false),
            ("cIsColorReplaced = 99999999999\n", false),
        ] {
            let (ui, ..) = colour_panel("building-colour-tab", layout, ints, ONE_GROUP);
            assert_eq!(off(&ui, tab), (!shown, !shown), "{layout} {ints:?}");
        }
    }
}

#[test]
fn a_building_without_a_colour_tab_leaves_the_colour_page_for_the_first_tab() {
    let (mut ui, vfs, world, mut cat, mut panel) = colour_panel(
        "building-colour-leave",
        PLAIN,
        "cIsColorReplaced = 1\n",
        ONE_GROUP,
    );
    ui.set_down(4677, true);
    cat.types[0].config = Some(std::sync::Arc::new(Config::parse(b"").unwrap()));
    panel.reselect();
    panel.refresh(&mut ui, &world, &cat, &vfs, 0);
    assert_eq!(off(&ui, 4677), (true, true));
    assert!(ui.is_down(4675) && !ui.is_down(4677));
}

#[test]
fn the_colour_buttons_show_the_swatch_of_the_chosen_variant_and_the_group_title() {
    let colour = |ui: &Interface, id| ui.fore_color(id).unwrap();
    let (mut ui, vfs, mut world, cat, mut panel) = colour_panel(
        "building-colour-fill",
        PLAIN,
        "cIsColorReplaced = 1\n",
        TWO_GROUPS,
    );
    // Nothing stored: the default variants (`p/b.pal`, and the first of the second group).
    assert_eq!(
        [colour(&ui, 2461), colour(&ui, 2462)],
        [[10, 50, 0], [200, 0, 0]]
    );
    assert_eq!(ui.text(2451).unwrap(), b"Roof");
    assert_eq!(ui.text(2452).unwrap(), b"");
    assert!(
        [2461, 2451, 2462, 2452]
            .iter()
            .all(|&e| off(&ui, e) == (false, false))
    );
    // Stored choices, one of them past the variants (black).
    for (stored, want) in [
        (vec![2, 0], [[10, 20, 99], [200, 0, 0]]),
        (vec![9, 5], [[0; 3]; 2]),
    ] {
        let at = world.find(1).unwrap();
        world.zoo.entities[at].common.as_mut().unwrap().colors = stored;
        panel.reselect();
        panel.refresh(&mut ui, &world, &cat, &vfs, 0);
        assert_eq!([colour(&ui, 2461), colour(&ui, 2462)], want);
    }
}

#[test]
fn fewer_than_two_groups_hide_the_unused_colour_buttons_and_labels() {
    for (rep, hidden) in [(ONE_GROUP, [false, true]), ("", [true, true])] {
        let (ui, ..) = colour_panel("building-colour-few", PLAIN, "cIsColorReplaced = 1\n", rep);
        for (g, hide) in hidden.into_iter().enumerate() {
            assert_eq!(off(&ui, 2461 + g as i32).0, hide, "{rep:?} {g}");
            assert_eq!(off(&ui, 2451 + g as i32).0, hide, "{rep:?} {g}");
        }
        // A hidden button is never hit: it does not hold the never-shown flag off.
        assert_eq!(
            state(&ui, 2462) & crate::ui::layout::NEVER_SHOWN != 0,
            hidden[1]
        );
    }
}

#[test]
fn the_palette_shows_the_swatches_sorted_and_a_press_chooses_the_variant() {
    let (mut ui, vfs, mut world, cat, mut panel) = colour_panel(
        "building-colour-pick",
        CHARGING,
        "cIsColorReplaced = 1\n",
        ONE_GROUP,
    );
    ui.set_hidden(PALETTE, true);
    panel.pick(&mut ui, &world, &cat, &vfs, 0);
    assert!(ui.shown(PALETTE));
    // Red, then green, then blue: rc (10, 20, 99), rb (10, 50, 0), then ra twice.
    let swatches: Vec<_> = SWATCHES
        .map(|id| ui.fore_color(id).unwrap())
        .take(4)
        .collect();
    assert_eq!(
        swatches,
        [[10, 20, 99], [10, 50, 0], [200, 0, 0], [200, 0, 0]]
    );
    // The buttons past the four variants are hidden (and the four shown).
    assert!(
        SWATCHES
            .map(|id| off(&ui, id).0)
            .eq([false, false, false, false].into_iter().chain([true; 20]))
    );
    // A press on the first: its variant is the third of the group, written as the choice.
    let line = panel.choose(&mut ui, &mut world, &cat, &vfs, 0);
    assert_eq!(line.as_deref(), Some("colour 1 0 2"));
    let at = world.find(1).unwrap();
    assert_eq!(world.zoo.entities[at].common.as_ref().unwrap().colors, [2]);
    assert!(world.take_dirty(), "the picture is due");
    assert_eq!(ui.fore_color(2461), Some([10, 20, 99]));
    assert!(!ui.shown(PALETTE));
    // Another press needs a palette that is open.
    assert_eq!(panel.choose(&mut ui, &mut world, &cat, &vfs, 0), None);
}

#[test]
fn equal_swatches_choose_the_first_variant_of_the_group_and_a_bad_press_changes_nothing() {
    let (mut ui, vfs, mut world, cat, mut panel) = colour_panel(
        "building-colour-ties",
        PLAIN,
        "cIsColorReplaced = 1\n",
        TWO_GROUPS,
    );
    // The third and fourth sorted swatches are those of the variants 0 and 3: both choose the
    // first of them.
    for k in [2, 3] {
        panel.pick(&mut ui, &world, &cat, &vfs, 0);
        let line = panel.choose(&mut ui, &mut world, &cat, &vfs, k);
        assert_eq!(line.as_deref(), Some("colour 1 0 0"), "{k}");
    }
    // The second group of a building that stores nothing: the first group is filled in with its
    // default variant.
    let at = world.find(1).unwrap();
    world.zoo.entities[at]
        .common
        .as_mut()
        .unwrap()
        .colors
        .clear();
    panel.pick(&mut ui, &world, &cat, &vfs, 1);
    let line = panel.choose(&mut ui, &mut world, &cat, &vfs, 0);
    assert_eq!(line.as_deref(), Some("colour 1 1 0"));
    assert_eq!(
        world.zoo.entities[at].common.as_ref().unwrap().colors,
        [1, 0]
    );
    // Press numbers past the variants, a group the type lacks, and no building: nothing happens.
    panel.pick(&mut ui, &world, &cat, &vfs, 0);
    for k in [4, 23, 24, usize::MAX] {
        assert_eq!(
            panel.choose(&mut ui, &mut world, &cat, &vfs, k),
            None,
            "{k}"
        );
    }
    assert!(ui.shown(PALETTE));
    panel.pick(&mut ui, &world, &cat, &vfs, 2);
    assert_eq!(
        panel.choose(&mut ui, &mut world, &cat, &vfs, 0),
        None,
        "no third group"
    );
    world.remove(1);
    panel.pick(&mut ui, &world, &cat, &vfs, 0);
    assert_eq!(panel.choose(&mut ui, &mut world, &cat, &vfs, 0), None);
}

#[test]
fn the_enhanced_profile_reads_the_host_mark_and_the_comma_as_a_decimal_point() {
    // A French host: group no-break space, decimal comma. The original reads "12,50" as 12.
    let fr = |text: &[u8], decimal: &[u8]| typed(text, b"$", b"\xa0", decimal);
    assert_eq!([fr(b"12,50", b""), fr(b"12,50", b",")], [12.0, 12.5]);
    assert_eq!(fr(b"1\xa0234,5\xa0$", b","), 1234.5);
    // The point still works, a second mark ends the number, a negative number keeps its sign.
    assert_eq!(
        [fr(b"12.5", b","), fr(b"1,2,3", b","), fr(b"-3,5", b",")],
        [12.5, 1.2, -3.5]
    );
    // A German host: the point is the group and the comma the mark.
    assert_eq!(typed(b"1.234,5", b"$", b".", b","), 1234.5);
    // Nothing, no number, a lone mark and a huge number.
    assert_eq!(
        [
            fr(b"", b","),
            fr(b"abc", b","),
            fr(b",", b","),
            fr(b",5", b",")
        ],
        [0.0, 0.0, 0.0, 0.5]
    );
    assert!(fr(b"1e999,5", b",").is_infinite());
    // Only the Enhanced profile has a mark: the Original one is empty.
    assert_eq!(decimal(false), b"");
    assert_eq!(decimal(true), format::money_decimal().as_bytes());
}

#[test]
fn a_trailing_mark_with_one_or_two_digits_is_the_decimal_mark_on_every_host() {
    // A "." host (group ",") and a "," host (group "."), each reading both marks.
    let hosts: [(&[u8], &[u8]); 2] = [(b",", b"."), (b".", b",")];
    for (group, decimal) in hosts {
        let t = |text: &[u8]| typed(text, b"$", group, decimal);
        assert_eq!(
            [t(b"12,50"), t(b"12.50"), t(b"$12,5"), t(b"1,2")],
            [12.5, 12.5, 12.5, 1.2]
        );
        // Three digits are a group mark; a lone mark and no digits read 0.
        assert_eq!([t(b"1,250"), t(b"1.250")], [1250.0, 1250.0]);
        assert_eq!([t(b","), t(b"12,"), t(b"-3,50")], [0.0, 12.0, -3.5]);
    }
    // The group mark before the decimal one is still cut, and the original reads none of it.
    assert_eq!(typed(b"1,234,50", b"$", b",", b"."), 1234.5);
    assert_eq!(typed(b"12,50", b"$", b",", b""), 1250.0);
}

#[test]
fn a_type_with_hide_regular_info_shows_only_its_colour_page_and_the_other_title() {
    let hidden = |ui: &Interface, id| state(ui, id) & HIDDEN != 0;
    let run = |name: &str, ints: &str| {
        let (mut ui, vfs, world, cat) = panel_in(name, PLAIN, ints);
        let mut panel = Panel::default();
        panel.select(1, PLAIN);
        panel.refresh(&mut ui, &world, &cat, &vfs, 0);
        let hides = [PLAIN_SELL, 4675, 4677, PROGRAMS_TAB].map(|id| hidden(&ui, id));
        let title = ui.text(PLAIN_TITLE).unwrap_or_default();
        (hides, state(&ui, 4677) & SELECTED != 0, title)
    };
    let stage = "cIsColorReplaced = 1\ncHideRegularInfo = 1\ncAlternatePanelTitle = 1\n";
    assert_eq!(
        run("building-panel-stage", stage),
        ([true; 4], true, b"Stage".to_vec())
    );
    // Any other value of the flag, or the flag missing, leaves the panel whole; the title is the
    // one the key names, from 0, and an index outside the list leaves the title alone.
    for (ints, title) in [
        (
            "cIsColorReplaced = 1\ncHideRegularInfo = 2\n",
            &b"Building"[..],
        ),
        (
            "cIsColorReplaced = 1\ncHideRegularInfo = -1\ncAlternatePanelTitle = 0\n",
            b"Building",
        ),
        ("cAlternatePanelTitle = 1\n", b"Stage"),
        ("cAlternatePanelTitle = 2\n", b"Building"),
        ("cAlternatePanelTitle = -1\n", b"Building"),
        ("cAlternatePanelTitle = 2147483647\n", b"Building"),
    ] {
        let (hides, chosen, shown) = run("building-panel-stage-off", ints);
        assert_eq!(
            (hides[0], hides[1], chosen, shown.as_slice()),
            (false, false, false, title),
            "{ints}"
        );
    }
    // Hidden, and the colour tab chosen though the type has no such colours.
    let (hides, chosen, _) = run("building-panel-stage-plain", "cHideRegularInfo = 1\n");
    assert_eq!(
        (hides[0], hides[1], hides[2], chosen),
        (true, true, true, true)
    );
}

#[test]
fn the_clocks_refresh_of_the_other_panel_writes_its_figures_only() {
    let (mut ui, vfs, mut world, cat) = panel_in("building-panel-clocked", PLAIN, "");
    let mut panel = Panel::default();
    panel.select(1, PLAIN);
    panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
    // A name being typed, and a tab the player chose.
    ui.set_text(PLAIN_NAME, b"Typed");
    ui.set_button(PROGRAMS_TAB, true, true);
    let shown = state(&ui, PROGRAMS_TAB);
    let up = upgrade::Upgrade {
        name: 31,
        icon: "ui/z/z".into(),
        upkeep: 0,
        adult: 5,
        child: 3,
    };
    upgrade::add(&mut world.units.upgrades, 0, up);
    let kind = Kind::of(type_at(&world, &cat, 0).unwrap(), 1.0);
    let live = Live {
        guests: [1, 2, 9],
        built: 0,
        ..Live::new(&kind)
    };
    world.units.buildings.insert(1, live);
    panel.clocked = true;
    let told = panel.refresh(&mut ui, &world, &cat, &vfs, 40 * 86_400_000);
    assert!(told.unwrap().contains("total 9 months 2"));
    assert_eq!(ui.text(PLAIN_GUESTS[2]).unwrap(), b"9");
    assert_eq!(ui.text(PLAIN_MONTHS).unwrap(), b"2");
    assert_eq!(ui.text(PLAIN_NAME).unwrap(), b"Typed");
    assert_eq!(state(&ui, PROGRAMS_TAB), shown);
    // The flag is for one refresh: the next one is a full one and shows the new tab.
    panel.refresh(&mut ui, &world, &cat, &vfs, 0);
    assert_ne!(state(&ui, PROGRAMS_TAB), shown);
}
