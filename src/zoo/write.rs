//! The writer: the mirror of the reader (save games 6, 7). Every section is written in the
//! order of the format, from the model where the engine has one and from the bytes kept as read
//! elsewhere. The version written is 106, whatever the version read.

use super::{Behaviour, Common, Entity, Event, Fence, MAX_VERSION, MIN_VERSION, Zoo};
use super::{fresh, unit, upgrade};
use crate::money::{CATEGORIES, Money, YEARS};
use crate::profile::Profile;
use crate::timing::Calendar;

/// The bytes written, and the language of the file, which gives the code page of its strings.
pub(super) struct Out(pub(super) Vec<u8>, pub(super) u32);

/// The figures of a fence piece that has none.
const HEALTHY: Fence = Fence {
    strength: crate::place::STRENGTH as u32,
    life: crate::place::LIFE as i32,
    timers: [0; 2],
    portal: false,
    open: false,
};

/// The most bytes of a string the game reads.
const LONGEST: usize = 4095;

impl Out {
    pub(super) fn u8(&mut self, n: u8) {
        self.0.push(n);
    }
    pub(super) fn u16(&mut self, n: u16) {
        self.0.extend(n.to_le_bytes());
    }
    pub(super) fn u32(&mut self, n: u32) {
        self.0.extend(n.to_le_bytes());
    }
    pub(super) fn i32(&mut self, n: i32) {
        self.u32(n as u32);
    }
    pub(super) fn bytes(&mut self, b: &[u8]) {
        self.0.extend(b);
    }
    /// An event record of 20 bytes.
    pub(super) fn event(&mut self, e: &Event) {
        self.u32(e.sender);
        self.u32(e.target);
        self.u32(e.data);
        self.u16(e.extra);
        self.u16(e.kind);
        self.u16(e.delay);
        self.u8(e.sender_channel);
        self.u8(e.channel);
    }
    /// A string in the code page of the language (zoo format 1), below 4096 bytes. A string never
    /// stops a save: a character the page lacks is written as a close one and a longer string is
    /// cut, with a log line.
    pub(super) fn string(&mut self, s: &str) {
        let exact = s.chars().map(|c| crate::strings::encode_char(self.1, c));
        let mut chars = exact.collect::<Option<Vec<_>>>().unwrap_or_else(|| {
            // Not for the crash reports: it can be a name somebody typed.
            crate::sayln!(
                "rustyzoo: warning: save: {s:?} is not in the code page of language {}",
                self.1
            );
            crate::strings::encode_close(self.1, s)
        });
        let mut size = chars.iter().map(Vec::len).sum::<usize>();
        if size > LONGEST {
            crate::logln!("rustyzoo: warning: save: a string of {size} bytes is cut");
            while size > LONGEST {
                size -= chars.pop().map_or(size, |b| b.len());
            }
        }
        self.u32(size as u32);
        self.0.extend(chars.concat());
    }
}

impl Zoo {
    /// The file the game saves: [`Zoo::write`] and, behind its bytes, the addition of a game of
    /// `profile` (mods 24 and 29 point 3). Every way of saving goes through here.
    pub(crate) fn save(
        &self,
        money: &Money,
        profile: Profile,
        extra: &super::Extra,
    ) -> Result<Vec<u8>, String> {
        let file = self.write(money)?;
        Ok(super::addition::add(
            file,
            &super::addition::Vers::of(profile),
            extra,
            profile == Profile::Enhanced,
        ))
    }

    /// The file of this zoo, with the cash and accounts of `money`, as version 106 (save games 6
    /// and 11.2): what the file read lacks of that version takes the values of the original. Fails
    /// only for a zoo that was not read from a file: an entity the writer has no body for is
    /// written without one (the next load leaves it out), with a log line.
    pub(crate) fn write(&self, money: &Money) -> Result<Vec<u8>, String> {
        let v = self.version;
        if !(MIN_VERSION..=MAX_VERSION).contains(&v) {
            return Err(format!("version {v} cannot be written"));
        }
        let kept = &self.kept;
        if kept.finances.is_empty() {
            return Err("the zoo was not read from a file".into());
        }
        let mut o = Out(b"TZFB".to_vec(), self.locale);
        o.u32(MAX_VERSION);
        o.u32(self.locale);
        o.u32(self.expansion);
        o.u32(self.width);
        o.u32(self.height);
        o.u32(self.entrance.0);
        o.u32(self.entrance.1);
        o.bytes(&habitats(self));
        self.shows.write_section(&mut o);
        o.u32(self.id_counter);
        if self.tiles.len() as u64 != u64::from(self.width) * u64::from(self.height) {
            return Err("the tiles do not fill the map".into());
        }
        for t in &self.tiles {
            o.i32(t.elevation);
            o.u8(t.shape);
            o.u8(t.terrain);
            o.u8(t.edges);
            o.bytes(&[0; 3]);
        }
        o.u32(self.entities.len() as u32);
        let now = crate::timing::file_time(self.clocks.calendar);
        for (i, e) in self.entities.iter().enumerate() {
            entity(&mut o, v, now, (i, e));
        }

        let view = &self.view;
        for n in [view.zoom, view.rotation, view.scroll.0, view.scroll.1] {
            o.i32(n);
        }
        o.u32(view.brush);
        o.bytes(&upgrade::scenario(&kept.scenario));
        // Only the counters above 0, as the original does.
        let named = || self.names.iter().filter(|&(_, &n)| n > 0);
        o.u32(named().count() as u32);
        for (name, &n) in named() {
            o.string(name);
            o.u32(n);
        }
        o.bytes(&finances(self, money)?);
        o.u32(kept.thoughts.len() as u32);
        for n in kept.thoughts.iter().flatten() {
            o.u32(*n);
        }
        o.u32(self.clocks.ai_rem);
        o.u32(self.clocks.ai_ticks);
        let q = &self.clocks.queue;
        for list in [&q.first, &q.second] {
            o.u32(list.len() as u32);
            list.iter().for_each(|e| o.event(e));
        }
        o.u8(q.next_is_first.into());
        o.bytes(match kept.research.is_empty() {
            true => &upgrade::NO_RESEARCH,
            false => &kept.research,
        });
        o.u32(self.awards.len() as u32);
        for &id in &self.awards {
            o.u32(id as u32);
        }
        match kept.marketing.is_empty() {
            true => o.u32(0),
            false => o.bytes(&kept.marketing),
        }
        // No cheat was used in a file of a version before 104.
        match v >= 104 {
            true => o.bytes(&kept.cheats),
            false => o.u32(0),
        }
        o.u32(self.clocks.world_rem);
        o.u32(self.clocks.world_secs);
        Ok(o.0)
    }
}

/// The habitat section in the form of version 106 (zoo format 4.1): the count, one record per entry
/// of the habitat list in its order (the tank records follow the same order), then the name counter.
/// A show info is written from the model.
fn habitats(zoo: &Zoo) -> Vec<u8> {
    let (tiles, gates, infos) = (&zoo.habitat_tiles, &zoo.habitat_gates, &zoo.habitat_info);
    let mut o = Out(Vec::new(), zoo.locale);
    o.u32(tiles.len() as u32);
    let mut tanks = zoo.tanks.iter().peekable();
    for (n, ((tile, gate), info)) in tiles.iter().zip(gates).zip(infos).enumerate() {
        let tank = tanks.next_if(|t| t.tile == *tile);
        super::habitat::write(&mut o, (*tile, *gate), info, tank, zoo.shows.info(n));
    }
    o.u32(zoo.kept.name_counter);
    o.0
}

/// The game block as read, with the modelled values written over it (the play time, the word after
/// the cash, is the model's), and the fields a version lacks (31 rows of accounts, the date after the
/// adult price) added.
fn finances(zoo: &Zoo, money: &Money) -> Result<Vec<u8>, String> {
    let (kept, status) = (&zoo.kept, &zoo.clocks.status);
    let b = &kept.finances;
    let short = || "the game block is short".to_string();
    let mut o = Out(b.get(..45).ok_or_else(short)?.to_vec(), zoo.locale);
    for (i, t) in status.timers.iter().enumerate() {
        o.0[4 + 4 * i..8 + 4 * i].copy_from_slice(&t.to_le_bytes());
    }
    o.0[17..21].copy_from_slice(&status.rating.to_le_bytes());
    o.0[33..37].copy_from_slice(&status.given.to_le_bytes());
    o.0[37..41].copy_from_slice(&money.month.to_le_bytes());
    o.0[41..45].copy_from_slice(&money.year.to_le_bytes());
    o.u32(CATEGORIES as u32);
    o.u32(YEARS as u32);
    let floats = money.monthly.iter().flatten();
    let floats = floats.chain(money.yearly.iter().flatten());
    for f in floats.chain(&money.total).chain([&status.price]) {
        o.u32(f.to_bits());
    }
    // The date of the last escape follows the price.
    o.bytes(&status.escape.to_le_bytes());
    // The calendar: year, month, day of week (Sunday is 0), day, hour, minute, second, millisecond.
    let d = Calendar::at(zoo.clocks.calendar).date();
    let fields = [
        d.year,
        d.month,
        (d.weekday + 1) % 7,
        d.day,
        d.hour,
        d.minute,
        d.second,
        d.millisecond,
    ];
    for n in fields {
        o.u16(n as u16);
    }
    o.u32(money.cash.to_bits());
    o.u32(zoo.clocks.play_time);
    Ok(o.0)
}

/// Whether the body of this class starts with the food counter.
fn has_food(class: &str) -> bool {
    matches!(
        class.as_bytes(),
        b"objects"
            | b"food"
            | b"paths"
            | b"fences"
            | b"tankwall"
            | b"filter"
            | b"rubble"
            | b"building"
    )
}

fn entity(o: &mut Out, v: u32, now: u64, (at, e): (usize, &Entity)) {
    o.string(&e.class);
    o.string(&e.type_name);
    o.string(&e.subtype);
    // A body the reader skipped (a transient entity, or one it could not decode) is written empty,
    // and so is one that cannot be made: one entity never costs the player the zoo.
    let body = e.common.as_ref().map(|c| body(v, o.1, now, e, c));
    let body = body.unwrap_or(Ok(Vec::new())).unwrap_or_else(|why| {
        crate::logln!("rustyzoo: warning: save: entity {at} is left out: {why}");
        Vec::new()
    });
    o.u32(body.len() as u32);
    o.bytes(&body);
}

/// Whether the class has a unit block (zoo format 6.14).
fn is_unit(class: &str) -> bool {
    matches!(
        class,
        "animals" | "guests" | "keeper" | "maint" | "tour" | "helicopter"
    )
}

/// The body in the form of version 106. An entity read from a file of version `v` has its class
/// fields converted; one made in play has them built from the model (`fresh`), as is an animal's.
fn body(v: u32, lang: u32, now: u64, e: &Entity, c: &Common) -> Result<Vec<u8>, String> {
    let (b, s) = (&c.raw.body, &c.raw.spans);
    // Below 70 the bytes are not those of 106 with fields missing: the model builds the body.
    let read = v >= 70 && !b.is_empty() && s.end <= b.len();
    // An animal and a staff member are written from their records, whether they were read or made
    // in play.
    let staff = matches!(&e.class[..], "keeper" | "maint" | "tour" | "helicopter");
    let (mut pre, mut post) = match read && e.class != "animals" && !staff {
        true => super::body::transcode(v, e.class.as_bytes(), b)?,
        false => fresh::parts(lang, e, c, now)?,
    };
    // A loaded building is written from its figures, which the world keeps live (zoo format 6.9).
    if let (true, "building", Some(b)) = (read, e.class.as_str(), &c.building) {
        post = fresh::building_post(b);
    }
    // The guest's fields come from the model, the rest of the record as read.
    if let (true, Some(g)) = (read && e.class == "guests", c.guest.as_deref()) {
        pre = fresh::guest(Some(pre), g)?;
    }
    // A flight's speed and accumulator come from the model.
    if let (true, "ambient", Some(f)) = (read, e.class.as_str(), c.flight) {
        pre = f.bytes().to_vec();
    }
    let mut o = Out(Vec::new(), lang);
    if has_food(&e.class) {
        let keeps = e.class == "food"
            || ["poo", "dinopoo"]
                .iter()
                .any(|n| e.subtype.eq_ignore_ascii_case(n));
        o.i32(if keeps { c.food } else { 0 });
    }
    o.bytes(&pre);
    // The fields the game changes while it runs are written from the model.
    match (&e.class[..], &c.fence, &c.filter) {
        // A piece of a file before version 55 has no figures and is a healthy one.
        ("fences" | "tankwall", f, _) => post = fresh::fence(&e.class, &f.unwrap_or(HEALTHY)),
        ("filter", _, Some(f)) => post = fresh::filter(f),
        _ => {}
    }
    let unit = c.unit.as_deref().cloned().unwrap_or_else(|| {
        fresh::unit_new((e.class == "guests").then_some(fresh::DEFAULT_NON_PATH_COST))
    });
    if is_unit(&e.class) {
        // A unit made in play is on the ground, a helicopter free (zoo format 6.14).
        let mode = match read {
            true => c.movement_mode,
            false if e.class == "helicopter" => 1,
            false => c.movement_mode.max(2),
        };
        unit::write(&mut o, MAX_VERSION, e.class == "guests", mode, &unit);
    }
    for n in [c.x, c.y, c.z] {
        o.i32(n);
    }
    o.u32(c.rotation);
    o.u32(c.id);
    o.string(&c.name);
    // The visible flag, the stamp, the flag after it and the behaviour set; a unit has its own set.
    o.u8(if read { b[s.stamp - 1] } else { 1 });
    o.u32(c.stamp.unwrap_or(0));
    o.u8(if read { b[s.stamp + 4] } else { 0 });
    match (read, is_unit(&e.class)) {
        (true, false) => o.bytes(&b[s.stamp + 5..s.colors]),
        (_, unit_set) => {
            let fixed = Behaviour::default();
            let set = if unit_set { &unit.behaviour } else { &fixed };
            unit::write_behaviour(&mut o, set);
        }
    }
    o.u32(c.colors.len() as u32);
    o.bytes(&c.colors);
    o.bytes(&post);
    Ok(o.0)
}
