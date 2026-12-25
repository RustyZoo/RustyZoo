use super::*;

fn proposal(number: u32, viewer: &str, name: &str) -> Proposal {
    Proposal {
        number,
        viewer: viewer.into(),
        by: format!("The_{viewer}"),
        name: name.into(),
    }
}

/// A round with these proposals, of the viewers `a`, `b` and so on, numbered from 1.
fn round(approval: bool, all: &[(&str, &str)]) -> Proposals {
    let mut proposals = Proposals::new(approval);
    proposals.open(true);
    for (number, (viewer, name)) in (1..).zip(all) {
        proposals.propose(proposal(number, viewer, name));
    }
    proposals
}

fn any(name: &str) -> Option<String> {
    Some(name.into())
}

/// The number and the state of each line for the feed since the last call.
fn told(proposals: &mut Proposals) -> Vec<String> {
    let lines = proposals.take_told();
    let line = |l: &str| {
        let line = crate::mcp::json::parse(l).unwrap();
        assert_eq!(line.get("intent").unwrap().as_str(), Some("propose"));
        let text = |key| line.get(key).and_then(|v| v.as_str()).unwrap_or("");
        let number = line.get("request").unwrap().as_f64().unwrap();
        format!(
            "{number} {} {} {}",
            text("name"),
            text("state"),
            text("why")
        )
    };
    lines.lines().map(|l| line(l).trim().into()).collect()
}

#[test]
fn a_viewer_has_one_proposal_and_each_viewer_the_same_chance() {
    let mut drawn = std::collections::BTreeMap::new();
    for _ in 0..600 {
        // One of them insists.
        let all = [("a", "Old"), ("b", "Leo"), ("a", "Mia"), ("c", "Leo")];
        let mut round = round(false, &all);
        for number in 10..20 {
            round.propose(proposal(number, "a", "Zoe"));
        }
        assert_eq!(round.rows.len(), 3);
        *drawn.entry(round.draw(any).unwrap()).or_insert(0) += 1;
    }
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    assert!((120..=280).contains(&drawn["Zoe"]), "{drawn:?}");
}

#[test]
fn a_refused_name_gives_its_place_to_another_for_a_while() {
    let fit = |name: &str| (name == "Leo").then(|| "Leo".to_string());
    for _ in 0..20 {
        let mut round = round(false, &[("a", "bad"), ("b", "Leo"), ("c", "bad")]);
        assert_eq!(round.draw(fit), Ok("Leo".into()));
        assert!(round.waits());
    }
    let mut none = round(false, &[("a", "bad"), ("b", "bad")]);
    assert_eq!(none.draw(fit), Err(true));
    assert_eq!(told(&mut none).len(), 2);
    assert!(!none.waits());
    assert_eq!(round(false, &[]).draw(any), Err(false));
    let tries = std::cell::Cell::new(0);
    let mut many = Proposals::default();
    many.open(true);
    for i in 0..1000 {
        many.propose(proposal(i, &i.to_string(), "bad"));
    }
    let refuse = |_: &str| {
        tries.set(tries.get() + 1);
        None
    };
    assert_eq!((many.draw(refuse), tries.get()), (Err(true), TRIES));
}

#[test]
fn a_rush_is_bounded_and_told_little_by_little() {
    let mut round = round(false, &[]);
    for i in 0..VIEWERS as u32 + 500 {
        round.propose(proposal(i, &i.to_string(), "Leo"));
    }
    assert_eq!(round.rows.len(), VIEWERS);
    // Who has a proposal can still change it.
    round.propose(proposal(7, "0", "Mia"));
    assert_eq!(round.rows["0"].proposal.name, "Mia");
    let first = told(&mut round);
    assert_eq!((first.len(), &*first[0]), (TOLD, "1 Leo waiting"));
    assert_eq!(told(&mut round).len(), TOLD);
}

#[test]
fn a_name_counts_only_while_a_round_runs() {
    let mut round = Proposals::default();
    round.propose(proposal(1, "a", "Leo"));
    round.open(true);
    assert_eq!(round.draw(any), Err(false));
    round.propose(proposal(2, "a", "Leo"));
    round.open(true);
    round.propose(proposal(3, "a", "Leo"));
    // A round that ends without a draw leaves nothing to the next.
    round.open(false);
    round.open(true);
    assert_eq!(round.draw(any), Err(false));
}

#[test]
fn with_approval_only_the_accepted_names_are_drawn() {
    let mut round = round(true, &[("a", "Leo"), ("b", "Mia"), ("c", "Zoe")]);
    assert_eq!(
        told(&mut round),
        ["1 Leo approval", "2 Mia approval", "3 Zoe approval"]
    );
    assert_eq!(round.called(true, "THE_B"), Some(2));
    assert_eq!(round.called(true, "2"), Some(2));
    for nobody in ["The", "b", "0", "", "-1", "4294967296"] {
        assert_eq!(round.called(true, nobody), None, "{nobody:?}");
    }
    round.accept(2);
    round.accept(3);
    round.accept(9);
    assert_eq!(round.called(true, "The_b"), None);
    assert_eq!(told(&mut round), ["2 Mia waiting", "3 Zoe waiting"]);
    // Another name asks again.
    round.propose(proposal(4, "c", "Bad"));
    assert_eq!(told(&mut round), ["4 Bad approval"]);
    assert_eq!(round.draw(any), Ok("Mia".into()));
    assert_eq!(told(&mut round), ["2 Mia drawn"]);
    let mut none = super::tests::round(true, &[("a", "Leo")]);
    assert_eq!(none.draw(any), Err(true));
}

#[test]
fn a_proposal_is_refused_before_the_draw_and_after_it_until_it_is_given() {
    for approval in [false, true] {
        let mut round = round(approval, &[("a", "Leo"), ("b", "Mia")]);
        round.accept(1);
        round.accept(2);
        assert_eq!(round.called(false, "the_A"), Some(1));
        round.drop_all(|p| p.number == 1, "streamer");
        assert!(told(&mut round).contains(&"1 Leo refused streamer".into()));
        assert!(!round.taken_back());
        assert_eq!(round.draw(any), Ok("Mia".into()));
        // The next round leaves it, and its viewer can propose again.
        round.open(true);
        round.propose(proposal(3, "b", "Zoe"));
        assert_eq!(round.called(true, "2"), None);
        assert_eq!(round.called(false, "The_b"), Some(2));
        round.drop_all(|p| p.number == 2, "streamer");
        assert!(round.taken_back() && !round.taken_back());
        assert_eq!((round.give(), round.waits()), (None, false));
        round.accept(3);
        assert_eq!(round.draw(any), Ok("Zoe".into()));
        assert_eq!((round.give(), round.give()), (Some("Zoe".into()), None));
        assert_eq!(told(&mut round).last().unwrap(), "3 Zoe taken");
        round.drop_all(|_| true, "forgotten");
        assert!(!round.taken_back());
    }
}
