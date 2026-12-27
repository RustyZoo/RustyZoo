//! What a free trial greys for good (not in the original): in the enhanced profile such a button
//! says why in its tooltip and on the message line when it is pressed.

use super::*;
use crate::install::Data;

const NOT_IN: (&str, &str) = ("Not in the free trial", "Absent de la démo gratuite");
const MALES: (&str, &str) = (
    "The free trial has male animals only",
    "La démo gratuite n'a que des animaux mâles",
);
/// The Female button of the Adopt panel.
const FEMALE: i32 = 2001;

/// The buttons that the layouts of `data` disable and nothing enables, with their words.
fn whys(data: Data) -> &'static [(i32, (&'static str, &'static str))] {
    match data {
        Data::Full => &[],
        Data::BaseTrial => &[
            (FEMALE, MALES),
            (crate::panel::research::BUTTON, NOT_IN),
            (view_buttons::SNAPSHOT, NOT_IN),
        ],
        Data::ExpansionTrial => &[(FEMALE, MALES), (options::BIT16, NOT_IN)],
    }
}

impl App<'_> {
    /// Gives the interface the reasons of the trial's disabled buttons, once.
    pub(super) fn trial_whys(&mut self) {
        let root = self.renderer.vfs().root();
        let data = *self.options.data.get_or_insert_with(|| Data::of(root));
        let fr = crate::bugreport::french(root);
        let Some(ui) = self.ui.as_mut().filter(|ui| !ui.has_why()) else {
            return;
        };
        for (id, words) in whys(data) {
            ui.set_why(*id, if fr { words.1 } else { words.0 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_trials_have_reasons_and_each_id_is_listed_once() {
        assert!(whys(Data::Full).is_empty());
        for data in [Data::BaseTrial, Data::ExpansionTrial] {
            let ids: Vec<i32> = whys(data).iter().map(|w| w.0).collect();
            assert!(ids.contains(&FEMALE));
            assert!(
                ids.iter()
                    .all(|i| ids.iter().filter(|j| *j == i).count() == 1)
            );
        }
    }
}
