//! The bug report key (F8): asks the shell for the report form, or says why there is none.

use super::*;

impl App<'_> {
    /// F8: the form is asked for, or a question box says reports are off in this build.
    pub(super) fn report_bug(&mut self, off: Option<&str>) {
        match off {
            Some(why) => self.say(why),
            None => self.report_wanted = true,
        }
    }

    /// Whether the form was asked for since the last look, once: the shell shows it.
    pub fn take_report_request(&mut self) -> bool {
        std::mem::take(&mut self.report_wanted)
    }

    /// A quit request came while the form was open: the game ends as with the quit command.
    pub fn quit_now(&mut self) {
        self.quit = true;
    }

    /// The game as it is saved, for the form's "Attach my current save".
    pub fn report_save(&mut self) -> Result<Vec<u8>, String> {
        self.saved_bytes()
    }
}
