use super::*;

struct R(u64);
impl R {
    fn n(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
}

const F: [[Piece; 2]; 5] = [
    [RAIL, GATE],
    [ZRAIL, ("fences", "zrail", "g")],
    [("fences", "vrail", "f"), ("fences", "vrail", "g")],
    [("fences", "xrail", "f"), ("fences", "xrail", "g")],
    [("fences", "wrail", "f"), ("fences", "wrail", "g")],
];

/// Sides: 12 segments, each of one mod (0 none): wall12 wall23, north1 north2 north3, gate1..3, free.
fn zoo_of(seg: &[usize; 9], people: &[Person]) -> Vec<u8> {
    let mut id = 100;
    let mut all = Vec::new();
    for (n, x0) in [1, 4, 7].into_iter().enumerate() {
        all.extend(ring(&mut id, (x0, 1, x0 + 2, 3), |(x, _), d| {
            match (n, x - x0, d) {
                (0 | 1, _, 2) => Some(F[seg[n]][0]),
                (1 | 2, _, 6) => None,
                (_, _, 0) => Some(F[seg[2 + n]][0]),
                (_, 1, 4) => Some(F[seg[5 + n]][1]),
                _ => Some(RAIL),
            }
        }));
    }
    all.extend(ring(&mut id, (1, 5, 3, 7), |t, d| {
        Some(if (t, d) == ((2, 7), 4) {
            GATE
        } else if d == 0 {
            F[seg[8]][0]
        } else {
            RAIL
        })
    }));
    let base = file(PLAIN, people);
    let mut zoo = Zoo::parse(&bytes_of(&all)).unwrap();
    let from = Zoo::parse_in(&base, &types("ZVXW")).unwrap();
    zoo.habitat_tiles = from.habitat_tiles.clone();
    zoo.habitat_gates = from.habitat_gates.clone();
    zoo.habitat_info = from.habitat_info.clone();
    zoo.habitat_tiles.truncate(4);
    zoo.habitat_gates.truncate(4);
    zoo.habitat_info.truncate(4);
    zoo.tanks.clear();
    let ids: Vec<u32> = people.iter().map(|p| p.0).collect();
    zoo.entities.extend(
        from.entities
            .iter()
            .filter(|e| ids.contains(&e.common.as_ref().unwrap().id))
            .cloned(),
    );
    zoo.write(&Money::default()).unwrap()
}

fn lists(live: &World, ids: &[u32]) -> Vec<Vec<String>> {
    ids.iter()
        .map(|&i| {
            let mut l = list(live, i);
            l.sort();
            l
        })
        .collect()
}

fn people() -> Vec<Person> {
    let k = |id, t: Vec<[i32; 2]>| (id, KEEPER, (12, 9), t);
    vec![
        k(40, vec![ONE]),
        k(41, vec![TWO]),
        k(42, vec![THREE]),
        k(43, vec![FREE]),
        k(44, vec![ONE, THREE]),
        k(45, vec![TWO, FREE]),
        k(46, vec![]),
    ]
}

fn run(
    seg: &[usize; 9],
    steps: &[String],
    say: bool,
) -> (Vec<Vec<String>>, Vec<Vec<String>>, bool, bool) {
    let ids = [40, 41, 42, 43, 44, 45, 46];
    let mut bytes = zoo_of(seg, &people());
    let full = play(&bytes, "ZVXW");
    let want = lists(&full, &ids);
    let names = exhibits(&full);
    assert_eq!(want[4].len(), 2);
    for m in steps {
        let live = play(&bytes, m);
        if say {
            println!(
                "  {m:?}: {:?} parked {:?} kept {}",
                lists(&live, &ids),
                parked(&live),
                live.zoo.carried.keep.exhibits.len()
            );
        }
        let mut p = parked(&live).to_vec();
        let n = p.len();
        p.sort();
        p.dedup();
        assert_eq!(n, p.len(), "double {seg:?} {steps:?}");
        bytes = saved(&live, m);
    }
    let back = play(&bytes, "ZVXW");
    if say {
        println!("  back {:?}", lists(&back, &ids));
    }
    assert!(
        back.zoo.carried.keep == Keep::default(),
        "left {seg:?} {steps:?}"
    );
    (want, lists(&back, &ids), names == exhibits(&back), true)
}

#[test]
fn rev_fuzz() {
    let mut r = R(0x1234_5678_9abc_def1);
    let n: usize = std::env::var("REV_N")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2000);
    let (mut bad, mut by, mut names) = (
        0,
        std::collections::BTreeMap::<usize, (usize, usize)>::new(),
        0,
    );
    let mut shown = 0;
    for _ in 0..n {
        let mods = 1 + r.n(4);
        let seg: [usize; 9] = std::array::from_fn(|_| {
            if r.n(5) < 3 {
                0
            } else {
                1 + r.n(mods) as usize
            }
        });
        let k = 1 + r.n(4) as usize;
        let steps: Vec<String> = (0..k)
            .map(|_| {
                "ZVXW"[..mods as usize]
                    .chars()
                    .filter(|_| r.n(2) == 0)
                    .collect()
            })
            .collect();
        let (want, got, same, _) = run(&seg, &steps, false);
        let e = by.entry(k).or_default();
        e.0 += 1;
        names += usize::from(!same);
        if want != got {
            bad += 1;
            e.1 += 1;
            if k <= 3 && shown < 12 {
                shown += 1;
                println!("BAD {seg:?} {steps:?}");
                run(&seg, &steps, true);
                println!("  want {want:?}");
            }
        }
    }
    println!("runs {n} bad {bad} by steps {by:?} exhibit records differ {names}");
}

fn gateless() -> Make {
    Make {
        gate: false,
        ..PLAIN
    }
}

#[test]
fn rev_claim() {
    let people = [(40, KEEPER, (3, 3), vec![])];
    let off = play(&file(gateless(), &people), "");
    let mut zoo = open(&saved(&off, ""), &types("Y"));
    for e in &mut zoo.entities {
        let c = e.common.as_mut().unwrap();
        if c.id == 301 {
            let a = c.animal.as_mut().unwrap();
            a.claim = 40;
            a.escaped = true;
        }
        if c.id == 40 {
            c.staff.as_mut().unwrap().captured = 301;
        }
    }
    let live = play_zoo(zoo, "Y");
    let Part::Animal(a) = &live.units.get(301).unwrap().part else {
        panic!()
    };
    let Part::Staff(s) = &live.units.get(40).unwrap().part else {
        panic!()
    };
    println!(
        "moved to {:?}; keeper captured {}, animal claim {} escaped {}",
        at(&live, 40),
        s.captured,
        a.claim,
        a.escaped
    );
    assert!(a.claim == 0 || s.captured == 301, "claimed for ever");
}

#[test]
fn rev_bad_tile() {
    // a building stands on the nearest tile (2,0) of the guest and worker
    let people = [
        (50, MAN, (2, 1), vec![]),
        (40, KEEPER, (2, 1), vec![]),
        (45, ("maint", "worker"), (2, 1), vec![]),
        (46, ("tour", "guide"), (2, 1), vec![]),
    ];
    let mk = |m: &str| {
        let mut c = types(m);
        c.push(kind("maint", "worker", "m", ""));
        {
            let mut h = kind("building", "hut", "b", "");
            h.footprint = [2, 2, 1];
            c.push(h);
        }
        c
    };
    let mut z = Zoo::parse_in(&file(gateless(), &people), &mk("ZY")).unwrap();
    let mut hut = crate::unit::testing::entity("building", "hut", 60, (2 * 64 + 32, 32), 0);
    hut.subtype = "b".into();
    hut.common.as_mut().unwrap().building = Some(fresh::building_new(1.0, 0));
    z.entities.push(hut);
    let bytes = z.write(&Money::default()).unwrap();
    let off = world(open(&bytes, &mk("")), &mk(""));
    let bytes = save(&off, &mk(""));
    let mut live = world(open(&bytes, &mk("Y")), &mk("Y"));
    println!(
        "quadrants on (2,0): {:?}",
        (0..4)
            .map(|q| live.quadrant(live.tile_index(2, 0).unwrap(), q))
            .collect::<Vec<_>>()
    );
    let t = live.tile_index(2, 0).unwrap();
    let f = live.tile_index(2, 1).unwrap();
    for k in [
        crate::path::Kind::Guest,
        crate::path::Kind::Keeper,
        crate::path::Kind::Worker,
        crate::path::Kind::Guide,
    ] {
        let m = crate::path::Mover::new(k, Some(f));
        println!(
            "{k:?} terrain {} step from (1,0) {}",
            crate::path::terrain(&live, &m, t, None),
            crate::path::step(&live, &m, live.tile_index(1, 0).unwrap(), t, 2, None)
        );
    }
    live.let_people_out(&mk("Y"));
    println!(
        "guest {:?} keeper {:?} worker {:?} guide {:?}",
        at(&live, 50),
        at(&live, 40),
        at(&live, 45),
        at(&live, 46)
    );
}

#[test]
fn rev_time_people() {
    use crate::zoo::Tile;
    use std::time::Instant;
    let w: i32 = std::env::var("REV_W")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    for gated in [false, true] {
        let mut id = 100;
        let mut all = ring(&mut id, (1, 1, w - 3, w - 3), |t, d| {
            Some(if gated && t == (5, w - 3) && d == 4 {
                GATE
            } else if t == (1, 1) || !gated {
                YRAIL
            } else {
                RAIL
            })
        });
        all.push((
            "keeper",
            "zookeeper",
            "m",
            unit_at(crate::zoo::tests::keeper_body(106), (0, 0)),
        ));
        let mut zoo =
            Zoo::parse(&crate::zoo::tests::file(106, w as u32, w as u32, &[], &all)).unwrap();
        zoo.tiles.iter_mut().for_each(|t| {
            *t = Tile {
                elevation: 0,
                shape: 0,
                terrain: 0,
                edges: 0,
            }
        });
        zoo.entrance = (0, 0);
        if gated {
            let (info, (tile, gate)) = record(1, (1, 1), ((5, w - 3), 4), "Big");
            zoo.habitat_tiles.push(tile);
            zoo.habitat_gates.push(gate);
            zoo.habitat_info.push(info);
        }
        let k = zoo.entities.pop().unwrap();
        for x in 1..=w - 3 {
            for y in 1..=w - 3 {
                let mut e = k.clone();
                e.class = "guests".into();
                e.type_name = "man".into();
                let c = e.common.as_mut().unwrap();
                id += 1;
                (c.id, c.x, c.y) = (id, 64 * x + 32, 64 * y + 32);
                c.staff = None;
                (c.raw, c.unit) = Default::default();
                c.guest = Some(Box::new(fresh::guest_new(50, 0)));
                zoo.entities.push(e);
            }
        }
        if let Some(g) = zoo.entities.iter().position(|e| e.subtype == "g") {
            let g = zoo.entities.remove(g);
            zoo.entities.push(g);
        }
        let bytes = zoo.write(&Money::default()).unwrap();
        let off = world(open(&bytes, &types("")), &types(""));
        let bytes = save(&off, &types(""));
        for m in ["", "Y"] {
            let cat = types(m);
            let t = Instant::now();
            let mut live = world(open(&bytes, &cat), &cat);
            let built = t.elapsed();
            let t = Instant::now();
            live.let_people_out(&cat);
            let out = t.elapsed();
            let mut sim = Sim::new(b"");
            sim.set_seed(1);
            sim.start_game(live.zoo.tiles.len(), Clocks::default());
            live.zoo.carried.came.clear();
            let t = Instant::now();
            sim.load(&mut live, &cat);
            println!(
                "w {w} gated {gated} file {} MB mods {m:?}: build {built:?} let_out {out:?} rest of load {:?}",
                bytes.len() >> 20,
                t.elapsed()
            );
        }
    }
}

#[test]
fn rev_time_park() {
    use std::time::Instant;
    let mut off = play(
        &file(
            SHARED,
            &[
                (40, KEEPER, (12, 9), vec![]),
                (41, KEEPER, (12, 9), vec![ONE]),
            ],
        ),
        "",
    );
    let one = off.zoo.carried.keep.exhibits[0].clone();
    let keep = &mut off.zoo.carried.keep;
    for _ in 0..(2 << 20) / one.len() {
        keep.push_exhibit(&one);
    }
    let mut k = 0u32;
    while keep.push_parked((41, [k as i32, 0])) {
        k += 1;
    }
    keep.take_parked().into_iter().skip(5).for_each(|p| {
        off.zoo.carried.keep.push_parked(p);
    });
    println!(
        "exhibits {} parked {}",
        off.zoo.carried.keep.exhibits.len(),
        off.zoo.carried.keep.parked.len()
    );
    let t = Instant::now();
    give(&mut off, 40, ONE, "");
    println!("assign click {:?}", t.elapsed());
    let t = Instant::now();
    unassign(&mut off, 40, None);
    println!("remove click {:?}", t.elapsed());
    let t = Instant::now();
    let b = saved(&off, "");
    println!("save {:?}", t.elapsed());
    let t = Instant::now();
    let _ = play(&b, "Z");
    println!("load {:?}", t.elapsed());
}

/// Pen Free (1..3, 5..7) and a tank (4..6, 5..7) that share a tank wall of Z, the tank with a gate.
#[test]
fn rev_tank() {
    let k = |id, t: Vec<[i32; 2]>| (id, KEEPER, (12, 9), t);
    let d = |id, t: Vec<[i32; 2]>| (id, ("keeper", "diver"), (12, 9), t);
    let tank: [i32; 2] = [5, 7];
    let people = [
        k(40, vec![FREE]),
        d(41, vec![tank]),
        d(42, vec![tank, ONE]),
        d(43, vec![]),
    ];
    for shared in [true, false] {
        for mods in ["", "V"] {
            let mut id = 100;
            let seg = [0usize; 9];
            let _ = seg;
            let mut all = Vec::new();
            all.extend(ring(&mut id, (1, 1, 3, 3), |t, d| {
                Some(if (t, d) == ((2, 3), 4) { GATE } else { RAIL })
            }));
            all.extend(ring(&mut id, (1, 5, 3, 7), |t, d| match (t, d) {
                ((2, 7), 4) => Some(GATE),
                (_, 2) => None,
                _ => Some(RAIL),
            }));
            all.extend(ring(&mut id, (4, 5, 6, 7), |t, d| match (t, d) {
                ((5, 7), 4) => Some(("tankwall", "ztank", "g")),
                (_, 6) => Some(ZTANK),
                (_, 0) if !shared => Some(ZTANK),
                _ => Some(("tankwall", "own", "f")),
            }));
            let own = |m: &str| {
                let mut c = types(m);
                for (n, s, on) in [("own", "f", true), ("ztank", "g", m.contains('Z'))] {
                    if on {
                        c.push(kind("tankwall", n, s, "[TankFence]\n"));
                    }
                }
                c
            };
            let from = Zoo::parse_in(&file(PLAIN, &people), &own("Z")).unwrap();
            let mut zoo = Zoo::parse(&bytes_of(&all)).unwrap();
            for r in 0..zoo.habitat_tiles.len() {
                let _ = r;
            }
            let recs = [
                record(1, (1, 1), ((2, 3), 4), "One"),
                record(4, (1, 5), ((2, 7), 4), "Free"),
                record(6, (4, 5), ((5, 7), 4), "Reef"),
            ];
            zoo.habitat_tiles = recs.iter().map(|p| p.1.0).collect();
            zoo.habitat_gates = recs.iter().map(|p| p.1.1).collect();
            zoo.habitat_info = recs.into_iter().map(|p| p.0).collect();
            zoo.tanks.iter_mut().for_each(|t| {
                t.tile = (4, 5);
                t.gate = (5, 7);
            });
            zoo.entities.extend(
                from.entities
                    .iter()
                    .filter(|e| (40..44).contains(&e.common.as_ref().unwrap().id))
                    .cloned(),
            );
            let go = |b: &[u8], m: &str| {
                let cat = own(m);
                let mut live = world(open(b, &cat), &cat);
                let mut sim = Sim::new(b"");
                sim.set_seed(1);
                sim.start_game(live.zoo.tiles.len(), Clocks::default());
                sim.load(&mut live, &cat);
                live
            };
            let show = |live: &World| -> Vec<Vec<&str>> {
                (40..44)
                    .map(|i| {
                        let Part::Staff(s) = &live.units.get(i).unwrap().part else {
                            panic!()
                        };
                        s.assigned
                            .iter()
                            .map(|&x| {
                                live.exhibits()
                                    .get(x)
                                    .map(|_| {
                                        if x == on(live, ONE) {
                                            "one"
                                        } else if x == on(live, FREE) && x == on(live, tank) {
                                            "both"
                                        } else if x == on(live, FREE) {
                                            "free"
                                        } else {
                                            "tank"
                                        }
                                    })
                                    .unwrap()
                            })
                            .collect::<std::collections::BTreeSet<_>>()
                            .into_iter()
                            .collect()
                    })
                    .collect()
            };
            let bytes = zoo.write(&Money::default()).unwrap();
            let full = go(&bytes, "Z");
            println!(
                "shared {shared} full {:?} tank {:?}",
                show(&full),
                full.tank_at(full.tile_index(5, 6).unwrap()).is_some()
            );
            let off = go(&save(&full, &own("Z")), mods);
            println!("   off {:?} parked {:?}", show(&off), parked(&off));
            let off = go(&save(&off, &own(mods)), mods);
            let back = go(&save(&off, &own(mods)), "Z");
            println!("   back {:?}", show(&back));
            assert_eq!(show(&full), show(&back));
            assert_eq!(exhibits(&full), exhibits(&back));
            assert!(back.zoo.carried.keep == Keep::default());
        }
    }
}

/// The named cases: the steps, then all the mods for two loads. Seg: walls 12 23, norths, gates, free.
#[test]
fn rev_min() {
    let ids = [40, 41, 42, 43, 44, 45, 46];
    let mut wrong = 0;
    for (name, seg, steps) in [
        (
            "A two mods leave one after the other",
            [1, 0, 3, 0, 0, 0, 0, 0, 0],
            vec!["X", ""],
        ),
        (
            "A control: both leave at once",
            [1, 0, 3, 0, 0, 0, 0, 0, 0],
            vec![""],
        ),
        (
            "B one mod back, another gone at one load",
            [1, 0, 3, 0, 0, 0, 0, 0, 0],
            vec!["Z", "X"],
        ),
        (
            "C as A, one of them back first",
            [1, 0, 3, 0, 0, 0, 0, 0, 0],
            vec!["X", "", "Z"],
        ),
        (
            "C2 as A, the other back first",
            [1, 0, 3, 0, 0, 0, 0, 0, 0],
            vec!["X", "", "X"],
        ),
    ] {
        let mut bytes = zoo_of(&seg, &people());
        let full = play(&bytes, "ZVXW");
        for m in steps {
            let l = play(&bytes, m);
            bytes = saved(&l, m);
        }
        let one = play(&bytes, "ZVXW");
        let two = play(&saved(&one, "ZVXW"), "ZVXW");
        let bare = |l: &World| exhibits(l).iter().filter(|e| e.1.is_none()).count();
        let bad = lists(&one, &ids) != lists(&full, &ids)
            || lists(&two, &ids) != lists(&full, &ids)
            || exhibits(&one) != exhibits(&full);
        wrong += usize::from(bad);
        println!(
            "MIN {name}: {}\nMIN   back {:?}\nMIN   next {:?}\nMIN   gateless {} names {:?}",
            if bad { "WRONG" } else { "ok" },
            lists(&one, &ids),
            lists(&two, &ids),
            bare(&one),
            exhibits(&one)
                .iter()
                .map(|e| e.0.clone())
                .collect::<Vec<_>>()
        );
    }
    assert_eq!(wrong, 0);
}
