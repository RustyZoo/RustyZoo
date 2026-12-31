//! What a missing mod left in a zoo (mods 28), Enhanced only: a record the load skips for want of
//! its type is kept, byte for byte, in the `KEEP` section behind the zoo, and put back in the list
//! at a load that finds its type again ([`Zoo::bring_back`]). Nothing here fails: a record that
//! cannot be used is left out and counted. The fences and tank walls that wait also keep the exhibit
//! records they need (`exhibit`) and the staff assignments to those exhibits, which the world gives
//! out when the pieces are back.

use std::collections::{HashMap, HashSet};

use super::{Back, Behaviour, Common, Entity, HABITAT_MIN, Reader, Zoo};
use crate::entity::Catalogue;
use crate::render::order::{Kind, Object, Scene};
use crate::render::shape_of;
use crate::world::Shape;

/// The classes of the records that are kept (mods 28.1 point 4). Guests, ambient creatures and
/// rubble are not: they come and go by themselves.
const CLASSES: [&[u8]; 12] = [
    b"animals",
    b"building",
    b"objects",
    b"food",
    b"paths",
    b"filter",
    b"fences",
    b"tankwall",
    b"keeper",
    b"maint",
    b"tour",
    b"helicopter",
];

/// The most bytes `KEEP` holds (mods 24.3 point 2).
pub(super) const BOUND: usize = 4 * 1024 * 1024;

/// The classes whose loss is only said in the log: visitors, birds and rubble (mods 28.7 point 2).
pub(super) fn quiet(class: &str) -> bool {
    ["guests", "ambient", "rubble"]
        .iter()
        .any(|q| class.eq_ignore_ascii_case(q))
}

/// One record a missing mod left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Left {
    /// The class, type and subtype as stored, in the code page of `locale`.
    pub names: [Vec<u8>; 3],
    /// The language of the file the record was skipped from.
    pub locale: u32,
    /// The id counter stored in that file: an entity with a greater id was made since.
    pub counter: u32,
    /// The id of the nearest record before it in that file's list, 0 for none.
    pub neighbour: u32,
    /// Its own id, from the body.
    pub id: u32,
    /// The body, in the layout of version 106.
    pub body: Vec<u8>,
}

/// What the zoo holds of the records missing mods left.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Keep {
    pub records: Vec<Left>,
    /// The exhibit records the pieces that wait need (mods 28.2), each as the locale of its file
    /// and a habitat record of version 106 with no show info, written in that locale.
    pub exhibits: Vec<Vec<u8>>,
    /// The assignments to exhibits that are open meanwhile (mods 28.2 point 4): the id of the staff
    /// member and a tile of the exhibit.
    pub parked: Vec<Parked>,
    /// The open areas of the file (mods 28.3 point 4), made anew at each save and forgotten once the
    /// load used them: the place of the exhibit record of each in the file and the tile inside its
    /// gate, (-1, -1) for none. A kept exhibit record has at most one, and room for it is taken with
    /// the record.
    pub open: Vec<Parked>,
    /// The bytes all of it takes in the section, which are bounded by [`BOUND`].
    pub(super) bytes: usize,
}

/// The id of a staff member and a tile of an exhibit he is assigned to; also the place of a record
/// and the tile of its gate ([`Keep::open`]).
pub(crate) type Parked = (u32, [i32; 2]);

/// The bytes of one of them in the section.
const PARKED: usize = 12;

/// The body of a record read with the layout of `class`, which must decode to exactly its size.
pub(super) fn decode(class: &[u8], body: &[u8], locale: u32) -> Option<Common> {
    let mut r = Reader::new(body, super::MAX_VERSION);
    r.lang = locale;
    match super::body::decode(&mut r, class) {
        Ok(Some(common)) if r.data.is_empty() && !body.is_empty() => Some(common),
        _ => None,
    }
}

impl Left {
    /// The bytes the record takes in the section.
    fn size(&self) -> usize {
        let names: usize = self.names.iter().map(|n| 4 + n.len()).sum();
        names + 16 + self.body.len()
    }

    /// The record `body` of the class, type and subtype `names`, if it can be kept: of a class
    /// that is kept and a body that decodes to exactly its size.
    pub(super) fn of(
        names: [&[u8]; 3],
        (locale, counter, neighbour): (u32, u32, u32),
        body: &[u8],
    ) -> Option<Left> {
        let class = names[0].to_ascii_lowercase();
        if !CLASSES.contains(&&class[..]) || names.iter().any(|n| n.len() >= 4096) {
            return None;
        }
        let id = decode(&class, body, locale)?.id;
        Some(Left {
            names: names.map(<[u8]>::to_vec),
            locale,
            counter,
            neighbour,
            id,
            body: body.to_vec(),
        })
    }

    /// The class of the record in the case the types use.
    pub(crate) fn class(&self) -> String {
        String::from_utf8_lossy(&self.names[0]).into_owned()
    }
}

impl Keep {
    /// Whether the section holds nothing.
    pub(crate) fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Adds `left` after the others, if the section has room for it. Whether it was added.
    pub(super) fn push(&mut self, left: Left) -> bool {
        let bytes = self.bytes.saturating_add(left.size());
        if !fits(bytes) {
            return false;
        }
        self.bytes = bytes;
        self.records.push(left);
        true
    }

    /// Whether a fence or a tank wall waits: the exhibit records stay as long as one does
    /// (mods 28.2 point 3).
    pub(crate) fn has_pieces(&self) -> bool {
        self.records.iter().any(|l| {
            matches!(
                &l.names[0].to_ascii_lowercase()[..],
                b"fences" | b"tankwall"
            )
        })
    }

    /// The content of the section: the records, each with its names, language, counter,
    /// neighbour and body, then, when there are exhibit records, those, the assignments and the open
    /// areas, each list after its count.
    pub(super) fn encode(&self) -> Vec<u8> {
        let mut out = (self.records.len() as u32).to_le_bytes().to_vec();
        for l in &self.records {
            for n in &l.names {
                out.extend((n.len() as u32).to_le_bytes());
                out.extend(n);
            }
            for n in [l.locale, l.counter, l.neighbour, l.body.len() as u32] {
                out.extend(n.to_le_bytes());
            }
            out.extend(&l.body);
        }
        // The exhibit records stay as long as a piece waits for them (mods 28.2 point 3); with
        // none, the section ends with the records.
        if self.has_pieces() && !self.exhibits.is_empty() {
            out.extend((self.exhibits.len() as u32).to_le_bytes());
            self.exhibits.iter().for_each(|e| out.extend(e));
            for list in [&self.parked, &self.open] {
                out.extend((list.len() as u32).to_le_bytes());
                for (n, [x, y]) in list {
                    [n.to_le_bytes(), x.to_le_bytes(), y.to_le_bytes()]
                        .iter()
                        .for_each(|n| out.extend(n));
                }
            }
        }
        out
    }

    /// The records of a section's content. A record that is not of a kept class, or whose body
    /// does not decode to exactly its size, is left out, and so are the ones after the bound;
    /// `None` when the content is not made of records to its end. The second value tells how many
    /// were left out. The part from the exhibit records on is optional.
    pub(super) fn decode(mut data: &[u8]) -> Option<(Keep, usize)> {
        let data = &mut data;
        let u32_of = |data: &mut &[u8]| -> Option<u32> {
            let (head, tail) = data.split_at_checked(4)?;
            *data = tail;
            Some(u32::from_le_bytes(head.try_into().ok()?))
        };
        let bytes_of = |data: &mut &[u8]| -> Option<Vec<u8>> {
            let len = u32_of(data)? as usize;
            let (head, tail) = data.split_at_checked(len).filter(|_| len < 4096)?;
            *data = tail;
            Some(head.to_vec())
        };
        let mut keep = Keep::default();
        let mut left_out = 0;
        // Every record has at least 28 bytes, so the count is checked against what is left.
        let count = u32_of(data)? as usize;
        if count > data.len() / 28 {
            return None;
        }
        for _ in 0..count {
            let names = [bytes_of(data)?, bytes_of(data)?, bytes_of(data)?];
            let (locale, counter, neighbour) = (u32_of(data)?, u32_of(data)?, u32_of(data)?);
            let size = u32_of(data)? as usize;
            let (body, tail) = data.split_at_checked(size)?;
            *data = tail;
            let here = [&names[0][..], &names[1], &names[2]];
            let fits =
                Left::of(here, (locale, counter, neighbour), body).is_some_and(|l| keep.push(l));
            left_out += usize::from(!fits);
        }
        if !data.is_empty() {
            let count = u32_of(data)? as usize;
            if count > data.len() / (HABITAT_MIN + 4) {
                return None;
            }
            for _ in 0..count {
                let (record, tail) = data.split_at(exhibit::length(data)?);
                *data = tail;
                left_out += usize::from(!keep.push_exhibit(record));
            }
            let list_of = |data: &mut &[u8]| -> Option<Vec<Parked>> {
                let count = u32_of(data)? as usize;
                let mut one =
                    || Some((u32_of(data)?, [u32_of(data)? as i32, u32_of(data)? as i32]));
                (0..count).map(|_| one()).collect()
            };
            for one in list_of(data)? {
                left_out += usize::from(!keep.push_parked(one));
            }
            keep.open = list_of(data)?;
        }
        if !keep.has_pieces() {
            keep.take_exhibits();
            keep.take_parked();
            keep.open.clear();
        }
        data.is_empty().then_some((keep, left_out))
    }

    /// Adds an exhibit record, if the section has room for it. Whether it was added.
    pub(crate) fn push_exhibit(&mut self, record: &[u8]) -> bool {
        let bytes = self.bytes.saturating_add(record.len() + PARKED);
        if !fits(bytes) {
            return false;
        }
        self.bytes = bytes;
        self.exhibits.push(record.to_vec());
        true
    }

    /// Adds an assignment after the others, if the section has room for it. Whether it was added.
    pub(crate) fn push_parked(&mut self, parked: Parked) -> bool {
        let bytes = self.bytes.saturating_add(PARKED);
        if !fits(bytes) {
            return false;
        }
        self.bytes = bytes;
        self.parked.push(parked);
        true
    }

    /// Takes the assignments out.
    pub(crate) fn take_parked(&mut self) -> Vec<Parked> {
        self.bytes -= PARKED * self.parked.len();
        std::mem::take(&mut self.parked)
    }

    /// Drops the assignments of the staff member `id` (mods 28.2 point 7.1).
    pub(crate) fn drop_parked(&mut self, id: u32) {
        for parked in self.take_parked().into_iter().filter(|p| p.0 != id) {
            self.push_parked(parked);
        }
    }

    /// Takes the exhibit records out.
    pub(crate) fn take_exhibits(&mut self) -> Vec<Vec<u8>> {
        let out = std::mem::take(&mut self.exhibits);
        self.bytes -= out.iter().map(|e| e.len() + PARKED).sum::<usize>();
        out
    }
}

/// Whether a section with `bytes` of content is within the bound, with its four counts.
fn fits(bytes: usize) -> bool {
    bytes.saturating_add(16) <= BOUND
}

/// Whether the game itself put this down where it lies: litter, dung or food (mods 28.4 point 3). It
/// gives way to a record that comes back, whose place it cannot hold.
fn pile(entity: &Entity) -> bool {
    let names = [&entity.class, &entity.type_name, &entity.subtype].map(String::as_str);
    matches!(
        names,
        ["food", ..] | ["objects", "other", "trash" | "poo" | "dinopoo"]
    )
}

/// What a record that comes back takes on the map. A crate that waits holds the quadrants of its
/// box, so it is an object like any other here (mods 32, C-O3); the other units share tiles.
fn object(entity: &Entity, shape: &Shape) -> Option<Object> {
    let obj = crate::world::scene_object(entity, &Some(*shape))?;
    let boxed = (entity.class == "animals").then_some(()).and_then(|()| {
        let c = entity.common.as_ref()?;
        let crated = c.animal.as_ref()?.crated && c.unit.as_ref()?.b11 != 0;
        crated.then_some(shape.forms?[1])
    });
    Some(match boxed {
        Some(footprint) => Object {
            kind: Kind::Fixed,
            footprint,
            ..obj
        },
        None => obj,
    })
}

/// What the records that come back are tested against: the map of the zoo as it stands without its
/// piles, and the id of each object on it, 0 for one that came back (mods 28.4 point 3). A crate of
/// the zoo holds nothing here, as any unit: the world puts it beside what comes back.
struct Standing {
    scene: Scene,
    ids: Vec<u32>,
    /// The last record that took each quadrant, by its place among those that came back.
    taken: Vec<[Option<usize>; 4]>,
}

impl Standing {
    fn of(zoo: &Zoo, cat: &Catalogue) -> Standing {
        let built = zoo.entities.iter().filter(|e| !pile(e)).filter_map(|e| {
            let id = e.common.as_ref().map_or(0, |c| c.id);
            Some((crate::world::scene_object(e, &shape_of(cat, e))?, id))
        });
        let (objects, ids) = built.unzip();
        let (width, height) = (zoo.width as usize, zoo.height as usize);
        Standing {
            scene: Scene::new(width, height, 0, &zoo.tiles, objects),
            ids,
            taken: vec![[None; 4]; zoo.tiles.len()],
        }
    }

    /// Whether the object `o` was made after the record was skipped.
    fn since(&self, o: Option<usize>, counter: u32) -> bool {
        o.is_some_and(|o| self.ids[o] > counter)
    }

    /// Takes the place of `entity`, the `n`th to come back, if what was built since does not hold
    /// it: a fence or tank wall needs its edge slot, a path its tile, any other object the quadrants
    /// of its footprint on the map, and a path made since never lies under an object, nor an object
    /// since on a path. Units share tiles and are never refused, and piles hold nothing. Whether it
    /// was taken.
    fn take(&mut self, entity: &Entity, shape: &Shape, counter: u32, n: usize) -> bool {
        let Some(obj) = object(entity, shape) else {
            return false;
        };
        let scene = &self.scene;
        let tile = scene.tile_at(obj.x, obj.y);
        let free = match (obj.kind, tile) {
            (Kind::Path, Some(t)) => {
                scene.path_of(t).is_none()
                    && (0..4).all(|q| !self.since(scene.quadrant_object(t, q), counter))
            }
            (Kind::Edge | Kind::Wall, Some(t)) => {
                obj.facing.is_multiple_of(2) && scene.edge_object(t, obj.facing as usize).is_none()
            }
            (Kind::Fixed, _) => scene.room_for(&obj).is_some_and(|under| {
                under
                    .iter()
                    .all(|&t| !self.since(scene.path_of(t), counter))
            }),
            (Kind::Path | Kind::Edge | Kind::Wall, None) => false,
            _ => true,
        };
        if free && obj.kind == Kind::Fixed {
            for (t, q) in scene.quadrants_under(obj) {
                self.taken[t][q] = Some(n);
            }
        }
        // A pile that comes back gives way to a later record in its turn.
        if free && !pile(entity) {
            self.scene.push(obj);
            self.ids.push(0);
        }
        free
    }

    /// Whether `entity` is a pile on a quadrant that a record later than `after` took, `None` for a
    /// pile that was in the zoo.
    fn gives_way(&self, cat: &Catalogue, entity: &Entity, after: Option<usize>) -> bool {
        let object = || object(entity, &shape_of(cat, entity)?);
        pile(entity)
            && object().is_some_and(|obj| {
                let mut under = self.scene.quadrants_under(obj);
                under.any(|(t, q)| self.taken[t][q] > after)
            })
    }
}

/// The list of entities with room to put records in it, in constant time: a circular list over
/// the positions of the entities, with one more node at the end that stands for both ends.
struct Chain {
    next: Vec<usize>,
    prev: Vec<usize>,
}

impl Chain {
    fn new(len: usize) -> Chain {
        Chain {
            next: (0..=len).map(|i| (i + 1) % (len + 1)).collect(),
            prev: (0..=len).map(|i| (i + len) % (len + 1)).collect(),
        }
    }

    /// A new node right after `at`; its number.
    fn after(&mut self, at: usize) -> usize {
        let (node, after) = (self.next.len(), self.next[at]);
        self.next.push(after);
        self.prev.push(at);
        self.next[at] = node;
        self.prev[after] = node;
        node
    }
}

/// Where a record goes: right after a node, or right before one.
enum Anchor {
    After(usize),
    Before(usize),
}

/// Makes the record ready to stand in the zoo again: what the rest of the zoo went on without
/// (mods 28.4 point 7). A unit comes back as after a goal reset: whatever names another thing (a
/// claim, a prey, a predator, a show, a trick, a seat in a building) or a step under way (a goal,
/// a path, a walk, a bite) takes the value of a unit at rest; what belongs to the unit itself
/// (needs, age, health, name, pregnancy, statistics, the escaped flag the escape check decides
/// again) stays.
pub(crate) fn put_right(entity: &mut Entity) {
    let Some(c) = entity.common.as_mut() else {
        return;
    };
    if let Some(b) = c.building.as_mut() {
        b.users.clear();
        b.users_now = 0;
    }
    if let Some(a) = c.animal.as_mut() {
        (a.claim, a.prey, a.escape) = (0, 0, None);
        (a.playing, a.caught_prey, a.tranq, a.rampage_target) = (false, false, false, false);
        (a.drinking, a.thirsty, a.eating, a.sleeping) = (false, false, false, false);
    }
    if let Some(s) = c.staff.as_mut() {
        (s.captured, s.leg) = (0, false);
        s.members.clear();
    }
    // A unit stands where it was and chooses again.
    if let Some(u) = c.unit.as_mut() {
        let new = super::fresh::unit_new(None);
        (u.b1, u.w1, u.b2) = (0, 0, 0);
        (u.p1, u.w2, u.w3, u.p2) = (new.p1, 0, 0, [0; 3]);
        (u.slot, u.need, u.flags, u.b5, u.b6) = (new.slot, new.need, new.flags, 0, 0);
        (u.b7, u.b8, u.w5, u.b9, u.w9) = (0, 0, 0, 0, 0);
        u.target = new.target;
        u.records.clear();
        u.p3 = new.p3;
        u.pending.clear();
        u.pending_flag = new.pending_flag;
        u.behaviour = Behaviour::default();
        u.building = new.building;
        (u.move_kind, u.move_data) = (new.move_kind, Vec::new());
        u.text.clear();
    }
}

/// The animals that one of the people `ids` had claimed to catch them are free again: he does it no
/// more, since he came back or was put at rest.
pub(crate) fn unclaim(entities: &mut [Entity], ids: &HashSet<u32>) {
    let animals = entities
        .iter_mut()
        .filter_map(|e| e.common.as_mut()?.animal.as_mut());
    for a in animals.filter(|a| ids.contains(&a.claim)) {
        a.claim = 0;
    }
}

/// The lines a load says of what it lost, so that a hostile file cannot write a line for each
/// record: the first few, then one count at the end.
struct Said<'a> {
    sink: &'a mut dyn FnMut(String),
    lost: u32,
}

impl Said<'_> {
    const LINES: u32 = 3;

    fn lose(&mut self, line: &str) {
        self.lost += 1;
        if self.lost <= Self::LINES {
            (self.sink)(format!("rustyzoo: {line}"));
        }
    }

    fn end(self) {
        if self.lost > Self::LINES {
            (self.sink)(format!(
                "rustyzoo: warning: {} kept records are lost in all",
                self.lost
            ));
        }
    }
}

impl Zoo {
    /// What the load does with the records missing mods left (mods 28.4). Enhanced puts back the
    /// records whose type is there again and keeps the others; Original brings nothing back and
    /// counts the records of the file as missing things (28.6).
    pub(crate) fn bring_back(&mut self, cat: &Catalogue, enhanced: bool) {
        self.bring_back_say(cat, enhanced, &mut |line| crate::logln!("{line}"));
    }

    /// [`Zoo::bring_back`], with the log lines going to `sink`.
    fn bring_back_say(&mut self, cat: &Catalogue, enhanced: bool, sink: &mut dyn FnMut(String)) {
        let mut keep = std::mem::take(&mut self.carried.keep);
        let (exhibits, parked) = (keep.take_exhibits(), keep.take_parked());
        let open = std::mem::take(&mut keep.open);
        let fresh = std::mem::take(&mut self.missing.kept) as usize;
        self.carried.back = Back::default();
        self.carried.came.clear();
        (self.carried.opened, self.carried.gave_way) = (0, 0);
        if !enhanced {
            self.carried.lost = false;
            let own = keep.records.len().saturating_sub(fresh);
            for l in keep.records.iter().take(own) {
                let name = |n: &[u8]| crate::strings::decode(l.locale, n);
                self.missing
                    .add(&l.class(), &name(&l.names[1]), &name(&l.names[2]));
            }
            return;
        }
        self.missing.kept = fresh as u32;
        let (mut waiting, mut back) = (Vec::new(), Vec::new());
        let mut said = Said { sink, lost: 0 };
        let mut standing: Option<Standing> = None;
        for left in keep.records {
            let Some(ty) = cat.find(&left.class(), &left.names[1], &left.names[2]) else {
                waiting.push(left);
                continue;
            };
            let name = |n: &[u8]| crate::strings::decode(self.locale, n);
            let Some(common) = decode(ty.class.as_bytes(), &left.body, left.locale) else {
                said.lose("warning: a kept record no longer fits its type");
                continue;
            };
            let entity = Entity {
                class: ty.class.to_string(),
                type_name: name(&left.names[1]),
                subtype: name(&left.names[2]),
                body_size: Some(left.body.len() as u32),
                common: Some(common),
            };
            let standing = standing.get_or_insert_with(|| Standing::of(self, cat));
            let fits = shape_of(cat, &entity)
                .is_none_or(|shape| standing.take(&entity, &shape, left.counter, back.len()));
            if fits {
                back.push((left, entity));
            } else {
                said.lose("a kept record found its place taken and is lost");
            }
        }
        // The piles on the places taken go, each whole, as if the file did not have them.
        if let Some(standing) = &standing {
            let before = self.entities.len() + back.len();
            self.entities.retain(|e| !standing.gives_way(cat, e, None));
            let mut n = 0..;
            back.retain(|(_, e)| !standing.gives_way(cat, e, n.next()));
            self.carried.gave_way = (before - self.entities.len() - back.len()) as u32;
        }
        self.carried.back = Back {
            back: back.len() as u32,
            no_room: said.lost,
        };
        said.end();
        self.place(back, &waiting);
        self.carried.keep = Keep::default();
        for left in waiting {
            self.carried.keep.push(left);
        }
        // The world gives them out, and drops what is left when no piece waits any more.
        for record in exhibits {
            self.carried.keep.push_exhibit(&record);
        }
        for parked in parked {
            self.carried.keep.push_parked(parked);
        }
        self.carried.keep.open = open;
    }

    /// Puts the records that came back in the list (mods 28.4 points 4 to 7), `waiting` being the
    /// ones that stay kept.
    fn place(&mut self, back: Vec<(Left, Entity)>, waiting: &[Left]) {
        if back.is_empty() {
            return;
        }
        let n = self.entities.len();
        let mut chain = Chain::new(n);
        let mut node_of: HashMap<u32, usize> = HashMap::new();
        let mut used: HashSet<u32> = HashSet::new();
        let mut highest = Vec::with_capacity(n);
        let mut top = 0;
        for (i, c) in self.entities.iter().enumerate() {
            let id = c.common.as_ref().map_or(0, |c| c.id);
            node_of.entry(id).or_insert(i);
            used.insert(id);
            top = top.max(id);
            highest.push(top);
        }
        // A neighbour that still waits for its mod is passed over for the one before it; the walks
        // are remembered, so a chain of them costs once however many records end on it.
        let mut before: HashMap<u32, u32> = HashMap::new();
        for l in waiting {
            before.entry(l.id).or_insert(l.neighbour);
        }
        let mut ends: HashMap<u32, Option<u32>> = HashMap::new();
        let mut free = self.id_counter;
        let mut news: Vec<Entity> = Vec::with_capacity(back.len());
        let mut came = Vec::with_capacity(back.len());
        for (left, mut entity) in back {
            let end = {
                let (mut cur, mut path) = (left.neighbour, Vec::new());
                let mut seen = HashSet::new();
                let end = loop {
                    if let Some(&end) = ends.get(&cur) {
                        break end;
                    }
                    let Some(&next) = before.get(&cur) else {
                        break Some(cur);
                    };
                    if !seen.insert(cur) {
                        break None;
                    }
                    #[cfg(test)]
                    tests::STEPS.set(tests::STEPS.get() + 1);
                    path.push(cur);
                    cur = next;
                };
                path.into_iter().for_each(|p| {
                    ends.insert(p, end);
                });
                end
            };
            let after = end.map(|id| match id {
                0 => Some(n),
                id => node_of.get(&id).copied(),
            });
            let anchor = match after.flatten() {
                Some(node) => Anchor::After(node),
                // Gone: before the first entity with a greater id, else at the end.
                None => Anchor::Before(highest.partition_point(|&m| m <= left.id)),
            };
            let node = match anchor {
                Anchor::After(at) => chain.after(at),
                Anchor::Before(at) => chain.after(chain.prev[at]),
            };
            // Its own id, unless the zoo has it already: then the next one of the counter.
            self.id_counter = self.id_counter.saturating_add(1);
            if let Some(c) = entity.common.as_mut() {
                if used.contains(&c.id) {
                    free = free.max(self.id_counter);
                    while used.contains(&free) {
                        free = free.wrapping_add(1);
                    }
                    c.id = free;
                }
                used.insert(c.id);
                came.push(c.id);
                node_of.entry(c.id).or_insert(node);
                // A name in another language is made again by the load, like any entity's.
                if left.locale != self.locale {
                    c.name.clear();
                }
            }
            put_right(&mut entity);
            news.push(entity);
        }
        let mut old: Vec<Option<Entity>> = std::mem::take(&mut self.entities)
            .into_iter()
            .map(Some)
            .collect();
        let mut news: Vec<Option<Entity>> = news.into_iter().map(Some).collect();
        let mut i = chain.next[n];
        while i != n {
            let entity = match i < n {
                true => old[i].take(),
                false => news[i - n - 1].take(),
            };
            self.entities.extend(entity);
            i = chain.next[i];
        }
        unclaim(&mut self.entities, &came.iter().copied().collect());
        self.carried.came = came;
    }
}

pub(crate) mod exhibit;
#[cfg(test)]
pub(crate) mod fence_tests;
#[cfg(test)]
mod litter_tests;
#[cfg(test)]
mod staff_tests;
#[cfg(test)]
mod tests;
