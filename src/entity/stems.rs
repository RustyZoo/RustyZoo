//! References to user-made types by file name (mods 17.4). A user-made type may write the stem
//! of another user-made type, instead of its number, in five lists: prey, preferred object,
//! compatible animals, suitable objects and building slots. The names are replaced by numbers
//! once, after every type is read and numbered; the readers then see numbers only. Ordinary
//! types take numbers only (a name there reads as 0).

use super::EntityType;
use super::catalogue::is_of_class;
use crate::config::to_int;
use crate::usertext::NAMES;
use std::sync::Arc;

/// The name a user type is registered under: the type name of an animal, guest or staff type, the
/// subtype name of any other class.
pub(super) fn user_name(ty: &EntityType) -> &[u8] {
    match matches!(ty.class, "animals" | "guests") || is_of_class(ty.class, "staff") {
        true => &ty.type_name,
        false => &ty.subtype,
    }
}

/// The number a value of one of the five lists of a user type stands for. The leading integer
/// (no hexadecimal) counts when it is 100 or more. Anything smaller is a name: lower-cased, it is
/// compared exactly with the registered name of each numbered user type, and an unknown name
/// gives 0.
pub(crate) fn user_number(types: &[EntityType], value: &[u8]) -> i32 {
    let leading = match value.trim_ascii_start().starts_with(b"0x") {
        true => 0,
        false => to_int(value).unwrap_or(0),
    };
    if leading >= 100 {
        return leading;
    }
    let name = value.to_ascii_lowercase();
    let mut users = types.iter().filter(|t| NAMES.contains(&t.name_id));
    users
        .find(|t| user_name(t) == name)
        .map_or(0, |t| t.name_id)
}

/// The values of `key` in the `Characteristics/Integers` of a user type: the first section that
/// has at least one key decides, whether or not it holds `key`; the sections are tried in the
/// order the subtype, the default subtype, the plain one.
pub(crate) fn user_list<'a>(ty: &'a EntityType, key: &str) -> &'a [Vec<u8>] {
    let Some(config) = ty.config.as_deref() else {
        return &[];
    };
    let default = (config.section("Global"))
        .and_then(|g| g.get("DefaultSubtype"))
        .unwrap_or_default();
    [&ty.subtype[..], default, b""]
        .into_iter()
        .find_map(|prefix| {
            let name = [prefix, if prefix.is_empty() { b"" } else { b"/" }, INTEGERS].concat();
            let section = config.section(name)?;
            section.keys().next().map(|_| section.get_all(key))
        })
        .unwrap_or(&[])
}

const INTEGERS: &[u8] = b"Characteristics/Integers";

/// Replaces the names by numbers in the lists a user type owns: `cPrey`, the ids of
/// `cCompatibleAnimals` and `cSuitableObjects` (the 1st, 3rd, ... values; the others are scores)
/// and the `id` of each slot. `user` tells which types were user-made before they were numbered.
/// The preferred object is read the same way when it is used ([`user_list`]).
pub(super) fn resolve(types: &mut [EntityType], user: &[bool]) {
    for i in (0..types.len()).filter(|&i| user[i]) {
        let Some(config) = types[i].config.as_deref() else {
            continue;
        };
        let slots = config
            .section("slots")
            .map_or(&[][..], |s| s.get_all("name"));
        let mut fresh = config.clone();
        let mut changed = false;
        fresh.map_values(|section, key, at, value| {
            let integers = section == INTEGERS || section.ends_with(b"/Characteristics/Integers");
            let listed = match key {
                b"cPrey" => integers,
                b"v" => {
                    matches!(section, b"cCompatibleAnimals" | b"cSuitableObjects") && at % 2 == 0
                }
                b"id" => slots.iter().any(|name| name == section),
                _ => false,
            };
            if !listed {
                return None;
            }
            let number = user_number(types, value).to_string().into_bytes();
            (number != value).then(|| {
                changed = true;
                number
            })
        });
        if changed {
            types[i].config = Some(Arc::new(fresh));
        }
    }
}
