//! The scenario and freeform screens on made-up layouts, lists and texts.

use super::*;
use crate::app::Mouse;
use crate::fixtures::Install;
use crate::lists::Status;
use crate::lists::{freeform_list, scenario_list};
use crate::menu::{Request, Start};
use crate::money::StartCash;
use crate::scenario::{Ended, Line, Objective};
use crate::ui::draw::Strings as UiStrings;
use crate::ui::layout::{DISABLED, HIDDEN, Picture, Tree};

/// Made-up texts.
struct Texts;

impl UiStrings for Texts {
    fn string(&self, id: i32) -> String {
        match id {
            16001 => "Alpha",
            16002 => "Beta",
            16003 => "Gamma",
            27001 => "Map One",
            27002 => "Map Two",
            22100 => "#",
            9100 => "Timer",
            9101 => "Goal One",
            9102 => "Goal Two",
            11536 => "Easy",
            11537 => "Mid",
            11538 => "Hard",
            _ => "",
        }
        .into()
    }

    fn text_entry(&self, name: &[u8]) -> Vec<u8> {
        match name {
            b"STORY_A" => &b"Story A"[..],
            b"STORY_LOCK" => b"Locked story",
            b"STORY_WIN" => b"You won",
            b"STORY_LOSE" => b"You lost",
            b"DESC_1" => b"About map one",
            _ => b"",
        }
        .to_vec()
    }
}

fn tga() -> Vec<u8> {
    vec![
        0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 2, 0, 24, 0x20, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2,
        3, 1, 2, 3, 1, 2, 3,
    ]
}

const SCENARIOS: &str = "[aa]\nname=16001\nscenario=s/aa.scn\nunlocks=aa\n\
    [ab]\nname=16002\nscenario=s/ab.scn\nunlocks=ab\nlocks=aa\n\
    [ac]\nname=16003\nscenario=s/missing.scn\nunlocks=ac\n";

/// A window of 120 x 140 pixels with the screens of the menu: both lists have rows of 16 pixels
/// (their small icon slot) at the left of the window, Play and the spinners are 10 x 10 buttons.
fn fixture(name: &str, scn: bool, free: bool) -> (Install, Vfs, Interface) {
    let root = "[LayoutInfo]\nid=1\nx=0\ny=0\ndx=whole\ndy=whole\n\
        [a]\ntype=ZTMapView\nid=7000\ndx=whole\ndy=whole\n\
        [b]\ntype=UILayout\nlayout=ui/scenario.lyt\n\
        [c]\ntype=UILayout\nlayout=ui/mapselec.lyt\n";
    let button = "type=UIButton\ndx=10\ndy=10\ncolorasicon=1\n";
    let scenario = format!(
        "[LayoutInfo]\nid=32\nlayer=3\nx=0\ny=0\ndx=whole\ndy=whole\nstate=1\n\
         [a]\ntype=UIImage\nid=50001\nx=70\ny=0\n\
         [b]\ntype=UIListBox\nid=50002\nx=0\ny=20\ndx=60\ndy=64\nminiconwidth=8\nminiconheight=16\n\
         handledoubleclicks=1\nstate=131072\nborder=0\n\
         [c]\ntype=UIText\nid=50004\nx=0\ny=90\ndx=60\ndy=20\n\
         [f]\ntype=UIListBox\nid=50006\nx=70\ny=60\ndx=40\ndy=64\nminiconwidth=8\nminiconheight=32\n\
         state=262144\nborder=0\n\
         [d]\nid=50008\nx=70\ny=20\n{button}\
         [e]\nid=50009\nx=70\ny=40\naction=2\ntarget=-1\n{button}"
    );
    let freeform = format!(
        "[LayoutInfo]\nid=39\nlayer=3\nx=0\ny=0\ndx=whole\ndy=whole\nstate=1\n\
         [a]\ntype=UIImage\nid=11501\nx=70\ny=0\n\
         [b]\ntype=UIListBox\nid=11504\nx=0\ny=20\ndx=60\ndy=64\nhandledoubleclicks=1\n\
         state=131072\nborder=0\n\
         [c]\ntype=UIText\nid=11507\nx=0\ny=90\ndx=60\ndy=20\n\
         [d]\ntype=UIEditableText\nid=11510\nx=0\ny=115\ndx=60\ndy=14\nnumeric=1\ncharlimit=8\n\
         [e]\nid=11511\nx=70\ny=60\n{button}\
         [f]\nid=11512\nx=70\ny=75\n{button}\
         [g]\ntype=UIText\nid=11531\nx=0\ny=130\ndx=60\ndy=10\n\
         [h]\nid=11513\nx=70\ny=20\n{button}\
         [i]\nid=11514\nx=70\ny=40\naction=2\ntarget=-1\n{button}\
         [j]\ntype=UIText\nid=11503\nx=0\ny=0\ndx=60\ndy=10\n"
    );
    let mut files: Vec<(&str, Vec<u8>)> = vec![
        ("ui/root.lyt", root.as_bytes().to_vec()),
        ("ui/scenario.lyt", scenario.into_bytes()),
        ("ui/mapselec.lyt", freeform.into_bytes()),
        ("ui/pic1.tga", tga()),
        ("ui/lock.tga", tga()),
        ("ui/lose.tga", tga()),
        ("ui/p.tga", tga()),
        ("ui/c.tga", tga()),
        ("ui/f.tga", tga()),
        ("ui/clock.tga", tga()),
    ];
    if scn {
        files.extend([
            ("scenar01.cfg", SCENARIOS.as_bytes().to_vec()),
            (
                "s/aa.scn",
                b"[desc]\npicture=ui/pic1.tga\nstory=STORY_A\nlockedpicture=ui/lock.tga\n\
                  lockedstory=STORY_LOCK\nwinpicture=ui/pic1.tga\nwinstory=STORY_WIN\n\
                  losepicture=ui/lose.tga\nlosestory=STORY_LOSE\niconp=ui/p.tga\niconc=ui/c.tga\niconf=ui/f.tga\n\
                  [duration]\nnummonths=6\ntext=9100\nicon=ui/clock.tga\n\
                  [goals]\ngoal=g1\ngoal=g2\n[g1]\ntext=9101\nrulea=99\narga=5\nvalue=10\n\
                  [g2]\ntext=9102\nrulea=99\narga=5\nvalue=10\n\
                  [start]\nsavegame=maps/a.zoo\nsetcash=100000\naddcash=200.5\nreset=1\n"
                    .to_vec(),
            ),
            (
                "s/ab.scn",
                b"[desc]\npicture=ui/none.tga\nstory=\nlockedpicture=ui/lock.tga\n\
                  lockedstory=STORY_LOCK\niconp=ui/p.tga\niconc=ui/c.tga\niconf=ui/f.tga\n\
                  [duration]\nicon=ui/clock.tga\n[goals]\ngoal=g1\n[g1]\ntext=9101\nrulea=99\narga=5\nvalue=10\n"
                    .to_vec(),
            ),
        ]);
    }
    if free {
        files.extend([
            (
                "freeform.cfg",
                b"[freeform]\nfreeform=f/m1.scn\nfreeform=f/m2.scn\n".to_vec(),
            ),
            (
                "f/m1.scn",
                b"[freeform]\nname=27001\ndescription=DESC_1\nicon=ui/pic1.tga\n\
                  [start]\nsavegame=maps/m1.zoo\nreset=1\nresetfences=1\nsetcash=1\n"
                    .to_vec(),
            ),
            ("f/m2.scn", b"[freeform]\nname=27002\n".to_vec()),
        ]);
    }
    let install = Install::new(&format!("screens-{name}"), &files);
    let vfs = Vfs::open(&install.0).unwrap();
    let mut tree = Tree::load(&vfs, "ui/root.lyt", 0);
    assert_eq!(tree.failure, None);
    tree.resolve(120, 140, |_| 12);
    (install, vfs, Interface::new(tree, Box::new(Texts)))
}

fn menu(ini: &str, install: &Install, vfs: &Vfs) -> Menu {
    let mut menu = Menu::new(
        Config::parse(ini.as_bytes()).unwrap(),
        &install.0,
        Some(install.0.join("user")),
        None,
        0,
    );
    menu.set_lists(scenario_list(vfs, 0), freeform_list(vfs));
    // Every recorded id has a type, as in a full catalogue.
    menu.look_up(|_| true);
    menu
}

fn written(install: &Install) -> Option<String> {
    std::fs::read_to_string(install.0.join("user/zoo.ini")).ok()
}

fn flag(ui: &Interface, id: i32, flag: u32) -> bool {
    ui.tree.elements[ui.tree.find(id).unwrap()].state & flag != 0
}

fn text(ui: &Interface, id: i32) -> String {
    String::from_utf8(ui.text(id).unwrap()).unwrap()
}

/// The pointer at the middle of row `row` of list `id`, and what the click did.
fn click_row(ui: &mut Interface, id: i32, row: i32, double: bool) -> Vec<Action> {
    let (x, y, _, _) = ui.tree.rect(ui.tree.find(id).unwrap());
    ui.mouse(Mouse::Move(x + 5, y + 16 * row + 4));
    ui.take_actions();
    let presses = match double {
        true => &[Mouse::Down, Mouse::Up, Mouse::Double, Mouse::Up][..],
        false => &[Mouse::Down, Mouse::Up],
    };
    for &mouse in presses {
        ui.mouse(mouse);
    }
    ui.take_actions()
}

#[test]
fn the_scenario_screen_lists_the_scenarios_with_their_state_and_describes_the_first() {
    let (install, vfs, mut ui) = fixture("scn", true, false);
    let mut menu = menu("", &install, &vfs);
    ui.show(32);
    let log = menu.pressed(&vfs, &mut ui, 7111);
    assert_eq!(
        log,
        [
            "scenarios 3",
            "scenario aa playable 16001",
            "scenario ab locked 16002",
            "scenario ac playable 16003",
            "scenario select aa playable picture ui/pic1.tga story shown play enabled",
        ]
    );
    // The names, the first selected, its picture of 3 x 2 and its story.
    let rows = match &ui.tree.elements[ui.tree.find(50002).unwrap()].kind {
        crate::ui::layout::Kind::ListBox(l) => l.rows.rows.clone(),
        _ => panic!("no list"),
    };
    assert_eq!(
        rows.iter().map(|r| r.text.clone()).collect::<Vec<_>>(),
        [b"Alpha".to_vec(), b"Beta".to_vec(), b"Gamma".to_vec()]
    );
    assert_eq!(ui.selected_row(50002), Some(0));
    assert_eq!(text(&ui, 50004), "Story A");
    assert!(!flag(&ui, 50004, HIDDEN) && !flag(&ui, 50001, HIDDEN));
    assert_eq!(ui.tree.rect(ui.tree.find(50001).unwrap()).2, 3);
    assert!(matches!(
        ui.tree.elements[ui.tree.find(50001).unwrap()].look.normal,
        Some(Picture::Image(_))
    ));
    assert!(!flag(&ui, 50008, DISABLED));
}

#[test]
fn a_locked_scenario_shows_its_locked_picture_and_story_and_play_stays_off() {
    let (install, vfs, mut ui) = fixture("locked", true, false);
    let mut menu = menu("", &install, &vfs);
    ui.show(32);
    menu.pressed(&vfs, &mut ui, 7111);
    let actions = click_row(&mut ui, 50002, 1, false);
    assert_eq!(actions, [Action::Row(50002, 1)]);
    let log = menu.action(&vfs, &mut ui, actions[0]);
    assert_eq!(
        log,
        ["scenario select ab locked picture ui/lock.tga story shown play disabled"]
    );
    assert_eq!(text(&ui, 50004), "Locked story");
    assert!(flag(&ui, 50008, DISABLED));
    // Play does nothing, and neither does a double click on the row.
    assert!(menu.pressed(&vfs, &mut ui, 50008).is_empty());
    let actions = click_row(&mut ui, 50002, 1, true);
    assert!(actions.contains(&Action::Double(50002, 1)));
    for action in actions {
        assert!(
            menu.action(&vfs, &mut ui, action)
                .iter()
                .all(|l| !l.starts_with("play"))
        );
    }
    // A win of the scenario it needs unlocks it.
    let mut won = self::menu("[scenario]\naa=1\n", &install, &vfs);
    let log = won.pressed(&vfs, &mut ui, 7111);
    assert_eq!(log[1], "scenario aa won 16001");
    assert_eq!(log[2], "scenario ab playable 16002");
    // Its picture is missing: the element is hidden, and its story is empty: hidden too.
    let actions = click_row(&mut ui, 50002, 1, false);
    let log = won.action(&vfs, &mut ui, actions[0]);
    assert_eq!(
        log,
        ["scenario select ab playable picture none story hidden play enabled"]
    );
    assert!(flag(&ui, 50001, HIDDEN) && flag(&ui, 50004, HIDDEN));
    assert!(!flag(&ui, 50008, DISABLED));
}

#[test]
fn play_and_a_double_click_ask_for_the_selected_scenario_and_the_selection_is_kept() {
    let (install, vfs, mut ui) = fixture("play", true, false);
    let mut menu = menu("", &install, &vfs);
    ui.show(32);
    menu.pressed(&vfs, &mut ui, 7111);
    assert_eq!(
        menu.pressed(&vfs, &mut ui, 50008),
        ["play scenario aa s/aa.scn"]
    );
    // It asks for the map its file names, and empties the last file when it starts.
    assert_eq!(
        menu.take_request(),
        Some(Request::Open(Start {
            path: "maps/a.zoo".into(),
            label: "scenario aa".into(),
            forget_last: true,
            freeform: false,
            cash: StartCash {
                set: Some(100_000.0),
                add: Some(200.0),
            },
            reset: true,
            reset_fences: false,
            scenario: Some("s/aa.scn".into()),
        }))
    );
    // The third entry's file is missing: no picture, no story, but it can be played (it fails
    // when it starts).
    let actions = click_row(&mut ui, 50002, 2, true);
    let mut lines = Vec::new();
    for action in actions {
        lines.extend(menu.action(&vfs, &mut ui, action));
    }
    assert!(
        lines.contains(&"play scenario ac s/missing.scn".to_string()),
        "{lines:?}"
    );
    assert_eq!(
        menu.take_request(),
        Some(Request::Message("s/missing.scn: no map to start".into()))
    );
    // Back leaves the selection, and the screen shown again describes it.
    assert_eq!(menu.pressed(&vfs, &mut ui, 50009), ["back"]);
    let log = menu.pressed(&vfs, &mut ui, 7111);
    assert_eq!(ui.selected_row(50002), Some(2));
    assert!(log.last().unwrap().starts_with("scenario select ac"));
}

#[test]
fn no_scenarios_leave_an_empty_list_and_play_off() {
    let (install, vfs, mut ui) = fixture("noscn", false, false);
    let mut menu = menu("", &install, &vfs);
    ui.show(32);
    assert_eq!(
        menu.pressed(&vfs, &mut ui, 7111),
        ["scenarios 0", "scenario none"]
    );
    assert_eq!(ui.selected_row(50002), None);
    assert!(flag(&ui, 50008, DISABLED) && flag(&ui, 50001, HIDDEN));
    assert!(menu.pressed(&vfs, &mut ui, 50008).is_empty());
    // A row that is not there is no selection.
    assert_eq!(
        menu.action(&vfs, &mut ui, Action::Row(50002, -1)),
        ["scenario none"]
    );
    assert_eq!(
        menu.action(&vfs, &mut ui, Action::Row(50002, 99)),
        ["scenario none"]
    );
}

#[test]
fn the_freeform_screen_lists_the_maps_and_shows_the_first_with_the_starting_cash() {
    let (install, vfs, mut ui) = fixture("free", false, true);
    let ini = "[UI]\nMSStartingCash=75000\nMSMinCash=10000\nMSMaxCash=500000\n";
    let mut menu = menu(ini, &install, &vfs);
    ui.show(39);
    let log = menu.pressed(&vfs, &mut ui, 7110);
    assert_eq!(
        log,
        [
            "freeform 2",
            "map f/m1.scn 27001",
            "map f/m2.scn 27002",
            "map select f/m1.scn picture ui/pic1.tga description shown",
            "cash 75000 middle up on down on",
        ]
    );
    assert_eq!(text(&ui, 11507), "About map one");
    assert_eq!(
        text(&ui, 11510),
        "#75,000",
        "the symbol of the string table"
    );
    assert_eq!(text(&ui, 11531), "Mid");
    assert_eq!(ui.selected_row(11504), Some(0));
    assert_eq!(written(&install), None, "showing the screen writes nothing");
    // The second map has neither picture nor description.
    let actions = click_row(&mut ui, 11504, 1, false);
    let log = menu.action(&vfs, &mut ui, actions[0]);
    assert_eq!(log, ["map select f/m2.scn picture none description hidden"]);
    assert!(flag(&ui, 11501, HIDDEN) && flag(&ui, 11507, HIDDEN));
    assert!(!flag(&ui, 11513, DISABLED));
    assert_eq!(
        menu.pressed(&vfs, &mut ui, 11513),
        ["play freeform f/m2.scn cash 75000"]
    );
    assert_eq!(
        menu.take_request(),
        Some(Request::Message("f/m2.scn: no map to start".into()))
    );
    // The first map names its own, and the cash goes with the request.
    ui.select_row(11504, Some(0));
    menu.action(&vfs, &mut ui, Action::Row(11504, 0));
    menu.pressed(&vfs, &mut ui, 11513);
    assert_eq!(
        menu.take_request(),
        Some(Request::Open(Start {
            path: "maps/m1.zoo".into(),
            label: "freeform cash 75000".into(),
            forget_last: true,
            freeform: true,
            // The cash of the screen, not the file's own `setcash`.
            cash: StartCash {
                set: Some(75_000.0),
                add: None,
            },
            reset: true,
            reset_fences: true,
            scenario: Some("f/m1.scn".into()),
        }))
    );
    ui.select_row(11504, Some(1));
    menu.action(&vfs, &mut ui, Action::Row(11504, 1));
    // A double click starts it too, and the selection comes back when the screen does.
    let mut lines = Vec::new();
    for action in click_row(&mut ui, 11504, 1, true) {
        lines.extend(menu.action(&vfs, &mut ui, action));
    }
    assert!(lines.contains(&"play freeform f/m2.scn cash 75000".to_string()));
    menu.pressed(&vfs, &mut ui, 7110);
    assert_eq!(ui.selected_row(11504), Some(1));
}

#[test]
fn the_spinners_step_to_the_limits_and_are_off_there_and_every_change_is_written() {
    let (install, vfs, mut ui) = fixture("spin", false, true);
    let ini =
        "[UI]\nMSStartingCash=20000\nMSMinCash=10000\nMSMaxCash=30000\nMSCashIncrement=5000\n";
    let mut menu = menu(ini, &install, &vfs);
    ui.show(39);
    menu.pressed(&vfs, &mut ui, 7110);
    let off = |ui: &Interface| (flag(ui, 11511, DISABLED), flag(ui, 11512, DISABLED));
    assert_eq!(off(&ui), (false, false));
    assert_eq!(
        menu.pressed(&vfs, &mut ui, 11512),
        ["cash 15000 hard up on down on"]
    );
    assert_eq!(
        menu.pressed(&vfs, &mut ui, 11512),
        ["cash 10000 hard up on down off"]
    );
    assert_eq!(off(&ui), (false, true));
    // Pressed again at the limit, nothing moves, and the other spinner brings the first back.
    assert_eq!(
        menu.pressed(&vfs, &mut ui, 11512),
        ["cash 10000 hard up on down off"]
    );
    assert_eq!(text(&ui, 11510), "#10,000");
    for _ in 0..5 {
        menu.pressed(&vfs, &mut ui, 11511);
    }
    assert_eq!(text(&ui, 11510), "#30,000");
    assert_eq!(text(&ui, 11531), "Mid");
    assert_eq!(off(&ui), (true, false));
    assert_eq!(written(&install).unwrap(), "[UI]\nMSStartingCash=30000\n");
    // Opened again, the screen starts from what was written (the menu keeps it too).
    ui.set_text(11510, b"");
    menu.pressed(&vfs, &mut ui, 7110);
    assert_eq!(text(&ui, 11510), "#30,000");
}

#[test]
fn an_amount_typed_in_the_field_is_read_when_the_edit_ends_and_limited() {
    let (install, vfs, mut ui) = fixture("typed", false, true);
    let ini = "[UI]\nMSStartingCash=75000\nMSMinCash=10000\nMSMaxCash=500000\n";
    let mut menu = menu(ini, &install, &vfs);
    ui.show(39);
    menu.pressed(&vfs, &mut ui, 7110);
    // Focus the field, type, and leave it by Enter.
    let (x, y, _, _) = ui.tree.rect(ui.tree.find(11510).unwrap());
    ui.mouse(Mouse::Move(x + 3, y + 3));
    ui.mouse(Mouse::Down);
    ui.mouse(Mouse::Up);
    for c in b"195000" {
        ui.char(*c);
    }
    assert!(ui.key(crate::app::Key::Enter, false));
    let mut log = Vec::new();
    for action in ui.take_actions() {
        log.extend(menu.action(&vfs, &mut ui, action));
    }
    assert_eq!(log, ["cash 195000 easy up on down on"]);
    assert_eq!(text(&ui, 11510), "#195,000");
    assert!(written(&install).unwrap().contains("MSStartingCash=195000"));
    // The symbol and the grouping are taken out; too little and too much are limited.
    for (typed, want) in [
        ("#12,500", "cash 12500 hard up on down on"),
        ("1", "cash 10000 hard up on down off"),
        ("99999999", "cash 500000 easy up off down on"),
        ("", "cash 10000 hard up on down off"),
        ("-5", "cash 10000 hard up on down off"),
    ] {
        ui.set_text(11510, typed.as_bytes());
        let log = menu.action(&vfs, &mut ui, Action::Edited(11510));
        assert_eq!(log, [want], "{typed:?}");
    }
    // Other fields and lists that end an edit are not the menu's business.
    assert!(menu.action(&vfs, &mut ui, Action::Edited(1)).is_empty());
    assert!(menu.action(&vfs, &mut ui, Action::Row(7, 3)).is_empty());
}

#[test]
fn without_maps_the_list_has_its_own_line_and_play_is_off() {
    let (install, vfs, mut ui) = fixture("nomaps", false, false);
    let mut menu = menu("", &install, &vfs);
    ui.show(39);
    let log = menu.pressed(&vfs, &mut ui, 7110);
    assert_eq!(log[0], "freeform 0");
    assert_eq!(log[1], "map none");
    assert_eq!(text_of_row(&ui, 11504, 0), "No maps found.");
    assert!(flag(&ui, 11513, DISABLED));
    assert!(menu.pressed(&vfs, &mut ui, 11513).is_empty());
    // The defaults: 50,000 is middle, with both spinners on.
    assert_eq!(log[2], "cash 50000 middle up on down on");
    // Back is noted.
    assert_eq!(menu.pressed(&vfs, &mut ui, 11514), ["back"]);
}

fn text_of_row(ui: &Interface, id: i32, row: usize) -> String {
    match &ui.tree.elements[ui.tree.find(id).unwrap()].kind {
        crate::ui::layout::Kind::ListBox(l) => String::from_utf8(l.rows.rows[row].text.clone()),
        _ => panic!("no list"),
    }
    .unwrap()
}

#[test]
fn a_tree_without_the_screens_is_left_alone() {
    let install = Install::new(
        "screens-empty",
        &[("ui/root.lyt", b"[LayoutInfo]\nid=1\n".to_vec())],
    );
    let vfs = Vfs::open(&install.0).unwrap();
    let tree = Tree::load(&vfs, "ui/root.lyt", 0);
    let mut ui = Interface::new(tree, Box::new(Texts));
    let mut menu = menu("", &install, &vfs);
    for id in [7110, 7111, 50008, 11513, 11511, 11512, 50009] {
        menu.pressed(&vfs, &mut ui, id);
    }
    menu.action(&vfs, &mut ui, Action::Edited(11510));
}

#[test]
fn a_start_clears_the_accounts_when_reset_or_else_resetdate_is_above_zero() {
    let reads = |keys: &'static [(&'static str, &'static str)]| {
        let keys = keys.to_vec();
        resets(&move |k: &str| {
            keys.iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        })
    };
    assert!(reads(&[("reset", "1")]));
    assert!(reads(&[("resetdate", "1")]));
    assert!(reads(&[("reset", "0"), ("resetdate", "2")]));
    assert!(reads(&[("reset", "0x10")]));
    for none in [
        &[][..],
        &[("reset", "0")],
        &[("reset", "-1"), ("resetdate", "0")],
        &[("reset", "yes")],
        &[("resetdate", "0x")],
        &[("reset", ""), ("resetdate", "")],
    ] {
        assert!(!reads(none), "{none:?}");
    }
}

#[test]
fn setcash_and_addcash_are_read_as_integers() {
    let install = Install::new(
        "screens-integer-cash",
        &[(
            "s/c.scn",
            b"[start]\nsavegame=m.zoo\nsetcash=0x100\naddcash=-1234.9\n".to_vec(),
        )],
    );
    let vfs = Vfs::open(&install.0).unwrap();
    let mut menu = menu("", &install, &vfs);
    menu.open_from(&vfs, "s/c.scn", "x".into(), None);
    let Some(Request::Open(start)) = menu.take_request() else {
        panic!("no request")
    };
    assert_eq!(
        (start.cash.set, start.cash.add),
        (Some(256.0), Some(-1234.0))
    );
}

#[test]
fn a_start_repairs_the_fences_when_resetfences_is_above_zero() {
    let reads = |value: Option<&str>| {
        above_zero(
            &move |k: &str| value.filter(|_| k == "resetfences").map(String::from),
            "resetfences",
        )
    };
    for yes in ["1", "2", "0x10", "2147483647"] {
        assert!(reads(Some(yes)), "{yes}");
    }
    for no in ["0", "-1", "-2147483648", "yes", "", "0x"] {
        assert!(!reads(Some(no)), "{no}");
    }
    assert!(!reads(None));
}

#[test]
fn the_freeform_screen_can_list_saved_games_and_goes_back_to_the_maps() {
    let (install, vfs, mut ui) = fixture("saved", false, true);
    let mut menu = menu("", &install, &vfs);
    assert!(show_saved(
        &mut ui,
        vec![b"a.zoo".to_vec(), b"b.zoo".to_vec()],
        b"Load"
    ));
    assert_eq!(text(&ui, 11503), "Load");
    assert_eq!(text_of_row(&ui, 11504, 1), "b.zoo");
    for id in [11501, 11507, 11510, 11511, 11512, 11531] {
        assert!(flag(&ui, id, HIDDEN), "{id}");
    }
    assert!(flag(&ui, 11513, DISABLED), "Load waits for a row");
    enable_load(&mut ui, true);
    assert!(!flag(&ui, 11513, DISABLED));
    // The map list shows what it hides again, with its own title.
    menu.pressed(&vfs, &mut ui, 7110);
    assert!(!flag(&ui, 11510, HIDDEN) && !flag(&ui, 11511, HIDDEN));
    assert_eq!(text_of_row(&ui, 11504, 1), "Map Two");
    assert_ne!(text(&ui, 11503), "Load");
}

fn ended(file: &str, won: bool, unlocks: &[i32], rows: Vec<Objective>) -> Ended {
    Ended {
        file: file.into(),
        won,
        unlocks: unlocks.to_vec(),
        rows,
    }
}

#[test]
fn the_result_is_written_only_when_lower_than_the_stored_one_and_a_stranger_leaves_none() {
    let (install, vfs, _) = fixture("result", true, false);
    let mut menu = menu("", &install, &vfs);
    // Never played is 3: a loss writes 2, a win then 1, and neither is replaced by a worse one.
    assert_eq!(
        menu.scenario_ended(&ended("s/aa.scn", false, &[], Vec::new()))
            .0,
        ["scenario result aa 2"]
    );
    assert_eq!(
        menu.scenario_ended(&ended("s/aa.scn", false, &[], Vec::new()))
            .0,
        Vec::<String>::new()
    );
    assert_eq!(
        menu.scenario_ended(&ended("s/aa.scn", true, &[], Vec::new()))
            .0,
        ["scenario result aa 1"]
    );
    assert!(
        menu.scenario_ended(&ended("s/aa.scn", false, &[], Vec::new()))
            .0
            .is_empty()
    );
    assert!(written(&install).unwrap().contains("aa=1"));
    // A scenario that is not in the list (a freeform map) stores nothing.
    assert!(
        menu.scenario_ended(&ended("f/m1.scn", true, &[], Vec::new()))
            .0
            .is_empty()
    );
    assert_eq!(menu.ended, None);
    // The win unlocked the next scenario.
    assert_eq!(menu.scenarios[1].status(&menu.ini), Status::Playable);
}

#[test]
fn the_unlock_cheat_sets_every_result_to_0_even_a_win_and_can_be_repeated() {
    let (install, vfs, _) = fixture("unlock-all", true, false);
    let mut menu = menu("", &install, &vfs);
    menu.scenario_ended(&ended("s/aa.scn", true, &[], Vec::new()));
    assert_eq!(menu.scenarios[1].status(&menu.ini), Status::Playable);
    let count = menu.scenarios.len();
    let lines = menu.unlock_all_scenarios();
    assert_eq!(lines.len(), count);
    assert!(lines.contains(&"scenario result aa 0".to_string()));
    for s in &menu.scenarios {
        assert_eq!(crate::lists::result(&menu.ini, &s.result_key), 0);
        assert_eq!(s.status(&menu.ini), Status::Won);
    }
    assert!(written(&install).unwrap().contains("aa=0"));
    // Nothing is left to write the second time; no scenario at all is no line either.
    assert!(menu.unlock_all_scenarios().is_empty());
    menu.scenarios.clear();
    assert!(menu.unlock_all_scenarios().is_empty());
}

#[test]
fn a_recorded_id_with_no_type_is_listed_again_by_a_win_after_a_restart() {
    let (install, vfs, _) = fixture("untyped-restart", true, false);
    // 99 has no type in this catalogue; 6 has one.
    let mut menu = menu("", &install, &vfs);
    menu.look_up(|id| id != 99);
    assert_eq!(
        menu.scenario_ended(&ended("s/aa.scn", true, &[99, 6], Vec::new()))
            .1,
        [99, 6]
    );
    // The restart reads the list again: the typed 6 is marked, the untyped 99 is not.
    let file = written(&install).unwrap();
    let mut restarted = Menu::new(
        Config::parse(file.as_bytes()).unwrap(),
        &install.0,
        Some(install.0.join("user")),
        None,
        0,
    );
    restarted.look_up(|id| id != 99);
    assert_eq!(
        restarted
            .scenario_ended(&ended("s/ab.scn", true, &[99, 6], Vec::new()))
            .1,
        [99]
    );
    let file = written(&install).unwrap();
    assert!(
        file.contains("unlockCount=3") && file.contains("unlockEntity2=99"),
        "{file}"
    );
}

#[test]
fn a_win_appends_the_unlocked_types_once_whatever_the_stored_count() {
    // (stored settings, types unlocked, the list afterwards)
    let table: [(&str, &[i32], &str); 5] = [
        (
            "",
            &[9, 9, 4],
            "unlockCount=2\nunlockEntity0=9\nunlockEntity1=4",
        ),
        (
            "[user]\nunlockCount=2\nunlockEntity0=5\nunlockEntity1=6\n",
            &[6, 9],
            "unlockCount=3\nunlockEntity2=9",
        ),
        (
            "[user]\nunlockCount=-4\nunlockEntity0=5\n",
            &[7],
            "unlockCount=1\nunlockEntity0=7",
        ),
        (
            "[user]\nunlockCount=x\n",
            &[7],
            "unlockCount=1\nunlockEntity0=7",
        ),
        (
            "[user]\nunlockCount=2147483647\n",
            &[7],
            "unlockCount=4097\nunlockEntity4096=7",
        ),
    ];
    for (n, (ini, types, want)) in table.into_iter().enumerate() {
        let (install, vfs, _) = fixture(&format!("unlock{n}"), true, false);
        let mut menu = menu(ini, &install, &vfs);
        let (log, _) = menu.scenario_ended(&ended("s/aa.scn", true, types, Vec::new()));
        let log: Vec<_> = log.iter().filter(|l| l.contains("unlock ")).collect();
        let file = written(&install).unwrap();
        for line in want.lines() {
            assert!(file.contains(line), "{ini:?}: {file}");
        }
        assert_eq!(log.len(), want.lines().count() - 1, "{ini:?}");
    }
    // A loss unlocks nothing, whatever the scenario file says.
    let (install, vfs, _) = fixture("unlock-lost", true, false);
    let mut menu = menu("", &install, &vfs);
    menu.scenario_ended(&ended("s/aa.scn", false, &[], Vec::new()));
    assert!(!written(&install).unwrap().contains("unlock"));
}

/// The rows of list 50006: the text and the icon of each.
fn objectives(ui: &Interface) -> Vec<(String, Option<Picture>)> {
    match &ui.tree.elements[ui.tree.find(50006).unwrap()].kind {
        crate::ui::layout::Kind::ListBox(l) => l
            .rows
            .rows
            .iter()
            .map(|r| (String::from_utf8(r.text.clone()).unwrap(), r.icon))
            .collect(),
        _ => panic!("no list"),
    }
}

/// The picture a row shows for `name`.
fn icon(ui: &mut Interface, vfs: &Vfs, name: &str) -> Option<Picture> {
    let picture = ui.tree.picture(vfs, name);
    assert!(picture.is_some(), "{name}");
    picture
}

/// The rows of the scenario `aa` as a game ended them: the timer, a goal met and a goal failed.
fn final_rows(timer: u8) -> Vec<Objective> {
    let row = |text, icon: &str, state| Objective {
        line: Line {
            text,
            values: [0; 3],
            state,
        },
        icon: icon.into(),
    };
    vec![
        row(9100, "ui/clock.tga", timer),
        row(9101, "ui/c.tga", 1),
        row(9102, "ui/f.tga", 2),
    ]
}

#[test]
fn a_locked_row_lists_its_objectives_all_in_progress_and_play_stays_off() {
    let (install, vfs, mut ui) = fixture("locked-goals", true, false);
    let mut menu = menu("", &install, &vfs);
    ui.show(32);
    menu.pressed(&vfs, &mut ui, 7111);
    let (clock, ball) = (
        icon(&mut ui, &vfs, "ui/clock.tga"),
        icon(&mut ui, &vfs, "ui/p.tga"),
    );
    assert_eq!(
        objectives(&ui),
        [
            ("Timer".into(), clock),
            ("Goal One".into(), ball),
            ("Goal Two".into(), ball)
        ],
        "the first row"
    );
    let actions = click_row(&mut ui, 50002, 1, false);
    menu.action(&vfs, &mut ui, actions[0]);
    assert!(flag(&ui, 50008, DISABLED));
    // The locked row has its goals too, a timer without text keeps its clock.
    assert_eq!(
        objectives(&ui),
        [(String::new(), clock), ("Goal One".into(), ball)]
    );
}

#[test]
fn a_lost_end_then_no_shows_the_lose_pair_and_the_final_icons_and_play_stays_off() {
    let (install, vfs, mut ui) = fixture("after", true, false);
    let mut menu = menu("", &install, &vfs);
    ui.show(32);
    menu.pressed(&vfs, &mut ui, 7111);
    menu.scenario_ended(&ended("s/aa.scn", false, &[], final_rows(2)));
    let log = menu.show_result(&vfs, &mut ui);
    assert_eq!(
        log.last().unwrap(),
        "scenario select aa playable picture ui/lose.tga story shown play disabled"
    );
    assert_eq!(text(&ui, 50004), "You lost");
    assert_eq!(
        ui.selected_row(50002),
        Some(0),
        "the ended row is highlighted"
    );
    let (clock, met, failed) = (
        icon(&mut ui, &vfs, "ui/clock.tga"),
        icon(&mut ui, &vfs, "ui/c.tga"),
        icon(&mut ui, &vfs, "ui/f.tga"),
    );
    assert_eq!(
        objectives(&ui),
        [
            ("Timer".into(), clock),
            ("Goal One".into(), met),
            ("Goal Two".into(), failed)
        ],
        "the timer keeps its clock though it failed"
    );
    assert!(flag(&ui, 50008, DISABLED));
    // Play and a double click do nothing, and a click below the rows shows the same screen.
    assert!(menu.pressed(&vfs, &mut ui, 50008).is_empty());
    assert!(
        menu.action(&vfs, &mut ui, Action::Double(50002, 0))
            .is_empty()
    );
    assert_eq!(menu.take_request(), None);
    let log = menu.action(&vfs, &mut ui, Action::Row(50002, -1));
    assert!(
        log[0].contains("picture ui/lose.tga") && log[0].ends_with("play disabled"),
        "{log:?}"
    );
    assert!(flag(&ui, 50008, DISABLED) && text(&ui, 50004) == "You lost");
    assert_eq!(objectives(&ui).len(), 3);
    // A win shows the win pair.
    menu.scenario_ended(&ended("s/aa.scn", true, &[], final_rows(1)));
    let log = menu.show_result(&vfs, &mut ui);
    assert!(log.last().unwrap().contains("picture ui/pic1.tga"));
    assert_eq!(text(&ui, 50004), "You won");
    // The screen opened by its button is a fresh one.
    menu.pressed(&vfs, &mut ui, 7111);
    assert_eq!(text(&ui, 50004), "Story A");
    assert!(!flag(&ui, 50008, DISABLED));
    // A scenario that is not in the list leaves the screen alone.
    menu.scenario_ended(&ended("f/m1.scn", true, &[], Vec::new()));
    assert!(menu.show_result(&vfs, &mut ui).is_empty());
}

#[test]
fn after_an_end_the_row_selected_before_stays_highlighted_whatever_the_game_played() {
    let (install, vfs, mut ui) = fixture("after-other", true, false);
    let mut menu = menu("", &install, &vfs);
    ui.show(32);
    menu.pressed(&vfs, &mut ui, 7111);
    ui.select_row(50002, Some(2));
    menu.action(&vfs, &mut ui, Action::Row(50002, 2));
    menu.scenario_ended(&ended("s/aa.scn", false, &[], final_rows(2)));
    menu.show_result(&vfs, &mut ui);
    assert_eq!(ui.selected_row(50002), Some(2));
    assert_eq!(text(&ui, 50004), "You lost");
    assert_eq!(objectives(&ui).len(), 3);
    assert!(flag(&ui, 50008, DISABLED));
}

#[test]
fn clicking_a_row_after_an_end_loads_it_afresh_and_enables_play_each_time() {
    let (install, vfs, mut ui) = fixture("after-click", true, false);
    let mut menu = menu("", &install, &vfs);
    ui.show(32);
    menu.pressed(&vfs, &mut ui, 7111);
    let ball = icon(&mut ui, &vfs, "ui/p.tga");
    for round in 0..2 {
        menu.scenario_ended(&ended("s/aa.scn", false, &[], final_rows(2)));
        menu.show_result(&vfs, &mut ui);
        assert!(flag(&ui, 50008, DISABLED), "{round}");
        // The highlighted row is clicked: the normal pair, fresh goals, Play on.
        let actions = click_row(&mut ui, 50002, 0, false);
        assert_eq!(actions, [Action::Row(50002, 0)]);
        let log = menu.action(&vfs, &mut ui, actions[0]);
        assert_eq!(
            log,
            ["scenario select aa playable picture ui/pic1.tga story shown play enabled"]
        );
        assert_eq!(text(&ui, 50004), "Story A");
        assert!(!flag(&ui, 50008, DISABLED));
        let rows = objectives(&ui);
        assert_eq!(rows.len(), 3);
        assert!(rows[1..].iter().all(|r| r.1 == ball), "{round}");
        // The same click again changes nothing.
        let log = menu.action(&vfs, &mut ui, Action::Row(50002, 0));
        assert!(log[0].ends_with("play enabled"));
        assert_eq!(objectives(&ui), rows);
    }
}

#[test]
fn an_unlock_id_of_zero_or_less_is_not_listed() {
    let (install, vfs, _) = fixture("unlock-zero", true, false);
    let mut first = menu("", &install, &vfs);
    let (log, _) =
        first.scenario_ended(&ended("s/aa.scn", true, &[0, -3, i32::MIN, 7], Vec::new()));
    let log: Vec<_> = log.iter().filter(|l| l.contains("unlock ")).collect();
    assert_eq!(log, ["scenario unlock 7"]);
    let file = written(&install).unwrap();
    assert!(file.contains("unlockCount=1") && file.contains("unlockEntity0=7"));
    assert!(!file.contains("unlockEntity1"));
    // Only such ids: nothing is written at all.
    let (install, vfs, _) = fixture("unlock-none", true, false);
    let mut other = menu("", &install, &vfs);
    other.scenario_ended(&ended("s/aa.scn", true, &[0, -1], Vec::new()));
    assert!(!written(&install).unwrap_or_default().contains("unlock"));
}

#[test]
fn a_click_below_the_rows_shows_the_locked_pair_of_the_last_loaded_file() {
    let (install, vfs, mut ui) = fixture("rv-below", true, false);
    let mut menu = menu("", &install, &vfs);
    ui.show(32);
    menu.pressed(&vfs, &mut ui, 7111);
    let actions = click_row(&mut ui, 50002, 3, false);
    assert_eq!(actions.len(), 1);
    menu.action(&vfs, &mut ui, actions[0]);
    assert_eq!(text(&ui, 50004), "Locked story");
    assert!(flag(&ui, 50008, DISABLED));
    let n = match &ui.tree.elements[ui.tree.find(50006).unwrap()].kind {
        crate::ui::layout::Kind::ListBox(l) => l.rows.rows.len(),
        _ => 0,
    };
    assert_eq!(n, 3);
}

#[test]
fn a_real_double_click_after_an_end_starts_the_row() {
    let (install, vfs, mut ui) = fixture("rv-dbl", true, false);
    let mut menu = menu("", &install, &vfs);
    ui.show(32);
    menu.pressed(&vfs, &mut ui, 7111);
    menu.scenario_ended(&ended("s/aa.scn", false, &[], final_rows(2)));
    menu.show_result(&vfs, &mut ui);
    assert!(flag(&ui, 50008, DISABLED));
    for a in click_row(&mut ui, 50002, 0, true) {
        menu.action(&vfs, &mut ui, a);
    }
    assert!(menu.take_request().is_some());
}
