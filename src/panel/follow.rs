//! The picture of the follow button of the unit panels.

use crate::build::{number, plain};
use crate::entity::EntityType;
use crate::panel::exhibit::list_icon;
use crate::ui::interface::Interface;
use crate::ui::layout::Picture;
use crate::vfs::Vfs;

/// The animation of an animal's follow button: its egg's, its crate's, else the idle one.
pub(crate) fn animal_animation(egg: bool, crated: bool) -> &'static str {
    match (egg, crated) {
        (true, _) => "egg_idle",
        (_, true) => "box_idle",
        _ => "idle",
    }
}

/// The icon zoom of the picture `name` of `ty` (information panels 4.3.1.1 point 3): a crate's is
/// `cBoxedIconZoom`, which is `cIconZoom` when the type has none, an egg's `cEggIconZoom` (0 when
/// missing), any other `cIconZoom` (0 when missing); each is read from the subtype's section, then
/// the plain one.
fn icon_zoom(ty: Option<&EntityType>, name: &str) -> i32 {
    let get = |key: &str| {
        ty.and_then(|t| number(t, key).or_else(|| plain(t, key)))
            .map(|n| n as i32)
    };
    let own = get("cIconZoom").unwrap_or(0);
    match name {
        "box_idle" => get("cBoxedIconZoom").unwrap_or(own),
        "egg_idle" => get("cEggIconZoom").unwrap_or(0),
        _ => own,
    }
}

/// Gives the follow button `button` the picture of the unit's type (information panels 4.3.1):
/// its animation `name` (`idle`, or an animal's egg or crate one; else `idle`, else the type's
/// base one) seen from the south-east at rotation 0, never mirrored, whatever the unit does and
/// the camera shows; the button centres it (at the type's icon zoom, 4.3.1.1; it is not clipped to the
/// button) and plays it from its first frame, looping, on its own clock. A type without such an animation keeps its list icon, if it has one.
pub(crate) fn set_follow_icon(
    ui: &mut Interface,
    vfs: &Vfs,
    button: i32,
    ty: Option<&EntityType>,
    name: &str,
) {
    let member = ty.and_then(|t| {
        let all = t.animations();
        let by = |n: &str| all.iter().position(|a| a.name == n);
        let found = by(name).or_else(|| by("idle")).map(|i| &all[i]);
        match found {
            Some(a) => a.member.clone(),
            None => t.base_animation()?.member,
        }
    });
    let shown = member.and_then(|m| ui.tree.picture(vfs, &m));
    let Some(Picture::Animation(a)) = shown else {
        let list = ty
            .and_then(list_icon)
            .and_then(|n| ui.tree.picture(vfs, &n));
        ui.set_icon(button, list);
        return;
    };
    // Facing 4 is the screen direction 3; the view's reflection is not used.
    let file = ui.tree.pictures.animations[a].view_of(4, 0).file;
    ui.set_icon_file(button, shown, Some(file), icon_zoom(ty, name));
}

#[cfg(test)]
pub(crate) mod tests;
