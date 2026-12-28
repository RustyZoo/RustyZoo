//! The end of the start-up, once the main menu is shown (main menu 3.5): the first-run tutorial,
//! the saved game of the command line, and the warning about user-made types.

use super::*;

/// The question box of the warning (`ui/confirm2.lyt`), its message string and its icon.
const WARNING: i32 = 45500;
const WARNING_TEXT: i32 = 162;
const INFO_PICTURE: &str = "ui/sharedui/info/info";
/// The check box that turns the warning off and its label, hidden in the layout.
const WARNING_BOX: i32 = 45514;
const WARNING_LABEL: i32 = 45515;

/// The warning in the words of RustyZoo (English, French): the original's string says nothing of
/// the mods. The last sentence names the settings entry, which the web page lacks.
const WARNING_WORDS: (&str, &str) = (
    "Animals or objects made by players are installed. If the game acts strangely, they may be \
    the cause.",
    "Des animaux ou des objets créés par des joueurs sont installés. Si le jeu se comporte \
    bizarrement, ils peuvent en être la cause.",
);
const WARNING_MODS: (&str, &str) = (
    "You can turn your mods off in RustyZoo Settings.",
    "Vous pouvez désactiver vos mods dans Réglages RustyZoo.",
);

/// What came of the command line (main menu 3.5 point 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    /// No path, or an empty one: nothing was tried.
    Idle,
    /// The game opened and the menu is gone.
    Started,
    /// The file did not open or did not load.
    Failed,
}

impl App<'_> {
    /// The end of the start-up: in order, the first that applies of the tutorial that is due, the
    /// saved game `path` of the command line (a failed tutorial falls through to it), and the main
    /// menu, over which a command line that did not fail may show the warning about user-made
    /// types.
    pub fn start_up(&mut self, path: Option<&str>) {
        if self.first_run() {
            self.menu_held = false;
            return;
        }
        let line = self.command_line(path);
        if line == Line::Started {
            self.menu_held = false;
            return;
        }
        self.show_menu();
        if line == Line::Idle {
            self.warn_user_types();
        }
    }

    /// Shows the main menu if [`App::held_menu`] kept it back: its steps (the Continue check)
    /// run only now.
    pub(super) fn show_menu(&mut self) {
        if let (true, Some(ui), Some(menu)) = (self.menu_held, &mut self.ui, &mut self.menu) {
            self.menu_events.extend(menu.show(ui));
        }
        self.menu_held = false;
    }

    /// Opens the saved game `path` as Continue does, but `lastfile` stays: a path that is empty
    /// tries nothing, one that does not open fails silently (with the fixes, with string 318), one
    /// that does not load shows the loader's message over the menu (main menu 3.5 points 4.3 to 4.7, 5.2).
    fn command_line(&mut self, path: Option<&str>) -> Line {
        let Some(path) = path.filter(|p| !p.is_empty()) else {
            return Line::Idle;
        };
        if !self.menu.as_ref().is_some_and(|m| m.has_file(path)) {
            // Enhanced fix (point 5.3): the profile is applied after the start-up, so the
            // message waits for it.
            self.unopened = true;
            self.cannot_open();
            return Line::Failed;
        }
        match self.open_file(&Start::load(path)) {
            true => Line::Started,
            false => Line::Failed,
        }
    }

    /// With the fixes, a command line path that did not open says what Continue says, once:
    /// at once when the switch is on, else when it comes on ([`App::fix_original_bugs`]).
    pub(super) fn cannot_open(&mut self) {
        if !self.unopened || !self.fixes() {
            return;
        }
        self.unopened = false;
        if let Some(text) = self
            .ui
            .as_ref()
            .map(|ui| ui.string(crate::menu::CANNOT_OPEN))
        {
            self.say(&text);
        }
    }

    /// Shows the warning about user-made types over the main menu, once, unless the player turned
    /// it off: OK only, the check box under the message is unticked (main menu 3.5 point 6).
    fn warn_user_types(&mut self) {
        if !self.menu.as_mut().is_some_and(Menu::warning_due) {
            return;
        }
        let fixes = self.fixes();
        let Some(ui) = &mut self.ui else { return };
        let mut text = ui.string(WARNING_TEXT);
        if fixes
            && let Some(own) = own_warning(crate::strings::language_number(&ui.string(22015)))
        {
            text = own;
        }
        let text = to_cp1252(&text);
        if ui.ask(WARNING, &text, Buttons::OK) {
            let picture = ui.tree.picture(self.renderer.vfs(), INFO_PICTURE);
            ui.set_question_icon(WARNING, picture);
            ui.set_down(WARNING_BOX, false);
            for id in [WARNING_BOX, WARNING_LABEL] {
                ui.reveal(id, true);
            }
            self.warned = true;
        }
    }

    /// The check box of the warning was ticked or unticked since the last look: the setting is
    /// written at once, 0 when ticked and 1 when not (point 6.5).
    pub(super) fn warning_ticked(&mut self) {
        let Some(ui) = self.ui.as_mut().filter(|_| self.warned) else {
            return;
        };
        let moved =
            ui.take_selected_of(&[WARNING_BOX]).len() + ui.take_deselected_of(&[WARNING_BOX]).len();
        let ticked = ui.is_down(WARNING_BOX);
        if let (true, Some(menu)) = (moved > 0, &mut self.menu) {
            menu.write_back(
                "user",
                "showUserEntityWarning",
                if ticked { "0" } else { "1" },
            );
        }
    }

    /// The warning was answered: the check box and its label hide again (point 6.6).
    pub(super) fn warning_closed(&mut self) {
        self.warned = false;
        if let Some(ui) = &mut self.ui {
            ui.set_down(WARNING_BOX, false);
            for id in [WARNING_BOX, WARNING_LABEL] {
                ui.reveal(id, false);
            }
        }
    }
}

/// The warning in our words (the enhanced profile's) for an English or French game of the
/// language `number`; `None` for any other language, which keeps the game's own string.
pub(super) fn own_warning(number: u32) -> Option<String> {
    let fr = match number & 0x3ff {
        0x09 => false,
        0x0c => true,
        _ => return None,
    };
    let pick = |t: (&'static str, &'static str)| if fr { t.1 } else { t.0 };
    let mods = (!cfg!(target_os = "emscripten")).then(|| format!(" {}", pick(WARNING_MODS)));
    Some(format!(
        "{}{}",
        pick(WARNING_WORDS),
        mods.unwrap_or_default()
    ))
}
