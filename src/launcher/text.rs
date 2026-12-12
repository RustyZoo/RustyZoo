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
    CHANGELOG = "Changelog", "Notes de version";
    SCROLL = "Scroll with the mouse wheel", "Défilez avec la molette de la souris";
    GAME_FOLDER = "Game folder", "Dossier du jeu";
    BROWSE = "Browse...", "Parcourir...";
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
    SHOW = "Show this window at start", "Afficher cette fenêtre au démarrage";
    UPDATE_TITLE = "RustyZoo {} is available (you have {})", "RustyZoo {} est disponible (vous avez la version {})";
    INSTALLING = "Downloading and installing, please wait...", "Téléchargement et installation, veuillez patienter...";
    UPDATE_HINT = "Nothing is downloaded until you choose Install.", "Rien n'est téléchargé avant que vous choisissiez Installer.";
    NOT_UPDATED = "Not updated: {}. Nothing was changed.", "Mise à jour impossible : {}. Rien n'a été modifié.";
    NOT_STARTED = "Updated, but it did not start: {}. Start it again.", "Mise à jour faite, mais le jeu n'a pas démarré : {}. Relancez-le.";
    SKIP = "Skip this version", "Ignorer cette version";
    LATER = "Later", "Plus tard";
    INSTALL = "Install", "Installer";
    BACK = "Back", "Retour";
    GET_TRIAL = "Get the {} trial", "Obtenir la démo de {}";
    USE_TRIAL = "Use the {} trial", "Utiliser la démo de {}";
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
