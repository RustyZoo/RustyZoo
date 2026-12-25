use super::*;

fn ballot(choices: usize) -> Ballot {
    let ballot = Ballot::default();
    ballot.open(choices);
    ballot
}

#[test]
fn a_viewer_has_one_vote_and_the_last_one_counts() {
    let ballot = ballot(3);
    for (viewer, choice) in [("a", 1), ("b", 1), ("a", 3), ("a", 3), ("c", 2), ("c", 1)] {
        ballot.cast(viewer, choice);
    }
    assert_eq!(ballot.votes(), [2, 0, 1]);
}

#[test]
fn a_vote_for_no_choice_or_while_no_vote_runs_is_not_counted() {
    let ballot = Ballot::default();
    ballot.cast("a", 1);
    assert_eq!(ballot.open(2), [0; 3]);
    for choice in [0, 3, usize::MAX] {
        ballot.cast("a", choice);
    }
    assert_eq!(ballot.votes(), [0; 3]);
    ballot.cast("a", 2);
    // The next vote starts from nothing, for the same viewer too.
    assert_eq!(ballot.open(3), [0, 1, 0]);
    ballot.cast("a", 1);
    assert_eq!(ballot.open(0), [1, 0, 0]);
    ballot.cast("a", 1);
    assert_eq!(ballot.votes(), [0; 3]);
}

#[test]
fn a_flood_of_viewers_is_bounded_and_those_counted_can_change() {
    let ballot = ballot(2);
    for i in 0..VOTERS + 1000 {
        ballot.cast(&i.to_string(), 1);
    }
    assert_eq!(ballot.votes(), [VOTERS as u32, 0, 0]);
    ballot.cast("0", 2);
    assert_eq!(ballot.votes(), [VOTERS as u32 - 1, 1, 0]);
}

#[test]
fn a_draw_keeps_three_events_in_their_order() {
    use Event::{Donation, Expense, Guests, Name};
    assert_eq!(drawn(vec![Guests]), [Guests]);
    let mut seen = Vec::new();
    for _ in 0..200 {
        let some = drawn(vec![Donation, Guests, Expense, Name]);
        assert_eq!(some.len(), MOST);
        if !seen.contains(&some) {
            seen.push(some);
        }
    }
    assert_eq!(seen.len(), 4, "{seen:?}");
}
