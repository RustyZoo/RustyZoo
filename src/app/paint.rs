//! The picture of a pass: the map staged again after an edit, and the window painted when its
//! look changed.

use super::*;

/// What the log must not see of the pictures drawn between two firings of the draw timer: a replay
/// draws none of them, and must log the same.
#[derive(Debug, Clone, Copy)]
pub(super) struct Between {
    /// The look of the last picture before them, which a replay has too.
    look: Look,
    /// One of the pictures showed a change of the interface, which a replay has yet to paint.
    interface: bool,
}

impl App<'_> {
    /// Paints at a firing of the draw timer. The screen needs it when its picture is out of date.
    /// The log tells it when a replay paints: its picture is still the last one before those that
    /// [`App::repaint_scroll`] drew, and it has yet to paint what they showed of the interface. The
    /// interface is then painted now, as the replay does it: the price at the pointer follows the
    /// pointer without marking a change.
    pub(super) fn draw(&mut self) {
        let changed = self.painted.is_none() || self.stale.is_some() || self.interface_changed();
        let replay =
            (self.between).map(|last| changed || last.interface || Some(last.look) != self.look());
        if let (Some(true), Some(ui)) = (replay, &mut self.ui) {
            ui.touch();
        }
        let painted = self.paint();
        self.logged = replay.unwrap_or(painted);
        self.drew = painted || self.logged;
    }

    /// Whether the interface changed since it was painted last.
    fn interface_changed(&self) -> bool {
        self.ui.as_ref().is_some_and(Interface::dirty)
    }

    /// Paints the window of the view if it differs from the last frame: the camera moved or the
    /// interface changed.
    pub(super) fn paint(&mut self) -> bool {
        let look = self.look();
        let moved = self.painted != look;
        let stale = std::mem::take(&mut self.stale);
        self.between = None;
        if !moved && stale.is_none() && !self.interface_changed() {
            return false;
        }
        // The one place that draws the map; the zoom of the camera applies here.
        let target = match self.ui {
            Some(_) => &mut self.map,
            None => &mut self.frame,
        };
        if let Some(game) = &self.game
            && (moved || stale.is_some())
        {
            let (x, y) = game.camera.scroll;
            let (zoom, grid) = (game.camera.zoom, game.grid);
            // Where the picture was drawn, when it only has to be shifted.
            let from = (self.painted)
                .filter(|&(_, z, r, g)| (z, r, g) == (zoom, game.camera.rotation, grid))
                .filter(|_| stale.is_none());
            match (moved, from) {
                (true, Some((old, ..))) => {
                    game.staged.scroll(target, old, (x, y), zoom, grid);
                }
                (true, None) => game.staged.draw(target, x, y, zoom, grid),
                (false, _) => {
                    game.staged
                        .redraw(target, x, y, zoom, grid, &stale.unwrap_or_default())
                }
            }
            self.painted = look;
        }
        if let Some(ui) = &mut self.ui {
            let map = &self.map;
            let game = self.game.is_some();
            ui.paint(&mut self.frame, &mut |frame, rect| {
                if game {
                    copy_rect(frame, map, rect);
                }
            });
            // The cost of the pending object or of the brush, next to the pointer (placing 4.5,
            // terrain editing 7.3).
            if let Some(amount) = self.game.as_ref().and_then(Game::cost) {
                let text = place::cost_text(ui.string(SYMBOL), amount);
                ui.pointer_text(&mut self.frame, &to_cp1252(&text), COST_OFFSET);
            }
            if self.timers.speed.developer() {
                ui.corner_text(&mut self.frame, b"developer mode");
            }
        }
        true
    }

    /// Draws the map where the view has moved to since the last picture, between two firings of the
    /// draw timer; whether it did. The timers, the animations and the log do not see it.
    pub fn repaint_scroll(&mut self) -> bool {
        let (Some(look @ (old, z, r, g)), Some((now, nz, nr, ng))) = (self.painted, self.look())
        else {
            return false;
        };
        if self.fired.draw || (nz, nr, ng) != (z, r, g) || now == old {
            return false;
        }
        let mut between = self.between.unwrap_or(Between {
            look,
            interface: false,
        });
        between.interface |= self.interface_changed();
        let painted = self.paint();
        self.between = Some(between);
        painted
    }

    /// Stages the map again when an edit changed the world since the last draw: the picture is
    /// the final state at once. A map that cannot be staged keeps the old picture.
    pub(super) fn restage(&mut self) {
        let dirty = match &mut self.game {
            Some(game) => game.world.take_dirty(),
            None => return,
        };
        // An edit may change what the place under the pointer is worth.
        if dirty {
            self.aim(false);
        }
        playing!(self, game);
        game.camera
            .follow_terrain(&game.world.zoo, game.world.heights);
        // The pending object and the terrain highlights are transient items: the picture is made
        // again when they changed.
        let mut want = match game.placing.run.is_empty() {
            true => game
                .placing
                .pending
                .as_ref()
                .map_or_else(Extra::default, |p| p.extra(&game.placing.tints)),
            false => place::extra_of(&game.placing.run, &game.placing.tints),
        };
        // A pending or carried egg or crate is drawn as one (unit placing 9.1).
        let carried = (game.carry.as_ref()).and_then(|c| Some(&game.world.units.get(c.id)?.part));
        let part = carried.or(game.placing.made.as_ref().map(|m| &m.part));
        let anim = match part {
            Some(crate::unit::Part::Animal(a)) if a.egg => Some("egg_idle"),
            Some(crate::unit::Part::Animal(a)) if a.crated => Some("box_idle"),
            _ => None,
        };
        want.ghosts.iter_mut().for_each(|g| g.anim = anim);
        want.marks.clone_from(&game.marks);
        want.hide = game.view.hide;
        want.shown = game.shown();
        want.hidden.extend(game.carry.as_ref().map(|c| c.id));
        want.hidden.extend_from_slice(game.world.hidden_sparkles());
        want.selected = game.selected;
        let animal = game
            .selected
            .and_then(|id| match &game.world.units.get(id)?.part {
                crate::unit::Part::Animal(a) => Some((a.egg, a.crated)),
                _ => None,
            });
        want.form = match animal {
            Some((true, _)) => Form::Egg,
            Some((_, true)) => Form::Crate,
            _ => Form::Plain,
        };
        want.faces.clone_from(&game.world.units.reactions);
        want.filters = game.world.filter_looks();
        want.connectors = game.world.connector_ids();
        want.platform = game.world.platform_ids();
        // Drawing a building takes out the top user it finds in another task (9.5.1 point 4.3):
        // the buildings in the view, whose frame this is.
        let drawn = crate::building::drawn::drawn_users(
            &game.world,
            self.renderer.catalogue(),
            game.view.hide,
        );
        let target = self.ui.as_ref().map_or(&self.frame, |_| &self.map);
        let size = (target.width, target.height);
        let (scroll, zoom) = (game.camera.scroll, game.camera.zoom);
        for &(building, unit) in &drawn.leave {
            if game.staged.in_view(building, size, scroll, zoom) {
                crate::building::top::take_out(&mut game.world, building, unit);
            }
        }
        (want.pad, want.bare) = (drawn.pad, drawn.bare);
        want.idle = Frames(self.sim.idle_frames());
        want.looks = self.sim.idle_looks();
        want.marks.extend(game.selection);
        game.dozer_extra(&mut want);
        want.marks.extend(game.assign_marks());
        if !dirty && want == game.extra {
            // Only the frames of the idle animations moved: no new staging.
            let size = (self.frame.width, self.frame.height);
            let at = (game.camera.scroll, game.camera.zoom);
            let rects = game.staged.reframe(&want.idle, size, at.0, at.1);
            let drawn = self.painted.is_some()
                && self.painted == Some((at.0, at.1, game.camera.rotation, game.grid));
            match (drawn, rects) {
                (true, Some(rects)) if !rects.is_empty() => {
                    self.stale.get_or_insert_default().extend(rects)
                }
                (true, None) => (self.painted, self.stale) = (None, None),
                (false, Some(rects)) if rects.is_empty() => {}
                (false, _) => (self.painted, self.stale) = (None, None),
                _ => {}
            }
            game.extra = want;
            return;
        }
        match self
            .renderer
            .stage_with(&game.world.zoo, game.camera.rotation, false, &want)
        {
            Ok(staged) => {
                let old = std::mem::replace(&mut game.staged, staged);
                // The map drawn for the old staging is mended where the new one differs.
                let (x, y) = game.camera.scroll;
                let size = (self.frame.width, self.frame.height);
                let drawn = self.painted.is_some()
                    && self.painted
                        == Some((
                            game.camera.scroll,
                            game.camera.zoom,
                            game.camera.rotation,
                            game.grid,
                        ));
                let changes = drawn
                    .then(|| {
                        game.staged
                            .changes(&old, size, (x, y), game.camera.zoom, game.grid)
                    })
                    .flatten();
                match changes {
                    Some(rects) => self.stale.get_or_insert_default().extend(rects),
                    None => (self.painted, self.stale) = (None, None),
                }
                if dirty {
                    self.lines.world.push("stage".to_string());
                }
            }
            Err(why) => self.lines.world.push(format!("stage failed: {why}")),
        }
        game.extra = want;
    }

    /// The camera as it looks now; `None` without a game.
    pub(super) fn look(&self) -> Option<Look> {
        self.game
            .as_ref()
            .map(|g| (g.camera.scroll, g.camera.zoom, g.camera.rotation, g.grid))
    }
}

/// Copies the rectangle (left, top, width, height) of `from` to the same place of `to`, clipped.
fn copy_rect(to: &mut Framebuffer, from: &Framebuffer, (x, y, w, h): (i32, i32, i32, i32)) {
    let left = x.max(0) as usize;
    let right =
        (i64::from(x) + i64::from(w)).clamp(0, i64::from(to.width.min(from.width))) as usize;
    for row in
        y.max(0)..(i64::from(y) + i64::from(h)).min(i64::from(to.height.min(from.height))) as i32
    {
        let range = (row as usize * to.width as usize + left) * 4
            ..(row as usize * to.width as usize + right) * 4;
        if range.start < range.end {
            to.pixels[range.clone()].copy_from_slice(&from.pixels[range]);
        }
    }
}

/// FNV-1a over the pixels of a frame.
pub fn frame_hash(frame: &Framebuffer) -> u64 {
    frame.pixels.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The FNV-1a hashes of up to four frames at once, each as [`frame_hash`] gives it: the four sums
/// are independent, so the processor works on them side by side, about four times as fast as one
/// after the other. Frames of different sizes are hashed one by one.
pub fn frame_hashes(frames: &[&Framebuffer]) -> Vec<u64> {
    let size = frames.first().map_or(0, |f| f.pixels.len());
    if frames.len() > 4 || frames.iter().any(|f| f.pixels.len() != size) {
        return frames.iter().map(|f| frame_hash(f)).collect();
    }
    // Missing lanes repeat the first frame.
    let lane = |k: usize| {
        frames
            .get(k)
            .or(frames.first())
            .map_or(&[][..], |f| &f.pixels)
    };
    let data = [lane(0), lane(1), lane(2), lane(3)];
    let mut hash = [0xcbf2_9ce4_8422_2325u64; 4];
    for i in 0..size {
        for (h, d) in hash.iter_mut().zip(data) {
            *h = (*h ^ u64::from(d[i])).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash[..frames.len()].to_vec()
}

impl Game {
    /// The animation and frame each unit holds, for the picture.
    pub(super) fn shown(&self) -> Vec<Shown> {
        (self.world.units.iter())
            .filter(|u| !u.animation.name.is_empty())
            .map(|u| Shown {
                id: u.id,
                animation: u.animation.name.clone(),
                frame: u.animation.shown(),
            })
            .chain(self.world.units.gate_frames().map(|(id, frame)| Shown {
                id,
                animation: "idle".into(),
                frame,
            }))
            .chain(self.world.portal_frames().map(|(id, frame)| Shown {
                id,
                animation: "portal".into(),
                frame,
            }))
            .collect()
    }

    /// The centre of the map view in view space, where the sounds are heard from (sound 5).
    pub(super) fn listener(&self) -> (i64, i64) {
        let camera = &self.camera;
        let (w, h) = (i64::from(camera.size.0), i64::from(camera.size.1));
        (
            i64::from(camera.scroll.0) + w / 2,
            i64::from(camera.scroll.1) + h / 2,
        )
    }

    /// The rotor loops of the helicopters that play, as the sound object holds them (staff 7.11.2):
    /// the voice is one per helicopter, and the sound is not placed again.
    pub(super) fn rotor_sounds(&self) -> Vec<UnitSound> {
        let rotors = self.world.units.iter().filter_map(|u| {
            let crate::unit::Part::Staff(s) = &u.part else {
                return None;
            };
            let r = s.heli.rotor.as_ref().filter(|r| r.playing)?;
            Some(UnitSound {
                id: u.id,
                file: r.file.clone()?,
                voice: format!("rotor {}", u.id),
                base: r.heard.0,
                at: (0, 0),
                distance: r.heard.1,
                pan: r.pan,
            })
        });
        rotors.collect()
    }

    /// Where the sounds are heard from, for the units' sound rules.
    pub(super) fn hearing(&self) -> crate::staff::rotor::Hearing {
        crate::staff::rotor::Hearing {
            listener: self.listener(),
            rotation: self.camera.rotation,
            zoom: self.camera.zoom,
            global: self.global,
            fixes: self.world.fixes,
        }
    }

    /// A world point in the view space of the camera.
    pub(super) fn view_of(&self, (x, y, z): (i32, i32, i32)) -> (i64, i64) {
        let camera = &self.camera;
        zoom_view(camera.zoom, project(camera.rotation, x, y, z))
    }

    /// Places sounds (entity, file, voice, base term) at their entity's position in the view
    /// space of the camera, heard from the centre of the map view (sound 5). A sound whose entity
    /// is gone is dropped.
    pub(super) fn placed(
        &self,
        sounds: impl Iterator<Item = (u32, String, String, i32)>,
    ) -> Vec<UnitSound> {
        let listener = self.listener();
        let world = &self.world;
        sounds
            .filter_map(|(id, file, voice, base)| {
                let c = world.zoo.entities[world.find(id)?].common.as_ref()?;
                let at = self.view_of((c.x, c.y, c.z));
                let (distance, pan) = positional(at, listener);
                Some(UnitSound {
                    id,
                    file,
                    voice,
                    base,
                    at,
                    distance,
                    pan,
                })
            })
            .collect()
    }
}
