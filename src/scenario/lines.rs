//! What the objectives list and the end of a scenario carry (4.5, 5.4, main menu 5.3.1).

/// A line of the objectives list (4.5): the string of its text, the values that go into it and
/// the state of its goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub text: i32,
    pub values: [i32; 3],
    pub state: u8,
}

/// A row of an objectives list (main menu 5.3.1): its line, and the name of its icon picture
/// (empty: none). The timer's line has text 0 when the file gives it none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Objective {
    pub line: Line,
    pub icon: String,
}

/// How a scenario ended (5.4): the file, the result and the types a win unlocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ended {
    pub file: String,
    pub won: bool,
    pub unlocks: Vec<i32>,
    /// The objectives list as the goals stand at the end (main menu 5.3.1 point 8).
    pub rows: Vec<Objective>,
}
