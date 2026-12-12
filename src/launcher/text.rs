//! The launcher's own words, English and French: one table, one entry per string. A string with
//! `{}` holes is filled by [`Tr::fill`]. Strings that come from elsewhere (the notes, the license
//! of a trial, the errors of the network and the disk) are not in it.

/// One string in both languages.
pub(super) struct Tr(&'static str, &'static str);

impl Tr {
    /// The string in French when `french`, else in English.
    pub(super) fn get(&self, french: bool) -> &'static str {
        if french { self.1 } else { self.0 }
    }

    /// The string with each `{}` replaced by the next of `args`.
    pub(super) fn fill(&self, french: bool, args: &[&str]) -> String {
        let mut out = String::new();
        let mut args = args.iter();
        for (n, part) in self.get(french).split("{}").enumerate() {
            if n > 0 {
                out.push_str(args.next().copied().unwrap_or_default());
            }
            out.push_str(part);
        }
        out
    }
}

macro_rules! table {
    ($($name:ident = $en:literal, $fr:literal;)*) => {
        $(pub(super) const $name: Tr = Tr($en, $fr);)*
        /// Every string, to test the table as a whole.
        #[cfg(test)]
        pub(super) const ALL: &[(&str, &Tr)] = &[$((stringify!($name), &$name)),*];
    };
}

table! {
    CHANGELOG = "Changelog", "Nouveautés";
    SCROLL = "Scroll with the mouse wheel", "Défilez avec la molette de la souris";
    GAME_FOLDER = "Game folder", "Dossier du jeu";
    BROWSE = "Browse...", "Parcourir";
    FOUND = "Zoo Tycoon found ({})", "Zoo Tycoon trouvé ({})";
    NOT_AN_INSTALL = "This folder holds no Zoo Tycoon install", "Ce dossier ne contient pas d'installation de Zoo Tycoon";
    NOT_FOUND = "Zoo Tycoon not found: choose its folder", "Zoo Tycoon introuvable : choisissez son dossier";
    GAME_VERSION = "Game version", "Version du jeu";
    ORIGINAL = "Original", "Original";
    ENHANCED = "Enhanced", "Amélioré";
    ENHANCED_NOTE = "Enhanced fills wide screens and adds optional improvements.", "Amélioré remplit les écrans larges et ajoute des améliorations facultatives.";
    STATS_Q = "Send anonymous start statistics?", "Envoyer des statistiques de démarrage anonymes ?";
    STATS_NOTE = "Version, build, system and architecture only. No identifier.", "Version, build, système et architecture seulement. Aucun identifiant.";
    CRASH_Q = "Send a report when the game crashes?", "Envoyer un rapport en cas de plantage du jeu ?";
    CRASH_NOTE = "The error, the version, your system. Never your files or saved games.", "L'erreur, la version, votre système. Jamais vos fichiers ni vos parties.";
    YES = "Yes", "Oui";
    NO = "No", "Non";
    PRIVACY = "Privacy policy", "Politique de confidentialité";
    QUIT = "Quit", "Quitter";
    PLAY = "Play", "Jouer";
    UPDATES = "Check for updates", "Chercher les mises à jour";
    SHOW = "Show this window at start", "Afficher au démarrage";
    UPDATE_TITLE = "RustyZoo {} is available (you have {})", "RustyZoo {} est disponible (vous avez {})";
    INSTALLING = "Downloading and installing, please wait...", "Téléchargement et installation, veuillez patienter...";
    UPDATE_HINT = "Nothing is downloaded until you choose Install.", "Rien n'est téléchargé avant que vous choisissiez Installer.";
    NOT_UPDATED = "Not updated: {}. Nothing was changed.", "Mise à jour impossible : {}. Rien n'a été modifié.";
    NOT_STARTED = "Updated, but it did not start: {}. Start it again.", "Mise à jour faite, mais le jeu n'a pas démarré : {}. Relancez-le.";
    SKIP = "Skip this version", "Ignorer cette version";
    LATER = "Later", "Plus tard";
    INSTALL = "Install", "Installer";
    BACK = "Back", "Retour";
    GET_TRIAL = "Get the {} trial", "Obtenir la démo {}";
    USE_TRIAL = "Use the {} trial", "Utiliser la démo {}";
    CHECKING = "Checking the download...", "Vérification du téléchargement...";
    MEGABYTES = "{} of {} MB", "{} sur {} Mo";
    UNPACKING = "Unpacking the trial, please wait...", "Extraction de la démo, veuillez patienter...";
    LICENSE_TITLE = "{} trial: license agreement", "Démo de {} : contrat de licence";
    DECLINE = "Decline", "Refuser";
    ACCEPT = "Accept", "Accepter";
    NO_USER_FOLDER = "The system gives no user folder to put the trial in.", "Le système ne donne aucun dossier utilisateur où mettre la démo.";
    TRIAL_STOPPED = "the trial step stopped unexpectedly", "l'étape de la démo s'est arrêtée de façon inattendue";
    LANG_CHINESE = "Chinese", "chinois";
    LANG_DANISH = "Danish", "danois";
    LANG_GERMAN = "German", "allemand";
    LANG_ENGLISH = "English", "anglais";
    LANG_SPANISH = "Spanish", "espagnol";
    LANG_FRENCH = "French", "français";
    LANG_ITALIAN = "Italian", "italien";
    LANG_JAPANESE = "Japanese", "japonais";
    LANG_KOREAN = "Korean", "coréen";
    LANG_DUTCH = "Dutch", "néerlandais";
    LANG_NORWEGIAN = "Norwegian", "norvégien";
    LANG_POLISH = "Polish", "polonais";
    LANG_PORTUGUESE = "Portuguese", "portugais";
    LANG_SWEDISH = "Swedish", "suédois";
    LANG_OTHER = "language {}", "langue {}";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_string_has_both_languages_with_the_same_holes() {
        // Words that are the same in both languages.
        let same = ["ORIGINAL"];
        assert!(ALL.len() > 50);
        for (name, tr) in ALL {
            let (en, fr) = (tr.get(false), tr.get(true));
            assert!(!en.is_empty() && !fr.is_empty(), "{name}");
            assert_eq!(en.matches("{}").count(), fr.matches("{}").count(), "{name}");
            assert_eq!(en == fr, same.contains(name), "{name}");
            // No em dash, and nothing the font cannot draw.
            assert!(!fr.contains('\u{2014}'), "{name}");
            assert!(fr.chars().all(|c| c as u32 <= 0xff), "{name}");
            assert!(
                rustyzoo::text::to_cp1252(fr).len() == fr.chars().count(),
                "{name}"
            );
        }
    }

    #[test]
    fn the_web_page_says_what_the_launcher_says() {
        // Its table has lines `KEY: ["English", "French"],`.
        let page = include_str!("../../web/index.html");
        let mut shared = 0;
        for line in page.lines() {
            let Some((key, words)) = line.trim().split_once(": [\"") else {
                continue;
            };
            let words: Vec<&str> = words.split('"').collect();
            if let Some((_, tr)) = ALL.iter().find(|(name, _)| *name == key) {
                assert_eq!((words[0], words[2]), (tr.get(false), tr.get(true)), "{key}");
                shared += 1;
            }
        }
        assert!(shared >= 10, "{shared}");
    }

    #[test]
    fn holes_are_filled_in_order_and_missing_ones_are_empty() {
        assert_eq!(
            FOUND.fill(false, &["English"]),
            "Zoo Tycoon found (English)"
        );
        assert_eq!(MEGABYTES.fill(true, &["3", "9"]), "3 sur 9 Mo");
        assert_eq!(MEGABYTES.fill(false, &["3"]), "3 of  MB");
        assert_eq!(YES.fill(false, &["x"]), "Yes");
    }
}
