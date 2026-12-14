//! The world on synthetic maps.

use super::edges::edge_states;
use super::*;
use crate::render::order::Held;
use crate::zoo::Common;

fn zoo(width: u32, height: u32, entrance: (u32, u32)) -> Zoo {
    let tile = Tile {
        elevation: 0,
        shape: 0,
        terrain: 0,
        edges: 0,
    };
    Zoo {
        width,
        height,
        entrance,
        id_counter: 100,
        tiles: vec![tile; (width * height) as usize],
        ..Default::default()
    }
}

fn entity(class: &str, x: i32, y: i32, rotation: u32) -> Entity {
    Entity {
        class: class.to_string(),
        type_name: String::new(),
        subtype: String::new(),
        body_size: None,
        common: Some(Common {
            x,
            y,
            z: 0,
            rotation,
            id: 0,
            name: String::new(),
            colors: Vec::new(),
            fence: None,
            ..Default::default()
        }),
    }
}

const FENCE: Shape = Shape {
    kind: Kind::Edge,
    footprint: (1, 1),
    fence: true,
    wall: true,
    gate: false,
    gated: false,
    walkable: (false, false),
    forms: None,
    rubbleable: false,
    tank: TankKind {
        wall: false,
        show: false,
        ..TankKind::NONE
    },
};

const NOTHING: Shape = Shape {
    kind: Kind::Fixed,
    footprint: (1, 1),
    fence: false,
    wall: false,
    gate: false,
    gated: false,
    walkable: (false, false),
    forms: None,
    rubbleable: false,
    tank: TankKind {
        wall: false,
        show: false,
        ..TankKind::NONE
    },
};

const GATE: Shape = Shape {
    kind: Kind::Fixed,
    footprint: (2, 2),
    fence: false,
    wall: false,
    gate: true,
    gated: false,
    walkable: (false, false),
    forms: None,
    rubbleable: false,
    tank: TankKind {
        wall: false,
        show: false,
        ..TankKind::NONE
    },
};

/// The shape of the entities of these tests, by class.
fn shape(e: &Entity) -> Option<Shape> {
    match e.class.as_str() {
        "fences" => Some(FENCE),
        "gate" => Some(GATE),
        // A zoo wall that closes no exhibit.
        "zwall" => Some(Shape {
            fence: false,
            ..FENCE
        }),
        // An exhibit fence that is not the zoo wall.
        "plain" => Some(Shape {
            wall: false,
            ..FENCE
        }),
        // A zoo gate piece.
        "zgate" => Some(Shape {
            wall: false,
            gate: true,
            ..FENCE
        }),
        "path" => Some(Shape {
            kind: Kind::Path,
            footprint: (2, 2),
            ..NOTHING
        }),
        "unit" => Some(Shape {
            kind: Kind::Unit,
            ..NOTHING
        }),
        "tent" => Some(Shape {
            kind: Kind::Fixed,
            footprint: (4, 2),
            ..NOTHING
        }),
        _ => None,
    }
}

/// An 8 by 8 map whose entrance gate stands on tile (1, 4) facing west, with a zoo wall on the
/// east edge of the tiles of column 4, except in the rows `open`.
fn walled(open: &[i32]) -> World {
    let mut zoo = zoo(8, 8, (1, 4));
    zoo.entities.push(entity("gate", 96, 288, 6));
    for row in (0..8).filter(|r| !open.contains(r)) {
        zoo.entities
            .push(entity("fences", 4 * 64 + 63, row * 64 + 32, 2));
    }
    World::new(zoo, shape)
}

fn zoo_tiles(world: &World) -> Vec<(i32, i32)> {
    (0..64)
        .filter(|&t| world.in_zoo(t))
        .map(|t| ((t % 8) as i32, (t / 8) as i32))
        .collect()
}

#[test]
fn a_loaded_zoo_builds_its_areas_with_every_tile_inside_the_zoo() {
    // The zoo is columns 5 to 7; a pen on columns 5 and 6, rows 1 and 2, with a path two tiles
    // from it beyond the wall (tile 11) and one inside (tile 15). The exterior is marked after the
    // entities are added (habitat rating 10.1), so both join the areas of the pen.
    let mut zoo = zoo(8, 8, (1, 4));
    zoo.entities.push(entity("gate", 96, 288, 6));
    for row in 0..8 {
        zoo.entities
            .push(entity("zwall", 4 * 64 + 63, row * 64 + 32, 2));
    }
    for (x, y, d) in [(5, 1, 0), (6, 1, 0), (5, 2, 4), (6, 2, 4)]
        .into_iter()
        .chain([(5, 1, 6), (5, 2, 6), (6, 1, 2), (6, 2, 2)])
    {
        zoo.entities
            .push(entity("plain", x * 64 + 32, y * 64 + 32, d));
    }
    for x in [3, 7] {
        zoo.entities.push(entity("path", x * 64 + 32, 96, 0));
    }
    let world = World::new(zoo, shape);
    assert!(!world.in_zoo(11) && world.in_zoo(15));
    let pen = &world.exhibits().list()[0];
    let tiles: Vec<usize> = pen.areas.iter().flat_map(|a| a.tiles.clone()).collect();
    assert_eq!(tiles, [11, 15]);
}

#[test]
fn the_fill_from_beyond_the_entrance_stops_at_the_wall() {
    let world = walled(&[]);
    // The gate holds tile (1, 4); the fill starts west of it, on tile (0, 4), goes round the gate
    // (it does not cross its tiles) and fills columns 0 to 4, not the tiles behind the wall.
    let inside = zoo_tiles(&world);
    assert_eq!(inside.len(), 25);
    assert!(
        inside.iter().all(|&(x, y)| x >= 5 || (x, y) == (1, 4)),
        "{inside:?}"
    );
    assert!(!world.in_zoo(100), "off the map");
}

#[test]
fn an_opening_in_the_wall_lets_the_fill_through() {
    let world = walled(&[2]);
    assert_eq!(zoo_tiles(&world), [(1, 4)], "only the tile of the gate");
    // Only the zoo wall stops it: a fence of an exhibit does not.
    let mut zoo = zoo(4, 1, (0, 0));
    zoo.entities.push(entity("gate", 32, 32, 2));
    zoo.entities.push(entity("plain", 64 + 63, 32, 2));
    assert_eq!(zoo_tiles(&World::new(zoo, shape)), [(0, 0)]);
}

#[test]
fn no_fill_enters_a_gate_and_a_far_gate_stops_it_too() {
    // The entrance gate faces east out of tile (0, 0): the fill starts on (1, 0). Another gate
    // on tile (2, 0) is not entered, so the tiles behind it stay in the zoo.
    let mut zoo = zoo(4, 1, (0, 0));
    zoo.entities.push(entity("gate", 32, 32, 2));
    zoo.entities.push(entity("gate", 2 * 64 + 32, 32, 2));
    assert_eq!(zoo_tiles(&World::new(zoo, shape)), [(0, 0), (2, 0), (3, 0)]);
}

#[test]
fn the_fill_needs_an_entrance_building_on_the_map() {
    let world = World::new(zoo(4, 4, (9, 9)), shape);
    assert_eq!(zoo_tiles(&world).len(), 16);
    let world = World::new(zoo(4, 4, (u32::MAX, 0)), shape);
    assert_eq!(zoo_tiles(&world).len(), 16);
    // Nothing holds the quadrant of the entrance tile: nothing is marked.
    let world = World::new(zoo(4, 4, (1, 1)), shape);
    assert_eq!(zoo_tiles(&world).len(), 16);
    // A building that faces off the map: nothing is marked either.
    let mut zoo = zoo(4, 4, (0, 1));
    zoo.entities.push(entity("gate", 32, 64 + 32, 6));
    assert_eq!(zoo_tiles(&World::new(zoo, shape)).len(), 16);
}

#[test]
fn an_added_entity_takes_a_fresh_id_and_shows_in_the_index() {
    let mut world = World::new(zoo(8, 8, (0, 0)), shape);
    let fence = world.add(entity("fences", 2 * 64 + 32, 3 * 64 + 63, 4), Some(FENCE));
    assert_eq!(fence, Some(101));
    let t = world.tile_index(2, 3).unwrap();
    let at = world.find(101).unwrap();
    assert_eq!(world.zoo.entities[at].common.as_ref().unwrap().id, 101);
    assert_eq!(world.edge(t, 4), Some(at));
    assert_eq!(world.edge(t, 0), None);
    // The same line is the slot of the tile across.
    assert_eq!(world.edge(world.tile_index(2, 4).unwrap(), 0), None);
    // A path holds the path of its tile; a tent of 4 by 2 half tiles holds the four quadrants
    // of each of two tiles side by side.
    world.add(entity("path", 32, 32, 0), shape(&entity("path", 0, 0, 0)));
    world.add(
        entity("tent", 6 * 64, 6 * 64 + 32, 0),
        shape(&entity("tent", 0, 0, 0)),
    );
    assert_eq!(world.path(0), world.find(102));
    let tent = world.find(103);
    let (left, right) = (
        world.tile_index(5, 6).unwrap(),
        world.tile_index(6, 6).unwrap(),
    );
    assert_eq!(world.quadrant(left, 1), tent);
    assert_eq!(world.quadrant(left, 3), tent);
    assert_eq!(world.quadrant(right, 2), tent);
    assert_eq!(world.quadrant(world.tile_index(7, 6).unwrap(), 0), None);
    assert!(world.take_dirty() && !world.take_dirty());
    // Removing frees the slots; an id that is not there removes nothing.
    assert!(world.remove(103));
    assert!(!world.remove(103));
    assert_eq!(world.quadrant(left, 1), None);
    assert!(world.take_dirty());
    assert_eq!(world.zoo.id_counter, 103, "an id is not handed out twice");
}

#[test]
fn a_pending_unit_takes_its_id_when_it_is_made_and_keeps_it_at_the_add() {
    let mut world = World::new(zoo(8, 8, (0, 0)), shape);
    let made = world.take_id();
    assert_eq!((made, world.zoo.id_counter), (Some(101), 101));
    // Another entity is added meanwhile: it takes the next id; the unit still has its own.
    assert_eq!(world.add(entity("path", 32, 32, 0), None), Some(102));
    let unit = world.add_made(entity("animals", 96, 96, 0), None, true, made);
    assert_eq!((unit, world.zoo.id_counter), (Some(101), 102));
    assert!(world.find(101).is_some() && world.find(102).is_some());
    // The counter at its largest takes no more ids.
    world.zoo.id_counter = u32::MAX;
    assert_eq!(world.take_id(), None);
    assert_eq!(world.add(entity("path", 32, 32, 0), None), None);
}

#[test]
fn an_entity_without_a_body_is_not_added_and_one_without_a_shape_is_not_indexed() {
    let mut world = World::new(zoo(2, 2, (0, 0)), shape);
    let mut bodyless = entity("fences", 0, 0, 0);
    bodyless.common = None;
    assert_eq!(world.add(bodyless, Some(FENCE)), None);
    assert!(!world.take_dirty());
    assert_eq!(world.add(entity("odd", 32, 32, 0), None), Some(101));
    assert!((0..4).all(|q| world.quadrant(0, q).is_none()) && world.path(0).is_none());
}

#[test]
fn undo_takes_back_the_last_press_and_a_new_press_forgets_the_old_one() {
    let mut world = walled(&[]);
    let before = world.zoo.clone();
    world.begin();
    let a = world.add(entity("path", 32, 32, 0), shape(&entity("path", 0, 0, 0)));
    let first = world.zoo.entities[0].common.as_ref().unwrap().id;
    assert!(world.remove(first));
    assert!(world.set_tile(2, 2, 3, 0x05, 4));
    assert_eq!(a, Some(101));
    assert!(!world.undo().is_empty());
    // The id counter is not given back, everything else is.
    assert_eq!(world.zoo.entities, before.entities);
    assert_eq!(world.zoo.tiles, before.tiles);
    assert_eq!(world.edge(world.tile_index(4, 0).unwrap(), 2), Some(1));
    assert!(world.undo().is_empty(), "once");
    // The first operation after a new press empties the list; a press alone keeps it.
    world.add(entity("path", 32, 32, 0), shape(&entity("path", 0, 0, 0)));
    world.begin();
    world.begin();
    world.set_tile(0, 0, 1, 0, 0);
    assert!(!world.undo().is_empty());
    assert_eq!(world.zoo.tiles[0].elevation, 0);
    assert_eq!(
        world.path(0),
        world.find(102),
        "the path of the old press stays"
    );
}

/// An entity of a type, for the tests of replacing.
fn typed(class: &str, name: &str, x: i32, y: i32, rotation: u32) -> Entity {
    let mut e = entity(class, x, y, rotation);
    e.type_name = name.into();
    e
}

#[test]
fn an_undo_hands_back_the_prices_the_actions_moved_last_first() {
    let mut world = walled(&[]);
    world.begin();
    let path = world.add(entity("path", 32, 32, 0), shape(&entity("path", 0, 0, 0)));
    world.priced(10.0);
    let tent = world.add(
        entity("tent", 6 * 64, 6 * 64 + 32, 0),
        shape(&entity("tent", 0, 0, 0)),
    );
    world.priced(40.0);
    assert!(world.remove(tent.unwrap()));
    world.priced(32.0);
    assert!(world.set_tile(2, 2, 3, 0x05, 4));
    world.priced(6.0);
    assert!(world.can_undo());
    let done = world.undo();
    assert_eq!(done.blocked, None);
    let steps: Vec<String> = done
        .steps
        .iter()
        .map(|s| match s {
            Step::Tiles(n, p) => format!("tiles {n} {p}"),
            Step::Back(spot, p) => format!("back {} {p}", spot.id),
            Step::Removed(spot, p) => format!("removed {} {p}", spot.id),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        steps,
        [
            "tiles 1 6",
            "back 102 32",
            "removed 102 40",
            "removed 101 10"
        ]
    );
    assert_eq!(path, Some(101));
    assert!(!world.can_undo(), "the list is empty");
    assert_eq!(world.zoo.entities.len(), 9, "the wall and the entrance");
}

#[test]
fn a_piece_of_the_same_type_and_a_path_of_another_type_keep_their_id_and_place() {
    let mut world = walled(&[]);
    let path = |name: &str| typed("path", name, 32, 32, 0);
    let a = world.add(path("dirt"), shape(&path("dirt"))).unwrap();
    let other = world.add(entity("tent", 6 * 64, 6 * 64 + 32, 0), Some(NOTHING));
    world.begin();
    // A path of another type takes the new type in place: same id, same place in the list.
    let at = world.find(a).unwrap();
    assert_eq!(world.swap(a, path("stone"), shape(&path("stone"))), Some(a));
    world.priced(20.0);
    assert_eq!(world.find(a), Some(at));
    assert_eq!(world.zoo.entities[at].type_name, "stone");
    assert_eq!(world.zoo.id_counter, 102, "no id was used");
    assert_eq!(world.path(0), Some(at));
    let done = world.undo();
    assert!(matches!(done.steps[..], [Step::Retyped(_, p)] if p == 20.0));
    assert_eq!(world.zoo.entities[at].type_name, "dirt");
    assert_eq!(world.find(other.unwrap()), Some(at + 1));
    // A fence of the same type keeps its entity, made healthy; another type takes the old one's
    // place of the list under a fresh id; the undo gives each its old state back.
    let wall = |name: &str, life: i32| {
        let mut e = typed("plain", name, 2 * 64 + 32, 64, 0);
        e.common.as_mut().unwrap().fence = Some(crate::zoo::Fence {
            strength: 300,
            life,
            timers: [0; 2],
            portal: false,
            open: false,
        });
        e
    };
    let f = world.add(wall("iron", 3), Some(shape(&wall("iron", 3)).unwrap()));
    let f = f.unwrap();
    world.begin();
    let at = world.find(f).unwrap();
    let new = world.swap(f, wall("iron", 10), shape(&wall("iron", 10)));
    assert_eq!(new, Some(f));
    let life = |w: &World, at: usize| {
        w.zoo.entities[at]
            .common
            .as_ref()
            .unwrap()
            .fence
            .unwrap()
            .life
    };
    assert_eq!((world.find(f), life(&world, at)), (Some(at), 10));
    assert!(!world.undo().is_empty());
    assert_eq!((world.find(f), life(&world, at)), (Some(at), 3));
    let new = world
        .swap(f, wall("steel", 10), shape(&wall("steel", 10)))
        .unwrap();
    assert_ne!(new, f);
    assert_eq!((world.find(new), world.find(f)), (Some(at), None));
    assert_eq!(world.edge(world.tile_index(2, 1).unwrap(), 0), Some(at));
    assert!(!world.undo().is_empty());
    assert_eq!((world.find(f), world.find(new)), (Some(at), None));
    assert_eq!(world.zoo.entities[at].type_name, "iron");
}

/// Puts an entity in the way, as something the undo list does not know.
fn block(world: &mut World, e: Entity) {
    let shape = shape(&e);
    world.zoo.entities.push(e);
    world.shapes.push(shape);
    world.changed(None);
}

#[test]
fn a_removed_object_that_cannot_be_put_back_stops_the_undo_or_is_passed_over() {
    let tent = |tx: i32| entity("tent", tx * 64, 6 * 64 + 32, 0);
    let mut world = walled(&[]);
    let (a, b) = (
        world.add(tent(2), Some(NOTHING)).unwrap(),
        world.add(tent(5), Some(NOTHING)).unwrap(),
    );
    world.begin();
    assert!(world.remove(a));
    world.priced(5.0);
    // One removed object that does not fit: the undo stops, the list is kept for a later try.
    block(&mut world, tent(2));
    let done = world.undo();
    assert!(done.steps.is_empty());
    assert_eq!(done.blocked.map(|e| e.class), Some("tent".to_string()));
    assert!(world.can_undo());
    assert_eq!(world.find(a), None);
    // The obstacle goes: the next try puts it back.
    let last = world.zoo.entities.len() - 1;
    world.zoo.entities.remove(last);
    world.shapes.remove(last);
    world.changed(None);
    let done = world.undo();
    assert!(matches!(done.steps[..], [Step::Back(_, p)] if p == 5.0));
    assert!(!world.can_undo());
    // Two removed objects: the one that does not fit is passed over, the other comes back.
    world.begin();
    assert!(world.remove(a) && world.remove(b));
    world.priced(7.0);
    block(&mut world, tent(5));
    let done = world.undo();
    assert_eq!(done.blocked, None);
    assert!(matches!(done.steps[..], [Step::Skipped(_), Step::Back(_, p)] if p == 0.0));
    assert!(world.find(a).is_some() && world.find(b).is_none());
    assert!(!world.can_undo(), "the list is emptied as usual");
}

#[test]
fn a_tile_edit_writes_the_edge_states_of_the_tile_and_its_neighbours() {
    let mut world = World::new(zoo(3, 3, (0, 0)), shape);
    assert!(world.set_tile(1, 1, 1, 0, 2));
    let edges = |x: usize, y: usize| world.zoo.tiles[y * 3 + x].edges;
    let centre = world.zoo.tiles[4];
    assert_eq!((centre.elevation, centre.shape, centre.terrain), (1, 0, 2));
    // The centre stands a step above all four: state 3 on every side. The tile above sees the
    // centre rise by a step across its edge 4: state 2 there, joined (0) elsewhere.
    assert_eq!(edges(1, 1), 0b1111_1111);
    assert_eq!(edges(1, 0), 0b10 << 2);
    assert_eq!(edges(0, 1), 0b10 << 4);
    assert_eq!(edges(1, 2), 0b10 << 6);
    assert_eq!(edges(2, 1), 0b10);
    assert_eq!(edges(0, 0), 0, "a corner neighbour is not touched");
    // The east side of the centre rises a step (corners 1 and 3 up) above the flat tile there.
    assert!(world.set_tile(1, 1, 0, 0x50, 0));
    assert_eq!(
        world.zoo.tiles[4].edges >> 4 & 3,
        3,
        "a step against the flat tile"
    );
    assert!(!world.set_tile(3, 0, 0, 0, 0) && !world.set_tile(-1, 0, 0, 0, 0));
}

#[test]
fn edge_states_follow_the_rule_for_slopes() {
    let mut world = World::new(zoo(2, 1, (0, 0)), shape);
    // Tile 0 rises towards its east side: corners 1 and 3 are one step up. Tile 1 is flat at
    // the height of those corners: the two meet along the edge, state 0 for equal heights.
    world.zoo.tiles[1].elevation = 1;
    world.set_tile(0, 0, 0, 0b0101_0000, 0);
    assert_eq!(world.zoo.tiles[0].edges >> 4 & 3, 0);
    assert_eq!(world.zoo.tiles[1].edges & 3, 0);
    // Tile 1 flat at 0: the east side of tile 0 rises above it by a step (t0 == t1 == 1, n == 0).
    world.set_tile(1, 0, 0, 0, 0);
    assert_eq!(world.zoo.tiles[0].edges >> 4 & 3, 3);
    assert_eq!(world.zoo.tiles[1].edges & 3, 2);
    // Tile 0 sloped along the edge (corner 1 up, corner 3 flat): the edge is a slope, state 1
    // against a tile that follows the same line.
    world.set_tile(0, 0, 0, 0b0100_0000, 0);
    world.set_tile(1, 0, 1, 0b0000_0001, 0);
    assert_eq!(world.zoo.tiles[0].edges >> 4 & 3, 1);
}

/// The `.zoo` members of the game or trial in `ZT_DATA_DIR`.
fn shipped() -> (crate::vfs::Vfs, Vec<String>) {
    let dir = std::env::var_os("ZT_DATA_DIR").expect("ZT_DATA_DIR is not set");
    let vfs = crate::vfs::Vfs::open(std::path::Path::new(&dir)).unwrap();
    let maps = vfs
        .list(None)
        .into_iter()
        .filter(|m| m.to_ascii_lowercase().ends_with(".zoo"))
        .collect();
    (vfs, maps)
}

#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn the_exterior_matches_the_original_on_the_shipped_maps() {
    use crate::entity::Catalogue;
    use crate::render::MapRenderer;
    let (vfs, _) = shipped();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let renderer = MapRenderer::new(&vfs, &catalogue);
    for (map, want) in [
        ("lvalley", 14150),
        ("svolcano", 3324),
        ("tundra", 4014),
        ("lunar", 8478),
        ("lg_sandy", 9735),
        ("crater", 14407),
        ("default", 3075),
    ] {
        if crate::fixtures::base_lacks(&vfs, &format!("maps/{map}.zoo")) {
            continue;
        }
        let zoo = Zoo::parse(&vfs.read(&format!("maps/{map}.zoo")).unwrap()).unwrap();
        let tiles = zoo.tiles.len();
        let world = World::new(zoo, |e| renderer.shape(e));
        assert_eq!(
            (0..tiles).filter(|&t| world.in_zoo(t)).count(),
            want,
            "{map}"
        );
    }
}

#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn edge_states_match_the_shipped_maps() {
    let (vfs, maps) = shipped();
    assert!(!maps.is_empty());
    for map in maps {
        let Ok(zoo) = Zoo::parse(&vfs.read(&map).unwrap()) else {
            continue;
        };
        let wrong = (0..zoo.tiles.len())
            .filter(|&t| edge_states(&zoo, t) != zoo.tiles[t].edges)
            .count();
        assert_eq!(wrong, 0, "{map}");
    }
}

#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn the_shipped_maps_have_show_neighbours_where_the_tank_walls_say_so() {
    use crate::entity::Catalogue;
    use crate::render::MapRenderer;
    let (vfs, maps) = shipped();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let renderer = MapRenderer::new(&vfs, &catalogue);
    let mut linked = Vec::new();
    for map in maps {
        let Ok(zoo) = Zoo::parse(&vfs.read(&map).unwrap()) else {
            continue;
        };
        let world = World::new(zoo, |e| renderer.shape(e));
        let list = world.exhibits().list();
        let pairs = |e: &crate::exhibit::Exhibit| {
            e.show_near.iter().all(|&n| {
                let back = world.exhibits().get(n);
                back.is_some_and(|b| {
                    b.show_near.contains(&e.id) && b.tank.map(|t| t.show) != e.tank.map(|t| t.show)
                })
            })
        };
        assert!(list.iter().all(pairs), "{map}: the link is symmetric");
        if list.iter().any(|e| !e.show_near.is_empty()) {
            linked.push(map.to_ascii_lowercase());
        }
    }
    // The maps whose tank walls on the boundary of a show tank carry the portal flag (3.11); the
    // sea lion pair of scn28b has walls of different heights and none.
    for pair in ["med_kids", "scn28.", "scn36", "saved games/test"] {
        let n = linked.iter().filter(|m| m.contains(pair)).count();
        let present = vfs
            .list(None)
            .iter()
            .any(|m| m.to_ascii_lowercase().contains(pair));
        assert_eq!(n > 0, present, "{pair}: {linked:?}");
    }
    assert!(linked.iter().all(|m| !m.contains("scn28b")), "{linked:?}");
}

#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn the_load_flags_the_tile_pair_the_shipped_maps_store() {
    // Shows 31.3 point 9, 31.6 point 3: the recompute from the boundary list of the show tank
    // flags the pair the file flags; scn28b has no link and no flag changes.
    use crate::entity::Catalogue;
    use crate::render::MapRenderer;
    let (vfs, maps) = shipped();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let renderer = MapRenderer::new(&vfs, &catalogue);
    let flags = |zoo: &Zoo| -> Vec<bool> {
        let fence = |e: &crate::zoo::Entity| e.common.as_ref().and_then(|c| c.fence);
        zoo.entities
            .iter()
            .map(|e| fence(e).is_some_and(|f| f.portal))
            .collect()
    };
    let mut linked = 0;
    for map in maps {
        let Ok(zoo) = Zoo::parse(&vfs.read(&map).unwrap()) else {
            continue;
        };
        let before = flags(&zoo);
        let world = World::new(zoo, |e| renderer.shape(e));
        assert_eq!(flags(&world.zoo), before, "{map}");
        let ids = |id: u32| world.find(id).map(|at| before[at]);
        for e in world.exhibits().list() {
            linked += usize::from(!e.portals.is_empty());
            for p in &e.portals {
                assert_eq!(
                    (ids(p.mine), ids(p.theirs)),
                    (Some(true), Some(true)),
                    "{map}"
                );
            }
        }
        if map.to_ascii_lowercase().contains("scn28b") {
            assert!(!before.contains(&true), "{map}");
        }
    }
    assert!(
        linked > 0
            || !vfs
                .list(None)
                .iter()
                .any(|m| m.to_ascii_lowercase().contains("scn28."))
    );
}

#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn loading_a_map_spends_two_show_ids_for_each_show_tank_and_makes_no_info() {
    // Shows 31.6 points 2 and 5: the stored infos stay, the counter moves up by two for each show
    // tank.
    use crate::entity::Catalogue;
    use crate::render::MapRenderer;
    let (vfs, _) = shipped();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let renderer = MapRenderer::new(&vfs, &catalogue);
    for (map, tanks) in [
        ("maps/scn28", 1usize),
        ("maps/scn28b", 1),
        ("maps/med_kids", 1),
        ("saved games/test", 2),
    ] {
        // The saved zoo is not in every install, nor the maps of the expansions.
        let Ok(bytes) = vfs.read(&format!("{map}.zoo")) else {
            let skipped = crate::fixtures::base_lacks(&vfs, &format!("{map}.zoo"));
            assert!(map.starts_with("saved") || skipped, "{map}");
            continue;
        };
        let zoo = Zoo::parse(&bytes).unwrap();
        let (counter, infos) = (zoo.shows.next_show, zoo.shows.infos.clone());
        let world = World::new(zoo, |e| renderer.shape(e));
        let shows = world.exhibits().list().iter();
        let shows = shows.filter(|e| e.tank.is_some_and(|t| t.show)).count();
        assert_eq!(shows, tanks, "{map}");
        assert_eq!(
            world.zoo.shows.next_show,
            counter + 2 * tanks as u16,
            "{map}"
        );
        assert_eq!(
            world.zoo.shows.infos, infos,
            "{map}: no info is made or lost"
        );
    }
}

#[test]
fn a_save_writes_the_install_language() {
    let language = Language {
        number: 1036,
        ..Language::shipped()
    };
    let world = World::with_language(zoo(4, 4, (0, 0)), |_| None, language);
    let mut saved = world.saved(|_| true);
    saved.locale = 1033;
    world.finish_save(&mut saved, &crate::entity::Catalogue::default());
    assert_eq!(saved.locale, 1036);
}

#[test]
fn a_loaded_entity_takes_its_type_name_in_the_install_language_when_the_locale_differs() {
    let lion = crate::entity::EntityType {
        class: "animals",
        type_name: b"lion".to_vec(),
        subtype: b"f".to_vec(),
        file: None,
        config: None,
        name_id: 5006,
        footprint: [1, 1, 1],
        height: 0,
    };
    let mut cat = crate::entity::Catalogue::default();
    cat.push(lion);
    let world_of = |locale: u32, install: u32| {
        let mut z = zoo(4, 4, (0, 0));
        z.locale = locale;
        let mut e = typed("animals", "lion", 0, 0, 0);
        e.subtype = "f".into();
        e.common.as_mut().unwrap().name = "Simba 2".into();
        z.entities.push(e);
        let language = Language {
            number: install,
            ..Language::shipped()
        };
        let mut world = World::with_language(z, |_| None, language);
        world.units.names = [(5006, "Lion".to_string())].into();
        world.name_loaded_entities(&cat);
        world.zoo.entities[0].common.as_ref().unwrap().name.clone()
    };
    assert_eq!(
        world_of(1036, 1036),
        "Simba 2",
        "same language keeps the name"
    );
    assert_eq!(
        world_of(1033, 1036),
        "Lion 1",
        "English file, French install"
    );
    assert_eq!(
        world_of(1036, 1033),
        "Lion 1",
        "French file, English install"
    );
}

#[test]
fn a_loaded_numbered_entity_gets_a_numbered_name_on_a_locale_mismatch() {
    let ty = |class: &'static str, name: &[u8], id: i32| crate::entity::EntityType {
        class,
        type_name: name.to_vec(),
        subtype: b"f".to_vec(),
        file: None,
        config: None,
        name_id: id,
        footprint: [1, 1, 1],
        height: 0,
    };
    let mut cat = crate::entity::Catalogue::default();
    cat.push(ty("animals", b"lion", 5006));
    cat.push(ty("objects", b"tree", 5007));
    let mut z = zoo(4, 4, (0, 0));
    z.locale = 1033;
    z.names.insert("lion".into(), 7);
    for (class, name) in [
        ("animals", "lion"),
        ("objects", "tree"),
        ("animals", "lion"),
    ] {
        let mut e = typed(class, name, 0, 0, 0);
        e.subtype = "f".into();
        e.common.as_mut().unwrap().name = "Old".into();
        z.entities.push(e);
    }
    let language = Language {
        number: 1036,
        ..Language::shipped()
    };
    let mut world = World::with_language(z, |_| None, language);
    world.units.names = [(5006, "Lion".to_string()), (5007, "Tree".to_string())].into();
    world.name_loaded_entities(&cat);
    let names: Vec<_> = (world.zoo.entities.iter())
        .map(|e| e.common.as_ref().unwrap().name.clone())
        .collect();
    assert_eq!(names, ["Lion 1", "Tree", "Lion 2"]);
    assert_eq!(world.zoo.names["lion"], 7, "the file's counters are kept");
}

#[test]
fn a_loaded_ambient_without_a_name_is_named_by_its_type_text_whatever_the_locale() {
    let ty = crate::entity::EntityType {
        class: "ambient",
        type_name: b"sleigh".to_vec(),
        subtype: Vec::new(),
        file: None,
        config: None,
        name_id: 5083,
        footprint: [1, 1, 1],
        height: 0,
    };
    let mut cat = crate::entity::Catalogue::default();
    cat.push(ty);
    let names = |locale: u32, stored: &str, text: &str| {
        let mut z = zoo(4, 4, (0, 0));
        z.locale = locale;
        let mut e = typed("ambient", "sleigh", 0, 0, 0);
        e.common.as_mut().unwrap().name = stored.into();
        z.entities.push(e);
        let language = Language {
            number: 1036,
            ..Language::shipped()
        };
        let mut world = World::with_language(z, |_| None, language);
        world.units.names = [(5083, text.to_string())].into();
        world.name_loaded_entities(&cat);
        world.zoo.entities[0].common.as_ref().unwrap().name.clone()
    };
    assert_eq!(
        names(1036, "", "Sleigh"),
        "Sleigh",
        "same language, empty name"
    );
    assert_eq!(
        names(1036, "Mine", "Sleigh"),
        "Mine",
        "same language, a name"
    );
    assert_eq!(names(1033, "Mine", "Sleigh"), "Sleigh", "other language");
    assert_eq!(names(1036, "", "  "), "", "no visible character");
    assert_eq!(names(1036, "", ""), "");
}

#[test]
fn the_names_a_load_sets_again_on_the_exhibits_are_given_only_in_the_install_language() {
    let names = |locale: u32, install: u32| {
        let mut z = zoo(4, 4, (0, 0));
        z.locale = locale;
        let language = Language {
            number: install,
            ..Language::shipped()
        };
        let mut world = World::with_language(z, |_| None, language);
        let part = crate::exhibit::Part {
            tiles: vec![5],
            grounds: false,
        };
        world.exhibits.add(&part, "Lions".into());
        world.exhibits.add(
            &crate::exhibit::Part {
                tiles: vec![6],
                grounds: false,
            },
            "Tigers".into(),
        );
        world.loaded_names()
    };
    assert_eq!(names(1036, 1036), ["Lions", "Tigers"]);
    assert!(
        names(1033, 1036).is_empty(),
        "another language: none is set"
    );
}

#[test]
fn a_removal_keeps_the_held_state_of_the_other_units() {
    let unit = |tx: i32, row: i32| entity("unit", tx * 64 + 32, row * 64 + 32, 0);
    let mut world = walled(&[]);
    let ids: Vec<u32> = [(0, 6), (2, 6), (5, 6), (0, 2)]
        .map(|(tx, row)| world.add(unit(tx, row), shape(&unit(tx, row))).unwrap())
        .into();
    let held = |w: &World| {
        let mut held = w.held_units(None);
        held.sort_by_key(|h| h.0);
        held
    };
    let [a, b, c, d] = ids[..] else { panic!() };
    for (id, how) in [(a, Held::Hidden), (c, Held::Lifted), (d, Held::Hidden)] {
        let at = world.find(id).unwrap();
        match how {
            Held::Lifted => world.lift_unit(at),
            _ => world.hide_unit(at),
        }
    }
    let rest = [(c, Held::Lifted), (d, Held::Hidden)];
    // A held unit goes while others are held after it, the last of the list included.
    world.begin();
    assert!(world.remove(a));
    assert_eq!(held(&world), rest);
    // Undoing puts it back in the list before them: they stay as they are.
    assert!(!world.undo().is_empty());
    assert_eq!(held(&world), rest);
    // A unit that is not held goes: nothing moves.
    assert!(world.remove(b));
    assert_eq!(held(&world), rest);
}

#[test]
fn the_walk_along_the_map_edge_ends_when_the_exhibit_holds_the_whole_border() {
    // Every border tile is in the exhibit: the walk along the edge never meets a tile outside it
    // and turns at the corners. It stops after four turns (RustyZoo#246).
    let world = World::new(zoo(8, 8, (1, 4)), shape);
    let border = |t: usize| t.is_multiple_of(8) || t % 8 == 7 || !(8..56).contains(&t);
    let mut ended = 0;
    for i in (0..64).filter(|&t| border(t)) {
        for d in [0, 2, 4, 6] {
            let Some(o) = world.neighbour(i, d).filter(|&o| border(o)) else {
                continue;
            };
            let s = (world.side_to(o, i).unwrap() + 6) % 8;
            if world.neighbour(o, s).is_none() {
                assert_eq!(world.step_in(&border, (i, o)), None);
                ended += 1;
            }
        }
    }
    assert!(ended > 0);
}

#[test]
fn a_removed_building_leaves_the_need_order() {
    let mut world = World::new(zoo(8, 8, (0, 0)), shape);
    let id = world.add(entity("building", 96, 96, 0), None).unwrap();
    world.note_added(id);
    assert!(world.remove(id));
    assert!(!world.added.contains(&id));
}

#[test]
fn an_undone_placing_leaves_the_need_order() {
    let mut world = World::new(zoo(8, 8, (0, 0)), shape);
    let id = world.add(entity("building", 96, 96, 0), None).unwrap();
    world.note_added(id);
    world.undo();
    assert!(world.find(id).is_none());
    assert!(!world.added.contains(&id));
}

#[test]
fn a_placed_fence_is_not_in_the_need_order() {
    let mut world = World::new(zoo(8, 8, (0, 0)), shape);
    let id = world
        .add(entity("fences", 96, 127, 4), Some(FENCE))
        .unwrap();
    crate::show::added(&mut world, &crate::entity::Catalogue::default(), id);
    assert!(world.added.is_empty());
}

#[test]
fn a_loaded_entity_of_every_class_with_an_empty_name_is_named_at_the_add() {
    let ty = |class: &'static str, name: &[u8], id: i32| crate::entity::EntityType {
        class,
        type_name: name.to_vec(),
        subtype: b"f".to_vec(),
        file: None,
        config: None,
        name_id: id,
        footprint: [1, 1, 1],
        height: 0,
    };
    let mut cat = crate::entity::Catalogue::default();
    cat.push(ty("fences", b"iron", 5101));
    cat.push(ty("paths", b"dirt", 5102));
    cat.push(ty("objects", b"tree", 5103));
    cat.push(ty("animals", b"lion", 5006));
    let names = |locale: u32, stored: &[&str]| {
        let mut z = zoo(4, 4, (0, 0));
        z.locale = locale;
        for (&(class, name), stored) in [
            ("fences", "iron"),
            ("paths", "dirt"),
            ("objects", "tree"),
            ("animals", "lion"),
            ("animals", "lion"),
        ]
        .iter()
        .zip(stored)
        {
            let mut e = typed(class, name, 0, 0, 0);
            e.subtype = "f".into();
            e.common.as_mut().unwrap().name = (*stored).into();
            z.entities.push(e);
        }
        let language = Language {
            number: 1036,
            ..Language::shipped()
        };
        let mut world = World::with_language(z, |_| None, language);
        world.units.names = [
            (5101, "Fence".to_string()),
            (5102, "Path".to_string()),
            (5103, "Tree".to_string()),
            (5006, "Lion".to_string()),
        ]
        .into();
        world.name_loaded_entities(&cat);
        (world.zoo.entities.iter())
            .map(|e| e.common.as_ref().unwrap().name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(1036, &["", "", "", "", ""]),
        ["Fence", "Path", "Tree", "Lion 1", "Lion 2"],
        "matching locale, every name empty"
    );
    assert_eq!(
        names(1036, &["", "A", " ", "Mine", ""]),
        ["Fence", "A", " ", "Mine", "Lion 1"],
        "stored names are kept, even spaces; the counter is the new world's"
    );
    assert_eq!(
        names(1033, &["A", "", " ", "B", ""]),
        ["Fence", "Path", "Tree", "Lion 1", "Lion 2"],
        "other locale"
    );
}

#[test]
fn a_name_made_at_the_add_needs_a_visible_character_for_every_class() {
    let ty = |class: &'static str| crate::entity::EntityType {
        class,
        type_name: b"x".to_vec(),
        subtype: Vec::new(),
        file: None,
        config: None,
        name_id: 1,
        footprint: [1, 1, 1],
        height: 0,
    };
    let mut world = World::new(zoo(4, 4, (0, 0)), |_| None);
    for class in ["fences", "paths", "objects", "ambient", "tankwall"] {
        for (text, name) in [
            ("  ", ""),
            ("", ""),
            ("\u{e9}", ""),
            ("a", "a"),
            (" a ", " a "),
        ] {
            assert_eq!(
                crate::place::unit::name(&mut world, &ty(class), text),
                name,
                "{class} {text:?}"
            );
        }
    }
}

#[test]
fn a_numbered_name_with_an_empty_text_stays_empty_and_takes_no_number() {
    let ty = |class: &'static str| crate::entity::EntityType {
        class,
        type_name: b"x".to_vec(),
        subtype: b"s".to_vec(),
        file: None,
        config: None,
        name_id: 1,
        footprint: [1, 1, 1],
        height: 0,
    };
    let mut world = World::new(zoo(4, 4, (0, 0)), |_| None);
    for class in [
        "animals",
        "keeper",
        "building",
        "filter",
        "guests",
        "helicopter",
    ] {
        let t = ty(class);
        assert_eq!(crate::place::unit::name(&mut world, &t, ""), "", "{class}");
    }
    assert!(world.zoo.names.is_empty(), "no counter was touched");
    assert_eq!(
        crate::place::unit::name(&mut world, &ty("animals"), "Lion"),
        "Lion 1"
    );
}

#[test]
fn a_loaded_guest_with_an_empty_name_is_named_guest_n_by_the_guest_counter() {
    let ty = |name: &[u8]| crate::entity::EntityType {
        class: "guests",
        type_name: name.to_vec(),
        subtype: Vec::new(),
        file: None,
        config: None,
        name_id: 9507,
        footprint: [1, 1, 1],
        height: 0,
    };
    let mut cat = crate::entity::Catalogue::default();
    cat.push(ty(b"man"));
    cat.push(ty(b"woman"));
    let names = |guest_name: &str| {
        let mut z = zoo(4, 4, (0, 0));
        z.locale = 1033;
        z.names.insert("guests".into(), 60);
        for (kind, stored) in [("man", ""), ("woman", "Kept"), ("woman", ""), ("man", "")] {
            let mut e = typed("guests", kind, 0, 0, 0);
            e.common.as_mut().unwrap().name = stored.into();
            z.entities.push(e);
        }
        let mut world = World::new(z, |_| None);
        world.units.guest_name = guest_name.into();
        world.units.names = [(9507, "Man".to_string())].into();
        world.name_loaded_entities(&cat);
        let names: Vec<_> = (world.zoo.entities.iter())
            .map(|e| e.common.as_ref().unwrap().name.clone())
            .collect();
        (names, world.zoo.names["guests"])
    };
    assert_eq!(
        names("Guest"),
        (
            ["Guest 1", "Kept", "Guest 2", "Guest 3"]
                .map(String::from)
                .to_vec(),
            60
        ),
        "the new world's counter in file order, the file's counter put back"
    );
    assert_eq!(names("").0, ["", "Kept", "", ""], "no text, no name");
}

#[test]
fn a_typed_name_replaces_the_old_one_only_with_a_visible_character() {
    let mut z = zoo(4, 4, (0, 0));
    z.entities.push(typed("animals", "lion", 0, 0, 0));
    z.entities[0].common.as_mut().unwrap().name = "Old".into();
    let mut world = World::new(z, |_| None);
    let name = |w: &World| w.zoo.entities[0].common.as_ref().unwrap().name.clone();
    for bytes in [&b""[..], b"   ", b"\t\xa0\xe9"] {
        world.rename_entity(0, bytes);
        assert_eq!(name(&world), "Old", "{bytes:?}");
    }
    world.rename_entity(0, b" New ");
    assert_eq!(name(&world), " New ");
}

#[test]
fn set_install_takes_the_numbers_of_the_install_as_the_game_start_does() {
    let dir = crate::fixtures::TempDir::new("set_install");
    dir.write("zoo.ini", b"[AI]\nexhibitServiceInterval=33\n");
    dir.write(
        "fences/fence.ai",
        b"[Decay]\nminDecayTime=5\nmaxDecayTime=90\n",
    );
    let vfs = crate::vfs::Vfs::open(&dir.0).unwrap();
    let mut world = World::new(zoo(2, 2, (0, 0)), |_| None);
    world.set_install(&vfs, vec![false, true], 7);
    assert_eq!(world.units.service_interval, 33);
    assert_eq!(world.water, [false, true]);
    assert_eq!(world.units.class.reset_interval, 7);
    assert_eq!(world.decay, Decay { min: 5, max: 90 });
}

#[test]
fn the_dollar_key_picks_only_exhibit_fence_pieces_inside_the_zoo_clear_of_water_and_the_zoo_wall() {
    let mut zoo = zoo(8, 8, (1, 4));
    zoo.entities.push(entity("gate", 96, 288, 6));
    for row in 0..8 {
        zoo.entities
            .push(entity("zwall", 4 * 64 + 63, row * 64 + 32, 2));
    }
    // The pieces, with the tiles on water: 7 and 6 of row 6 and 7.
    zoo.tiles[6 * 8 + 7].terrain = 1;
    zoo.tiles[7 * 8 + 7].terrain = 1;
    let first = zoo.entities.len();
    let pieces = [
        ("plain", 6 * 64 + 32, 64, 0, true),
        ("zgate", 6 * 64 + 32, 2 * 64, 0, false),
        ("zwall", 6 * 64 + 32, 3 * 64, 0, false),
        ("plain", 64 + 32, 64, 0, false),
        ("plain", 5 * 64, 5 * 64 + 32, 6, false),
        ("plain", 6 * 64 + 63, 6 * 64 + 32, 2, false),
        ("plain", 7 * 64 + 32, 7 * 64, 0, false),
        ("plain", 5 * 64 + 32, 7 * 64, 0, true),
    ];
    for (class, x, y, d, _) in pieces {
        zoo.entities.push(entity(class, x, y, d));
    }
    let mut world = World::new(zoo, shape);
    world.set_water(vec![false, true]);
    let wanted: Vec<usize> = (first..)
        .zip(pieces)
        .filter_map(|(at, p)| p.4.then_some(at))
        .collect();
    assert_eq!(world.dollar_candidates(), wanted);
}

/// The index a build from the entities gives, with the units held as they are.
fn built(world: &World) -> (Scene, Vec<usize>) {
    let (mut scene, owner) = index(&world.zoo, &world.shapes);
    for (o, held) in world.scene.held() {
        match held {
            Held::Unlisted => scene.unlist_unit(o),
            Held::Hidden => scene.hide_unit(o),
            Held::Lifted => scene.lift_unit(o),
            Held::Boxed => assert!(scene.hold(o, world.scene.boxed(o).unwrap())),
        }
    }
    (scene, owner)
}

#[test]
fn the_index_followed_through_adds_and_removals_is_the_one_a_build_gives() {
    let unit = |tx: i32, row: i32| entity("unit", tx * 64 + 32, row * 64 + 32, 0);
    let mut world = walled(&[3]);
    world.add(entity("path", 32, 32, 0), shape(&entity("path", 0, 0, 0)));
    let same = |w: &World, step: &str| {
        let (scene, owner) = built(w);
        assert!(w.scene == scene && w.owner == owner, "{step}");
    };
    let mut ids: Vec<u32> = [(0, 6), (2, 6), (5, 6), (0, 2), (2, 2), (6, 1)]
        .map(|(tx, row)| world.add(unit(tx, row), shape(&unit(tx, row))).unwrap())
        .into();
    world.add(
        entity("tent", 6 * 64, 6 * 64 + 32, 0),
        shape(&entity("tent", 0, 0, 0)),
    );
    same(&world, "adds");
    // The units walk onto each other's tiles, which puts them out of the list order, one walks
    // off the map, and some are held.
    for (k, &id) in ids.iter().enumerate().rev() {
        let at = world.find(id).unwrap();
        let x = if k == 5 { -64 } else { 2 * 64 + 10 * k as i32 };
        world.place_unit(at, (x, 6 * 64 + 32, 0), 3);
    }
    let at = |w: &World, id: u32| w.find(id).unwrap();
    world.hide_unit(at(&world, ids[1]));
    world.lift_unit(at(&world, ids[3]));
    world.unlist_unit(at(&world, ids[4]));
    // A crate holds a quadrant, which the follow and the build keep alike (the checks below).
    assert!(world.hold_crate(at(&world, ids[2])));
    for k in [5, 0, 2] {
        assert!(world.remove(ids.remove(k)));
        same(&world, "a unit removed");
        let id = world.add(unit(k as i32, 6), shape(&unit(0, 0))).unwrap();
        ids.push(id);
        same(&world, "a unit added");
    }
    // A piece that holds slots goes with a build; the units after it follow.
    assert!(world.remove(world.zoo.entities[0].common.as_ref().unwrap().id));
    same(&world, "the gate removed");
    while let Some(id) = ids.pop() {
        assert!(world.remove(id));
        same(&world, "the last units removed");
    }
}

#[test]
fn the_height_count_moves_with_the_ground_height_and_its_undo_only() {
    let mut world = walled(&[]);
    let at = world.heights;
    world.begin();
    world.set_tile(2, 2, 0, 0, 5);
    assert_eq!(world.heights, at, "a paint keeps the heights");
    world.set_tile(2, 2, 3, 0x05, 5);
    assert_eq!(world.heights, at + 1);
    assert!(!world.undo().is_empty());
    assert_eq!(world.heights, at + 2);
}

#[test]
fn a_crate_that_holds_quadrants_is_painted_once_and_is_big_over_a_tile() {
    use crate::render::order::{Item, paint_order};
    let crate_shape = |e: &Entity| {
        shape(e).map(|s| match e.type_name.as_str() {
            "crate" => Shape {
                kind: Kind::Unit,
                footprint: (2, 4),
                forms: Some([(2, 2), (4, 4)]),
                ..s
            },
            _ => s,
        })
    };
    let mut world = World::new(zoo(8, 8, (7, 7)), crate_shape);
    // A 4 x 4 crate at a tile corner holds the 16 quadrants of the 4 tiles around it.
    let mut piece = entity("unit", 3 * 64, 3 * 64, 0);
    piece.type_name = "crate".into();
    let id = world.add(piece.clone(), crate_shape(&piece)).unwrap();
    let at = world.find(id).unwrap();
    let painted = |w: &World| {
        let o = w.owner.binary_search(&at).unwrap();
        paint_order(&w.scene)
            .iter()
            .filter(|i| **i == Item::Object(o))
            .count()
    };
    let tiles = [2 * 8 + 2, 2 * 8 + 3, 3 * 8 + 2, 3 * 8 + 3];
    assert_eq!((painted(&world), world.holds(at)), (1, false));
    assert!(
        tiles
            .iter()
            .all(|&t| world.units_on(t).count() <= 1 && !world.big(t))
    );
    assert!(world.hold_crate(at));
    assert_eq!((painted(&world), world.held(at)), (1, 16));
    assert!(tiles.iter().all(|&t| world.big(t) && world.sized(t)));
    assert!(tiles.iter().all(|&t| world.units_on(t).next().is_none()));
    assert_eq!(world.carried(tiles[0]), tiles, "its tiles move as one");
    // Freed, it is a unit on its tile again and holds nothing.
    world.free_crate(at);
    assert_eq!((painted(&world), world.held(at)), (1, 0));
    assert!(tiles.iter().all(|&t| !world.big(t) && !world.sized(t)));
    assert!(world.units_on(3 * 8 + 3).any(|u| u == at));
}
