//! The `game` block of the report on a saved zoo: the same decisions as the panel of an exhibit
//! once it has rated it, on the tank and land exhibits of `neighbours`.

use super::neighbours::{catalogue, linked, rock};
use crate::exhibit::members::suitability;
use crate::mcp::json::{Json, parse};
use crate::unit::testing::{centre, entity, gated};
use crate::world::World;
use crate::zoo::Missing;
use crate::zoo::report::game::from;

/// The zoo of `neighbours` with a thorn the bears dislike in the tank, a briar in the land and
/// a patch of other ground, as the plaque test of the scenery has it; the tank is the first
/// exhibit of the file, the land the second.
fn zoo() -> World {
    let mut w = gated(linked());
    let mut put = |name: &str, tile: (i32, i32)| {
        let shape = rock(tile).1;
        w.unrecorded(|w| w.add(entity("objects", name, 0, centre(tile), 0), shape));
    };
    put("thorn", (3, 2));
    put("briar", (8, 3));
    w.zoo.tiles[2 * 12 + 7].terrain = 3;
    w.zoo.habitat_tiles = vec![(2, 2), (6, 2)];
    w
}

fn block(w: World, missing: &Missing) -> Json {
    let name = |id: i32| match id {
        9 => "Briar".to_string(),
        _ => String::new(),
    };
    let text = from(w, &catalogue(), missing, &name).to_string();
    parse(&text).unwrap()
}

/// The animal of entity id `id` in the block.
fn animal(block: &Json, id: f64) -> Json {
    let Some(Json::Arr(list)) = block.get("animals") else {
        panic!("no animals: {block}");
    };
    let is = |a: &&Json| a.get("id").and_then(Json::as_f64) == Some(id);
    list.iter().find(is).unwrap().clone()
}

fn codes(animal: &Json) -> Vec<String> {
    let Some(Json::Arr(list)) = animal.get("advice") else {
        panic!("no advice: {animal}");
    };
    let code = |a: &Json| {
        let important = matches!(a.get("important"), Some(Json::Bool(true)));
        let code = a.get("code").and_then(Json::as_str).unwrap();
        let terrain = a.get("terrain").and_then(Json::as_f64);
        let object = a.get("object").and_then(Json::as_str);
        let code = format!(
            "{code}{}",
            terrain.map_or(String::new(), |t| format!("#{t}"))
        );
        format!(
            "{code}{}{}",
            if important { "!" } else { "" },
            object.map_or(String::new(), |o| format!("@{o}"))
        )
    };
    list.iter().map(code).collect()
}

#[test]
fn the_block_has_the_advice_and_the_suitability_of_the_panel_after_its_first_rating() {
    let cat = catalogue();
    let plain = zoo();
    let at = |w: &World, id| w.find(id).unwrap();
    // Before its first rating the plaque of the land bear has the scenery it dislikes, and no
    // line about the ground: the bits are written by the rating.
    let ground = 9900 + 1 + crate::exhibit::rating::bit::terrain(3) as i32 + 1;
    let before = crate::panel::exhibit::plaque_lines(&plain, &cat, at(&plain, 3));
    assert!(!before.iter().any(|l| l.0 == ground));
    let b = block(zoo(), &Missing::default());
    assert_eq!(b.get("rules").and_then(Json::as_str), Some("original"));
    // The land bear: the ground it lacks and has too much of, and its briar.
    let bear = animal(&b, 3.0);
    assert_eq!(
        codes(&bear),
        ["few_terrain#0!", "many_terrain#3!", "disliked!@Briar"]
    );
    assert_eq!(bear.get("exhibit").and_then(Json::as_f64), Some(2.0));
    let num = |a: &Json, key| a.get(key).and_then(Json::as_f64);
    assert_eq!(
        num(&bear, "suitability"),
        Some(f64::from(suitability(&plain, &cat, at(&plain, 3))))
    );
    // The ground number has a field of its own, and every other code has none.
    let advice = |a: &Json, n: usize| {
        a.get("advice").and_then(|l| match l {
            Json::Arr(l) => l.get(n).cloned(),
            _ => None,
        })
    };
    let raw = |a: Option<Json>| a.unwrap().to_string();
    assert_eq!(
        raw(advice(&bear, 1)),
        r#"{"code":"many_terrain","important":true,"object":null,"terrain":3}"#
    );
    assert_eq!(
        raw(advice(&bear, 2)),
        r#"{"code":"disliked","important":true,"object":"Briar","terrain":null}"#
    );
    assert_eq!(bear.get("level").and_then(Json::as_str), Some("bad"));
    // The bear that swims keeps the bits of its home, the land: only the tank's thorn.
    let swimmer = animal(&b, 1.0);
    assert_eq!(codes(&swimmer), ["disliked!"]);
    assert_eq!(num(&swimmer, "exhibit"), Some(1.0));
    // The shark lacks nothing, and the level is the bar's.
    let shark = animal(&b, 2.0);
    assert_eq!(codes(&shark), Vec::<String>::new());
    assert_eq!(shark.get("level").and_then(Json::as_str), Some("good"));
}

#[test]
fn a_fence_type_the_game_files_lack_leaves_no_animal_advice_and_is_counted() {
    let mut missing = Missing::default();
    missing.add("fences", "gone", "");
    let b = block(zoo(), &missing);
    assert_eq!(b.get("animals"), Some(&Json::Null));
    assert_eq!(
        b.get("missing")
            .and_then(|m| m.get("fences"))
            .and_then(Json::as_f64),
        Some(1.0)
    );
    // Another kind is counted, and the animals still have their advice.
    let mut missing = Missing::default();
    missing.add("objects", "gone", "");
    let b = block(zoo(), &missing);
    assert_eq!(
        b.get("missing")
            .and_then(|m| m.get("scenery"))
            .and_then(Json::as_f64),
        Some(1.0)
    );
    assert!(!codes(&animal(&b, 3.0)).is_empty());
}

#[test]
fn an_egg_has_no_advice_and_the_scoring_is_the_worlds() {
    let mut w = zoo();
    w.fixes = true;
    if let crate::unit::Part::Animal(a) = &mut w.units.get_mut(3).unwrap().part {
        a.egg = true;
    }
    let b = block(w, &Missing::default());
    assert_eq!(b.get("rules").and_then(Json::as_str), Some("enhanced"));
    let egg = animal(&b, 3.0);
    assert_eq!(egg.get("advice"), Some(&Json::Null));
    assert_eq!(egg.get("suitability").and_then(Json::as_f64), Some(100.0));
}
