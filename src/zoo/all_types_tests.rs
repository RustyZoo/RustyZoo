//! A zoo with one entity of every type of the game, on a map of an old version, is saved while it
//! runs: no save is refused and no entity loses its body.

use super::Zoo;
use crate::entity::{Catalogue, type_of};
use crate::render::{MapRenderer, tank_kind};
use crate::sim::drive::Run;
use crate::unit::testing::{centre, entity};
use crate::vfs::Vfs;

#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn a_zoo_with_every_type_of_the_game_is_saved_as_it_runs() {
    let dir = std::env::var_os("ZT_DATA_DIR").expect("ZT_DATA_DIR is not set");
    let vfs = Vfs::open(std::path::Path::new(&dir)).unwrap();
    let Ok(bytes) = vfs.read("maps/large.zoo") else {
        return println!("skipped: this install has no such map");
    };
    let load = || Catalogue::load(&vfs).unwrap();
    let cat = load();
    let start = Zoo::parse_money_in(&bytes, &cat).unwrap();
    let mut run = Run::from_vfs(&vfs, &[], load(), start, 1, Some(false));
    let renderer = MapRenderer::new(&vfs, &cat);
    let text = |b: &[u8]| b.iter().map(|&b| char::from(b)).collect::<String>();
    let across = (run.world.zoo.width as i32 - 4) / 3;
    for (i, ty) in (0..).zip(&cat.types) {
        let at = centre((2 + 3 * (i % across), 2 + 3 * (i / across)));
        let mut e = entity(ty.class, &text(&ty.type_name), 0, at, 0);
        e.subtype = text(&ty.subtype);
        e.common.as_mut().unwrap().name = crate::place::unit::named(&mut run.world, ty);
        let shape = renderer.shape(&e);
        assert!(run.world.add(e, shape).is_some(), "type {i}");
    }
    for step in 0..21 {
        run.step(200);
        if step % 10 != 0 {
            continue;
        }
        let (back, _) = Zoo::parse_money_in(&run.save().unwrap(), &cat).unwrap();
        for e in back.entities.iter().filter(|e| e.common.is_none()) {
            let fine = type_of(&cat, e).is_some_and(|ty| tank_kind(ty).transient);
            let name = (&e.class, &e.type_name, &e.subtype);
            assert!(fine, "step {step}: {name:?} has no body");
        }
    }
}
