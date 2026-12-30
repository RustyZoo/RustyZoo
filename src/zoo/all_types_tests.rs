//! A zoo with one entity of every type of the game is saved while it runs, from maps of an old,
//! a middle and a late version: no save is refused and no entity loses its body.

use super::Zoo;
use crate::entity::{Catalogue, type_of};
use crate::render::{MapRenderer, tank_kind};
use crate::sim::drive::Run;
use crate::unit::testing::{centre, entity};
use crate::vfs::Vfs;

#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn a_zoo_with_every_type_of_the_game_is_saved_month_after_month() {
    let dir = std::env::var_os("ZT_DATA_DIR").expect("ZT_DATA_DIR is not set");
    let vfs = Vfs::open(std::path::Path::new(&dir)).unwrap();
    for (n, map) in ["maps/large.zoo", "maps/dinolrg.zoo", "maps/lg_resrt.zoo"]
        .into_iter()
        .enumerate()
    {
        let Ok(bytes) = vfs.read(map) else {
            println!("skipped: no {map}");
            continue;
        };
        let cat = Catalogue::load(&vfs).unwrap();
        let start = Zoo::parse_money_in(&bytes, &cat).unwrap();
        let mut run = Run::from_vfs(&vfs, &[], cat, start, 1 + n as u32, Some(false));
        let cat = Catalogue::load(&vfs).unwrap();
        let renderer = MapRenderer::new(&vfs, &cat);
        let text = |b: &[u8]| b.iter().map(|&b| char::from(b)).collect::<String>();
        let width = run.world.zoo.width as i32;
        for (i, ty) in cat.types.iter().enumerate() {
            let (i, across) = (i as i32, (width - 4) / 3);
            let at = centre((2 + 3 * (i % across), 2 + 3 * (i / across)));
            let mut e = entity(ty.class, &text(&ty.type_name), 0, at, 0);
            e.subtype = text(&ty.subtype);
            e.common.as_mut().unwrap().name = crate::place::unit::named(&mut run.world, ty);
            let shape = renderer.shape(&e);
            assert!(run.world.add(e, shape).is_some(), "{map}: type {i}");
        }
        for step in 0..12_000 {
            run.step(200);
            if step % 1_000 != 0 {
                continue;
            }
            let (back, _) = Zoo::parse_money_in(&run.save().unwrap(), &cat).unwrap();
            for e in back.entities.iter().filter(|e| e.common.is_none()) {
                let fine = type_of(&cat, e).is_some_and(|ty| tank_kind(ty).transient);
                let name = (&e.class, &e.type_name, &e.subtype);
                assert!(fine, "{map}, step {step}: {name:?} has no body");
            }
        }
    }
}
