use super::*;
use crate::entity::Catalogue;
use crate::timing::Calendar;
use crate::vfs::Vfs;

fn keys() -> Keys {
    Keys::read(
        &|key, fallback| match key {
            "cMaxHits" => 500,
            "cHabitatPreference" => 50,
            "cPctHabitat" => 10,
            _ => fallback,
        },
        &Default::default(),
    )
}

fn animal() -> Animal {
    Animal {
        happiness: 98,
        hunger: 70,
        health: 250,
        ..Animal::default()
    }
}

#[test]
fn the_bars_follow_the_formulas_of_the_panel() {
    let b = bars(&animal(), &keys(), 91, false);
    // (98 + 100) * 100 / 200, 100 - 70, 250 * 100 / 500, the rating itself.
    assert_eq!(
        b,
        Bars {
            values: [99, 30, 50, 91],
            level: 2
        }
    );
    let b = bars(
        &Animal {
            happiness: -100,
            hunger: 100,
            health: 0,
            ..animal()
        },
        &keys(),
        0,
        false,
    );
    assert_eq!(b.values, [0, 0, 0, 0]);
    let full = Animal {
        happiness: 100,
        hunger: 0,
        health: 500,
        ..animal()
    };
    assert_eq!(
        bars(&full, &keys(), 100, false).values,
        [100, 100, 100, 100]
    );
}

#[test]
fn an_egg_shows_happiness_hunger_and_suitability_full() {
    let egg = Animal {
        egg: true,
        ..animal()
    };
    let b = bars(&egg, &keys(), 20, false);
    assert_eq!(
        b.values,
        [100, 100, 50, 100],
        "the health bar keeps its formula"
    );
}

#[test]
fn the_suitability_colour_follows_the_habitat_check() {
    let level = |a: &Animal, rating, carried| bars(a, &keys(), rating, carried).level;
    // Very unhappy below 10% of the preference (5), unhappy below 50, else green.
    assert_eq!(level(&animal(), 4, false), 0);
    assert_eq!(level(&animal(), 5, false), 1);
    assert_eq!(level(&animal(), 49, false), 1);
    assert_eq!(level(&animal(), 50, false), 2);
    // A carried animal is never unhappy, but it can still be very unhappy.
    let egg = Animal {
        egg: true,
        ..animal()
    };
    assert_eq!(level(&egg, 20, false), 2);
    assert_eq!(level(&animal(), 20, true), 2);
    assert_eq!(level(&animal(), 0, true), 0);
}

#[test]
fn an_egg_very_unhappy_shows_a_green_suitability_bar() {
    let egg = Animal {
        egg: true,
        ..animal()
    };
    let level = |rating| bars(&egg, &keys(), rating, false).level;
    // The egg shows 100, so the transitions (r + 1, r + 2) of a very unhappy egg stay above it.
    assert_eq!(level(0), 2);
    assert_eq!(level(4), 2);
    assert_eq!(level(-5), 2);
    assert_eq!(level(i32::MIN), 2);
}

#[test]
fn a_species_without_limits_or_with_huge_values_gives_numbers_not_panics() {
    let k = Keys::read(&|_, _| 0, &Default::default());
    let wild = Animal {
        happiness: i32::MAX,
        hunger: i32::MIN,
        health: i32::MAX,
        ..Animal::default()
    };
    let b = bars(&wild, &k, i32::MAX, false);
    assert_eq!(
        b.values[2],
        i32::MAX,
        "no health limit: the value saturates"
    );
    assert_eq!(percent(i32::MAX, i32::MIN, i32::MAX), 100);
    assert_eq!(
        percent(5, 7, 7),
        -200,
        "limits that meet do not divide by zero"
    );
}

#[test]
fn the_time_ago_has_three_bands_by_the_hours_of_calendar_time() {
    let at = |hours: i64| band(hours * HOUR, 0);
    assert_eq!(
        [at(0), at(1439), at(1440), at(8640), at(8641)],
        [0, 0, 1, 1, 2]
    );
    assert_eq!(band(0, i64::MAX), 0, "a date in the future is recent");
    assert_eq!(band(i64::MAX, 0), 2, "huge");
}

#[test]
fn a_unit_stamped_in_2000_reads_its_age_in_2001() {
    // Fed 1,500 hours before the start (early November 2000), read at the start: 62 days ago.
    let now = Calendar::at(0).elapsed_ms();
    let then = Calendar::at(-1500 * HOUR).elapsed_ms();
    assert_eq!(band(now, then), 1);
    assert_eq!(band(now, Calendar::at(-9000 * HOUR).elapsed_ms()), 2);
}

use crate::fixtures::Install;
use crate::panel::follow::tests as follow;
use crate::ui::draw::Strings;
use crate::ui::layout::{DISABLED, HIDDEN, Tree};
use crate::unit::testing::{centre, entity, world};

struct Texts;

impl Strings for Texts {
    fn string(&self, id: i32) -> String {
        match id {
            3104 => "Mood %d".into(),
            3116 | 3119 => "Recently".into(),
            10098 => "Look %s".into(),
            3117 | 3120 => "A while".into(),
            _ => String::new(),
        }
    }

    fn text_entry(&self, _: &[u8]) -> Vec<u8> {
        vec![]
    }
}

fn tga() -> Vec<u8> {
    let mut out = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 24, 0x20];
    out.extend([0, 255, 0]);
    out
}

/// A button with a `helpid` per line of `helps` and `pictures` animations.
fn tipped(id: i32, helps: &str, pictures: usize) -> String {
    let helps: String = helps.lines().map(|h| format!("helpid={h}\n")).collect();
    let pictures = "animation=ui/a/a\n".repeat(pictures);
    format!("[k{id}]\ntype=UIButton\nid={id}\nx=0\ny=0\ndx=4\ndy=4\n{helps}{pictures}")
}

/// A panel with the elements the refresh fills, and a map with a zebra (1), a guest (2) and an
/// egg (3).
fn panel_in_game(name: &str) -> (Interface, Vfs, World) {
    let bar = |id: i32| {
        format!("[b{id}]\ntype=UIStatusImage\nid={id}\nx=0\ny=0\ndx=10\ndy=2\nimage=ui/g.tga\n")
    };
    let text = |id: i32| format!("[t{id}]\ntype=UIText\nid={id}\nx=0\ny=0\ndx=10\ndy=4\n");
    let button = |id: i32| format!("[u{id}]\ntype=UIButton\nid={id}\nx=0\ny=0\ndx=4\ndy=4\n");
    let layout = [3104, 3108, 3106, 3110].map(bar).concat()
        + &[3176, 3177, 3178, 3179].map(text).concat()
        + &[3111, 3115, 3114].map(button).concat()
        // The icons and buttons whose tooltips and pictures follow the keeper kind.
        + &[(3107, "3107\n3843\n3899"), (3109, "3109\n3844\n3898"), (3197, "3197\n3199")]
            .map(|(id, helps)| tipped(id, helps, 0))
            .concat()
        + &tipped(3122, "3123\n3124\n3125", 3)
        + "[s]\ntype=UIImageSet\nid=3172\nx=0\ny=0\nimage=ui/g.tga\nimage=ui/g.tga\n";
    let layout = format!("[LayoutInfo]\nid=6\nx=0\ny=0\ndx=40\ndy=40\n{layout}");
    let root = "[LayoutInfo]\nid=1\nx=0\ny=0\ndx=whole\ndy=whole\n\
        [a]\ntype=ZTMapView\nid=7000\ndx=whole\ndy=whole\n[b]\ntype=UILayout\nlayout=ui/p.lyt\n";
    let mut files = vec![
        ("ui/root.lyt", root.as_bytes().to_vec()),
        ("ui/p.lyt", layout.into_bytes()),
        ("ui/g.tga", tga()),
    ];
    let members = follow::members();
    files.extend(members.iter().map(|(n, b)| (n.as_str(), b.clone())));
    let install = Install::new(name, &files);
    let vfs = Vfs::open(&install.0).unwrap();
    let mut tree = Tree::load(&vfs, "ui/root.lyt", 0);
    tree.resolve(100, 80, |_| 12);
    let mut ui = Interface::new(tree, Box::new(Texts));
    ui.show(6);
    let world = world((4, 4), |_, e| {
        e.push(entity("animals", "zebra", 1, centre((1, 1)), 0));
        e.push(entity("guests", "guest", 2, centre((2, 1)), 0));
        e.push(entity("animals", "egg", 3, centre((1, 2)), 0));
    });
    (ui, vfs, world)
}

fn flags(ui: &Interface, id: i32) -> u32 {
    ui.tree.elements[ui.tree.find(id).unwrap()].state
}

#[test]
fn a_refresh_writes_the_bars_the_time_rows_and_the_buttons_and_tells_what_changed() {
    let (mut ui, vfs, mut world) = panel_in_game("animal-panel-refresh");
    let cat = Catalogue::default();
    let Part::Animal(a) = &mut world.units.get_mut(1).unwrap().part else {
        panic!("not an animal");
    };
    (a.happiness, a.hunger, a.health) = (98, 70, 250);
    let mut panel = Panel::default();
    // No selection, no such entity, and an entity that is not an animal: nothing.
    for id in [None, Some(99), Some(2)] {
        panel.selected = id;
        assert_eq!(panel.refresh(&mut ui, &world, &cat, &vfs, 0), None);
    }
    panel.select(1);
    let told = panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
    assert_eq!(
        told,
        "animal 1 \"\" happiness 99 hunger 30 health 50 suitability 0 fed Recently slept Recently"
    );
    let el = &ui.tree.elements[ui.tree.find(3104).unwrap()];
    assert_eq!(
        ui.string(el.help_id[0]),
        "Mood 99",
        "the tooltip the pointer shows holds the value"
    );
    assert_eq!(ui.text(3177).unwrap(), b"Recently");
    assert_eq!(flags(&ui, 3176) & HIDDEN, 0);
    assert_eq!(flags(&ui, 3111) & DISABLED, 0);
    assert_eq!(
        panel.refresh(&mut ui, &world, &cat, &vfs, 0),
        None,
        "unchanged"
    );
    // A scenario that forbids sales disables the sell button alone, and allows it again.
    panel.no_sale = true;
    panel.refresh(&mut ui, &world, &cat, &vfs, 0);
    assert_ne!(flags(&ui, 3111) & DISABLED, 0);
    assert_eq!(flags(&ui, 3115) & DISABLED, 0);
    panel.no_sale = false;
    panel.refresh(&mut ui, &world, &cat, &vfs, 0);
    assert_eq!(flags(&ui, 3111) & DISABLED, 0);
    // The thoughts about it, five at most, are told by their ids, newest first.
    for text in [10096, 10098, 10098, 10098, 10098, 10098] {
        world
            .units
            .think(2, text, (text == 10098).then_some(1), None);
    }
    world.units.think(2, 10100, Some(3), None);
    let told = panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
    assert!(
        told.ends_with("thoughts [10098, 10098, 10098, 10098, 10098]"),
        "{told}"
    );
    panel.select(3);
    let told = panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
    assert!(told.ends_with("thoughts [10100]"), "{told}");
    panel.select(1);
    panel.refresh(&mut ui, &world, &cat, &vfs, 0);
    // 1500 hours later the rows read "a while"; a carried animal cannot be sold.
    world.units.get_mut(1).unwrap().carried = true;
    let told = panel
        .refresh(&mut ui, &world, &cat, &vfs, 1500 * HOUR)
        .unwrap();
    assert!(told.contains("fed A while slept A while"), "{told}");
    for id in [3111, 3115, 3197] {
        assert_ne!(flags(&ui, id) & DISABLED, 0, "{id}");
    }
    // An egg hides the time rows and shows its bars full.
    let Part::Animal(egg) = &mut world.units.get_mut(3).unwrap().part else {
        panic!("not an animal");
    };
    egg.egg = true;
    panel.select(3);
    let told = panel.refresh(&mut ui, &world, &cat, &vfs, 0).unwrap();
    assert!(told.contains("happiness 100 hunger 100"), "{told}");
    for id in [3176, 3177, 3178, 3179] {
        assert_ne!(flags(&ui, id) & HIDDEN, 0, "{id}");
    }
}

#[test]
fn the_follow_button_shows_the_types_picture_when_shown_and_when_forced_only() {
    let (mut ui, vfs, mut world) = panel_in_game("animal-panel-follow");
    let cat = follow::catalogue("animals", "zebra");
    let mut panel = Panel::default();
    panel.select(1);
    let shown = |ui: &Interface| follow::shown(ui, FOLLOW);
    assert_eq!(shown(&ui), (false, None), "blank until shown");
    panel.clock.due(0, true, PERIOD);
    panel.refresh(&mut ui, &world, &cat, &vfs, 0);
    let first = shown(&ui);
    assert!(first.0, "set when the panel is shown");
    // The picture is the type's: what the unit plays does not change it.
    let unit = world.units.get_mut(1).unwrap();
    (unit.animation.name, unit.animation.frame) = ("walk".into(), 1);
    ui.set_icon(FOLLOW, None);
    assert!(!panel.clock.due(1, false, PERIOD));
    panel.refresh(&mut ui, &world, &cat, &vfs, 0);
    assert_eq!(shown(&ui), (false, None), "an ordinary refresh leaves it");
    panel.clock.force = true;
    assert!(panel.clock.due(1, false, PERIOD));
    panel.refresh(&mut ui, &world, &cat, &vfs, 0);
    assert_eq!(shown(&ui), first, "a forced one sets it again");
    ui.set_icon(FOLLOW, None);
    assert!(panel.clock.due(PERIOD, true, PERIOD));
    panel.refresh(&mut ui, &world, &cat, &vfs, 0);
    assert_eq!(shown(&ui), (false, None), "a periodic one does not");
}

#[test]
fn the_follow_button_of_an_egg_or_a_crated_animal_shows_its_own_animation() {
    let (mut ui, vfs, mut world) = panel_in_game("animal-panel-follow-egg");
    let all = "idle = ui/z/z.ani\negg_idle = ui/y/y.ani\nbox_idle = ui/x/x.ani\n";
    let cat = follow::animals_catalogue("animals", "zebra", all);
    let mut panel = Panel::default();
    let mut icon = |ui: &mut Interface, world: &mut World, egg, crated| {
        let Part::Animal(a) = &mut world.units.get_mut(1).unwrap().part else {
            panic!("not an animal");
        };
        (a.egg, a.crated) = (egg, crated);
        panel.select(1);
        panel.refresh(ui, world, &cat, &vfs, 0);
        ui.tree.elements[ui.tree.find(FOLLOW).unwrap()].look.icon
    };
    let idle = icon(&mut ui, &mut world, false, false);
    let egg = icon(&mut ui, &mut world, true, false);
    let boxed = icon(&mut ui, &mut world, false, true);
    assert!(idle.is_some() && egg.is_some() && boxed.is_some());
    assert!(idle != egg && idle != boxed && egg != boxed);
}

/// A catalogue whose zebra has the keeper `keeper`, none when it is 0.
fn kept_by(keeper: i32) -> Catalogue {
    let keys = if keeper == 0 {
        String::new()
    } else {
        format!("cKeeper={keeper}")
    };
    let mut cat = Catalogue::default();
    cat.push(crate::fixtures::unit_ty("animals", "zebra", "", 0, &keys));
    cat
}

/// What the keeper-kind elements show: the tooltips of 3107, 3109, 3197 and 3122, and the picture
/// of 3122.
fn kind_view(ui: &Interface) -> ([i32; 4], usize) {
    let el = |id| &ui.tree.elements[ui.tree.find(id).unwrap()];
    let tips = [3107, 3109, 3197, 3122].map(|id| el(id).help_id[0]);
    (tips, el(3122).look.shown)
}

#[test]
fn the_tooltips_and_the_recommendations_picture_follow_the_keeper_kind() {
    let (mut ui, vfs, world) = panel_in_game("animal-panel-kind");
    let mut panel = Panel::default();
    for (keeper, want) in [
        (9500, ([3107, 3109, 3197, 3123], 0)),
        (9551, ([3843, 3844, 3199, 3124], 1)),
        // The exhibit button has no third tooltip: it keeps the scientist's.
        (9552, ([3899, 3898, 3199, 3125], 2)),
        // Any other value is the zookeeper's, and no value at all too.
        (9553, ([3107, 3109, 3197, 3123], 0)),
        (-1, ([3107, 3109, 3197, 3123], 0)),
        (i32::MAX, ([3107, 3109, 3197, 3123], 0)),
        (0, ([3107, 3109, 3197, 3123], 0)),
    ] {
        let cat = kept_by(keeper);
        panel.select(1);
        panel.refresh(&mut ui, &world, &cat, &vfs, 0);
        assert_eq!(kind_view(&ui), want, "{keeper}");
    }
}

#[test]
fn an_index_outside_the_list_leaves_the_exhibit_tooltip_and_the_button_picture_alone() {
    let (mut ui, _, _) = panel_in_game("animal-panel-outside");
    for id in [3197, 3122] {
        assert!(!ui.use_tooltip(id, 5), "{id}");
        assert!(!ui.use_tooltip(id, usize::MAX), "{id}");
    }
    assert!(!ui.use_tooltip(9999, 0), "no such element");
    assert!(ui.use_tooltip(3197, 1));
    assert!(!ui.use_tooltip(3197, 2));
    assert_eq!(kind_view(&ui).0[2], 3199, "kept");
    assert!(ui.set_image(3122, 2));
    assert!(!ui.set_image(3122, 3));
    assert_eq!(kind_view(&ui).1, 2, "kept");
    // The list is kept: an earlier entry can be used again.
    assert!(ui.use_tooltip(3197, 0));
    assert_eq!(kind_view(&ui).0[2], 3197);
}

#[test]
fn a_marine_animal_keeps_the_exhibit_tooltip_of_the_animal_shown_before_it() {
    let (mut ui, vfs, world) = panel_in_game("animal-panel-marine-bug");
    let mut panel = Panel::default();
    let mut tip = |keeper: i32| {
        panel.select(1);
        panel.refresh(&mut ui, &world, &kept_by(keeper), &vfs, 0);
        kind_view(&ui).0[2]
    };
    assert_eq!(tip(9552), 3197, "never filled");
    assert_eq!(tip(9551), 3199);
    assert_eq!(tip(9552), 3199, "after a scientist's animal");
    assert_eq!(tip(9500), 3197);
    assert_eq!(tip(9552), 3197, "after a zookeeper's");
}

#[test]
fn with_the_fixes_a_marine_animals_exhibit_button_shows_the_first_tooltip() {
    let (mut ui, vfs, mut world) = panel_in_game("animal-panel-marine-fixed");
    world.fixes = true;
    let mut panel = Panel::default();
    let mut tip = |keeper: i32| {
        panel.select(1);
        panel.refresh(&mut ui, &world, &kept_by(keeper), &vfs, 0);
        kind_view(&ui).0[2]
    };
    assert_eq!(tip(9551), 3199);
    assert_eq!(tip(9552), 3197, "after a scientist's animal");
    assert_eq!(tip(9500), 3197);
    assert_eq!(tip(9552), 3197, "after a zookeeper's");
}

#[test]
fn the_clocks_refreshes_leave_the_recommendations_button_alone() {
    let (mut ui, vfs, world) = panel_in_game("animal-panel-kind-show");
    let mut panel = Panel::default();
    panel.select(1);
    panel.refresh(&mut ui, &world, &kept_by(9551), &vfs, 0);
    assert_eq!(kind_view(&ui), ([3843, 3844, 3199, 3124], 1));
    // The same panel, now for a scientist's animal, without being shown again.
    panel.refresh(&mut ui, &world, &kept_by(9552), &vfs, 0);
    assert_eq!(kind_view(&ui), ([3899, 3898, 3199, 3124], 1));
    panel.select(1);
    panel.refresh(&mut ui, &world, &kept_by(9552), &vfs, 0);
    assert_eq!(kind_view(&ui), ([3899, 3898, 3199, 3125], 2));
}

#[test]
fn an_egg_has_the_tooltips_of_its_keeper_kind_too() {
    let (mut ui, vfs, mut world) = panel_in_game("animal-panel-kind-egg");
    let Part::Animal(egg) = &mut world.units.get_mut(3).unwrap().part else {
        panic!("not an animal");
    };
    egg.egg = true;
    let mut cat = Catalogue::default();
    cat.push(crate::fixtures::unit_ty(
        "animals",
        "egg",
        "",
        0,
        "cKeeper=9551",
    ));
    let mut panel = Panel::default();
    panel.select(3);
    panel.refresh(&mut ui, &world, &cat, &vfs, 0);
    assert_eq!(kind_view(&ui).0[0], 3843);
}

fn rv_short_lists(picture: bool) {
    let (mut ui, vfs, mut world) = panel_in_game("animal-panel-short");
    world.fixes = true;
    for id in [3107, 3109, 3122] {
        let i = ui.tree.find(id).unwrap();
        ui.tree.elements[i].helps.truncate(2);
        ui.tree.elements[i].look.animation.truncate(2);
    }
    let mut panel = Panel::default();
    let mut view = |keeper: i32| {
        panel.select(1);
        panel.refresh(&mut ui, &world, &kept_by(keeper), &vfs, 0);
        kind_view(&ui)
    };
    assert_eq!(view(9551), ([3843, 3844, 3199, 3124], 1));
    let (tips, shown) = view(9552);
    match picture {
        true => assert_eq!(shown, 0),
        false => assert_eq!(tips, [3107, 3109, 3197, 3123]),
    }
}

#[test]
fn rv_short_lists_tooltips_use_the_first_entry_with_the_fixes() {
    rv_short_lists(false);
}

#[test]
fn rv_short_lists_picture_use_the_first_entry_with_the_fixes() {
    rv_short_lists(true);
}

#[test]
fn a_bar_tooltip_shows_its_value() {
    let (mut ui, vfs, mut world) = panel_in_game("animal-panel-bar-tip");
    let Part::Animal(a) = &mut world.units.get_mut(1).unwrap().part else {
        panic!("not an animal");
    };
    a.happiness = 40;
    let mut panel = Panel::default();
    panel.select(1);
    let told = panel.refresh(&mut ui, &world, &Catalogue::default(), &vfs, 0);
    let told = told.unwrap();
    let shown = told.split(" happiness ").nth(1).unwrap();
    let shown = shown.split(' ').next().unwrap();
    let el = &ui.tree.elements[ui.tree.find(3104).unwrap()];
    let tip = ui.string(el.help_id[0]);
    assert_eq!(tip, format!("Mood {shown}"));
    assert!(!tip.contains('%'), "the placeholder is filled");
}
