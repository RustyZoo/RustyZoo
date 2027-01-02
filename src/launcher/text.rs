//! The launcher's own words (and those of the bug report form), English and French: one table, one entry per string. A string with
//! `{}` holes is filled by [`Tr::fill`]. Strings that come from elsewhere (the notes, the license
//! of a trial, the errors of the network and the disk) are not in it.

/// One string in both languages.
#[derive(PartialEq)]
pub(crate) struct Tr(&'static str, &'static str);

impl Tr {
    /// The string in French when `french`, else in English.
    pub(crate) fn get(&self, french: bool) -> &'static str {
        if french { self.1 } else { self.0 }
    }

    /// The string with each `{}` replaced by the next of `args`.
    pub(crate) fn fill(&self, french: bool, args: &[&str]) -> String {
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

/// The name of the language number `lcid`, by its primary language.
pub(crate) fn language_name(lcid: u32, french: bool) -> String {
    let name = match lcid & 0x3ff {
        0x04 => LANG_CHINESE,
        0x06 => LANG_DANISH,
        0x07 => LANG_GERMAN,
        0x09 => LANG_ENGLISH,
        0x0a => LANG_SPANISH,
        0x0c => LANG_FRENCH,
        0x10 => LANG_ITALIAN,
        0x11 => LANG_JAPANESE,
        0x12 => LANG_KOREAN,
        0x13 => LANG_DUTCH,
        0x14 => LANG_NORWEGIAN,
        0x15 => LANG_POLISH,
        0x16 => LANG_PORTUGUESE,
        0x1d => LANG_SWEDISH,
        _ => return LANG_OTHER.fill(french, &[&lcid.to_string()]),
    };
    name.get(french).into()
}

macro_rules! table {
    ($($name:ident = $en:literal, $fr:literal;)*) => {
        $(pub(crate) const $name: Tr = Tr($en, $fr);)*
        /// Every string, to test the table as a whole.
        #[cfg(test)]
        pub(crate) const ALL: &[(&str, &Tr)] = &[$((stringify!($name), &$name)),*];
    };
}

table! {
    CHANGELOG = "Changelog", "Nouveautés";
    SETTINGS = "Settings", "Réglages";
    MODS = "Mods", "Mods";
    MODS_NOTE = "If two mods change the same thing, the first one wins.", "Si deux mods changent la même chose, le premier de la liste gagne.";
    ADD_MOD = "Add a mod", "Ajouter un mod";
    OPEN_FOLDER = "Open the folder", "Ouvrir le dossier";
    MODS_EMPTY_1 = "Mods add or change things in the game, like animals.", "Les mods ajoutent ou changent des éléments du jeu, comme des animaux.";
    MODS_EMPTY_2 = "Click Add a mod, or drop a .ztd or .zip file here.", "Cliquez sur Ajouter un mod, ou déposez un fichier .ztd ou .zip ici.";
    MODS_EMPTY_IOS = "Tap Add a mod and pick a .ztd or .zip file.", "Touchez Ajouter un mod et choisissez un fichier .ztd ou .zip.";
    MODS_RESTART = "Changes apply the next time the game starts.", "Les changements comptent au prochain démarrage du jeu.";
    MOD_BAD = "This file is damaged, or it is not a mod.", "Ce fichier est abîmé, ou ce n'est pas un mod.";
    MOD_BAD_FIX = "Download the mod again, then add it in place of this one.", "Téléchargez le mod à nouveau, puis ajoutez-le à la place de celui-ci.";
    MOD_UNREADABLE = "This mod cannot be read.", "Ce mod ne peut pas être lu.";
    MOD_UNREADABLE_FIX = "Check that you are allowed to open the file, or remove the mod and add it again.", "Vérifiez que vous avez le droit d'ouvrir le fichier, ou retirez le mod et ajoutez-le à nouveau.";
    MOD_EMPTY = "There is nothing in this mod that the game can use.", "Il n'y a rien dans ce mod que le jeu puisse utiliser.";
    MOD_EMPTY_FIX = "If you put the file in the Mods folder yourself, remove it and use the Add a mod button.", "Si vous avez mis le fichier dans le dossier Mods vous-même, retirez-le et passez par le bouton Ajouter un mod.";
    MOD_PART = "Part of this mod is damaged and is not used.", "Une partie de ce mod est abîmée et n'est pas utilisée.";
    MOD_CLASH = "\"{}\" changes some of the same things and comes first.", "« {} » change en partie les mêmes choses et passe avant ce mod.";
    MOD_CLASH_FIX = "To make this mod come first, move it above \"{}\" in the list.", "Pour que ce mod passe avant, placez-le au-dessus de « {} » dans la liste.";
    MOD_NO_NAME = "Some things in this mod have no name in the game.", "Certains éléments de ce mod n'ont pas de nom dans le jeu.";
    MOD_NO_NAME_FIX = "A language file is missing. Its name starts with \"lang\": look for it on the page of the mod, and add it too.", "Il manque un fichier de langue. Son nom commence par « lang » : cherchez-le sur la page du mod, et ajoutez-le aussi.";
    MOD_UNSEEN = "Some things in this mod cannot be seen in the game.", "Certains éléments de ce mod sont invisibles dans le jeu.";
    MOD_UNSEEN_FIX = "Their pictures are missing. The mod may need another mod, or an expansion of the game: its page should say so.", "Leurs images manquent. Il faut peut-être un autre mod, ou une extension du jeu : la page du mod devrait le dire.";
    MOD_NO_TARGET = "This mod changes files that you do not have.", "Ce mod modifie des fichiers que vous n'avez pas.";
    MOD_NO_TARGET_FIX = "It may need another mod, or an expansion of the game: its page should say so.", "Il faut peut-être un autre mod, ou une extension du jeu : la page du mod devrait le dire.";
    ASK_REMOVE = "Remove {}?", "Retirer {} ?";
    ASK_REMOVE_NOTE = "Its copy in the Mods folder is deleted. Nothing else is touched.", "Sa copie dans le dossier Mods est supprimée. Rien d'autre n'est touché.";
    ASK_REPLACE = "{} is already in the Mods folder. Replace it?", "{} est déjà dans le dossier Mods. Le remplacer ?";
    ASK_REPLACE_NOTE = "The file you picked is not changed.", "Le fichier choisi n'est pas modifié.";
    REPLACE = "Replace", "Remplacer";
    MOD_ADDING = "Adding {}...", "Ajout de {}...";
    MOD_ADDED = "Added {}.", "{} ajouté.";
    MOD_ADDED_1 = "Added {}. 1 option was added too, turned off.", "{} ajouté. 1 option a aussi été ajoutée, désactivée.";
    MOD_ADDED_N = "Added {}. {} options were added too, turned off.", "{} ajouté. {} options ont aussi été ajoutées, désactivées.";
    MOD_REPLACED = "Replaced {}.", "{} remplacé.";
    MOD_REMOVED = "Removed {}.", "{} retiré.";
    NOT_A_MOD = "Only .ztd and .zip files and folders can be added.", "Seuls les fichiers .ztd et .zip et les dossiers peuvent être ajoutés.";
    MOD_NAME = "Not added: this file name cannot be used. Rename the file.", "Non ajouté : ce nom de fichier ne convient pas. Renommez le fichier.";
    MOD_UNSAFE = "Not added: this file could write outside the Mods folder.", "Non ajouté : ce fichier pourrait écrire hors du dossier Mods.";
    MOD_NO_MOD = "Not added: there is no mod in this file.", "Non ajouté : ce fichier ne contient pas de mod.";
    MOD_DAMAGED = "Not added: this ZIP file is damaged.", "Non ajouté : ce fichier ZIP est abîmé.";
    MOD_TOO_BIG = "Not added: too many files, or too big.", "Non ajouté : trop de fichiers, ou trop gros.";
    MOD_NOT_ADDED = "Not added: {}", "Non ajouté : {}";
    MOD_NOT_REMOVED = "Not removed: {}", "Non retiré : {}";
    NO_MODS_FOLDER = "The system gives no folder for mods.", "Le système ne donne aucun dossier pour les mods.";
    FOLDER_NOT_OPENED = "The folder could not be opened.", "Impossible d'ouvrir le dossier.";
    TAB_GAME = "Game", "Jeu";
    TAB_PAD = "Gamepad", "Manette";
    TAB_VIEWERS = "Viewers", "Spectateurs";
    TAB_VOTES = "Votes", "Votes";
    TAB_OBS = "OBS and bots", "OBS et bots";
    ENHANCED_ONLY = "These settings only work in Enhanced.", "Ces réglages ne marchent qu'avec « Amélioré ».";
    NOT_ENHANCED = "You picked Original. These settings only work in Enhanced.", "Vous avez choisi « Original ». Ces réglages ne marchent qu'avec « Amélioré ».";
    SAVED_AT_ONCE = "Changes are saved right away.", "Les changements sont enregistrés tout de suite.";
    NOT_KEPT = "This change could not be saved.", "Impossible d'enregistrer ce changement.";
    AUTOSAVE = "Autosave", "Sauvegarde automatique";
    NEVER = "Off", "Désactivée";
    EACH_MONTH = "Every month", "Tous les mois";
    EACH_MONTHS = "Every {} months", "Tous les {} mois";
    AUTOSAVE_NOTE = "Counted in game months. Each zoo keeps its last 3 autosaves.", "En mois du jeu. Chaque zoo garde ses 3 dernières sauvegardes automatiques.";
    CAMERA = "Camera style", "Style de caméra";
    TRADITIONAL = "Traditional", "Traditionnel";
    SMOOTH = "Smooth", "Fluide";
    UI_SIZE = "Button and text size", "Taille des boutons et du texte";
    SMALL = "Small", "Petite";
    AUTO = "Automatic", "Automatique";
    LARGE = "Large", "Grande";
    TIMES = "×{}", "×{}";
    PAD_SPEED = "Pointer speed", "Vitesse du pointeur";
    PERCENT = "{}%", "{} %";
    PAD_INVERT = "Invert up and down on the right stick", "Inverser le haut et le bas du stick droit";
    PAD_NOTE = "The left stick moves the pointer and the right stick moves the view.", "Le stick gauche déplace le pointeur, le droit déplace la vue.";
    BOTS = "Allow stream bots and the OBS page", "Autoriser les bots de stream et la page OBS";
    PORT = "Port {}", "Port {}";
    CHANNEL = "Your Twitch channel", "Votre chaîne Twitch";
    CHANNEL_NOTE = "Viewers type !zoo or !animal in the chat. Leave empty to turn it off.", "Les spectateurs tapent !zoo ou !animal dans le chat. Laissez vide pour désactiver.";
    CHANNEL_BAD = "This is not a Twitch channel name.", "Ce n'est pas un nom de chaîne Twitch.";
    BLOCKED = "Blocked words in names", "Mots bloqués dans les pseudos";
    EDIT = "Edit", "Modifier";
    ADD = "Add", "Ajouter";
    READ_ME = "Read me", "Lisez-moi";
    REMOVE = "Remove", "Retirer";
    BLOCKED_NOTE = "A viewer whose name contains one of these words cannot come in.", "Un spectateur dont le pseudo contient un de ces mots ne peut pas entrer.";
    BLOCKED_NONE = "No blocked words yet.", "Aucun mot bloqué pour l'instant.";
    BLOCKED_TWICE = "This word is already in the list.", "Ce mot est déjà dans la liste.";
    BLOCKED_UNREADABLE = "The list could not be read.", "Impossible de lire la liste.";
    GUESTS = "Maximum viewers in the zoo", "Nombre maximum de spectateurs dans le zoo";
    NOBODY = "None", "Aucun";
    WAIT = "Wait between a viewer's requests", "Délai entre deux demandes par spectateur";
    NO_WAIT = "None", "Aucun";
    SECONDS = "{} s", "{} s";
    MINUTES = "{} min", "{} min";
    APPROVAL = "I approve each request myself", "Je valide chaque demande moi-même";
    VOTE_LENGTH = "Length of a vote", "Durée d'un vote";
    VOTE_WAIT = "Wait between two votes", "Délai entre deux votes";
    VOTE_AUTO = "Start votes automatically", "Lancer les votes automatiquement";
    VOTE_DONATION = "Donation of $1,000", "Don de 1 000 $";
    VOTE_GUESTS = "Group of 10 guests", "Groupe de 10 visiteurs";
    VOTE_EXPENSE = "Surprise expense of $1,000", "Dépense surprise de 1 000 $";
    VOTE_NAME = "Name of the next newborn", "Nom du prochain bébé";
    VOTE_EXHIBIT = "Next exhibit to build (a challenge)", "Prochain enclos à construire (un défi)";
    VOTE_NOTE = "In the game, Ctrl+T starts a vote and Ctrl+U pauses the viewers.", "Dans le jeu, Ctrl+T lance un vote et Ctrl+U met les spectateurs en pause.";
    VOTE_CHAT = "In your Twitch chat, you and your moderators can type !vote, !pause and !resume.", "Dans le chat Twitch, vous et vos modérateurs pouvez taper !vote, !pause et !resume.";
    VOTE_NEEDS = "Votes need your Twitch channel or a stream bot. Set one up first.", "Les votes ont besoin de votre chaîne Twitch ou d'un bot de stream. Réglez-en un.";
    COPY_OVERLAY = "Copy the address for OBS", "Copier l'adresse pour OBS";
    COPY_KEY = "Copy the key for bots", "Copier la clé pour les bots";
    OVERLAY_NOTE = "In OBS, add a Browser source and paste the address.", "Dans OBS, ajoutez une source « Navigateur » et collez l'adresse.";
    ALLOW_FIRST = "Tick the first box to copy these.", "Cochez la première case pour pouvoir les copier.";
    PORT_BUSY = "Port {} cannot be opened. Close any other game or program using it.", "Impossible d'ouvrir le port {}. Fermez l'autre jeu ou programme qui l'utilise.";
    COPIED = "Copied. Don't show it on stream.", "Copié. Ne le montrez pas en stream.";
    COPY_FAILED = "Could not copy.", "La copie a échoué.";
    SCROLL = "Scroll with the mouse wheel", "Défilez avec la molette de la souris";
    GAME_FOLDER = "Game folder", "Dossier du jeu";
    IN_APP = "Zoo Tycoon files are in this app", "Les fichiers de Zoo Tycoon sont dans cette app";
    BROWSE = "Browse...", "Parcourir";
    COPYING = "Copying the game files...", "Copie des fichiers du jeu...";
    KEEP_OPEN = "Keep this app open until the copy is done.", "Gardez cette app ouverte jusqu'à la fin de la copie.";
    ICLOUD_ON = "iCloud: on", "iCloud : activé";
    ICLOUD_CHECKING = "iCloud: checking", "iCloud : vérification";
    ICLOUD_NO_ACCOUNT = "iCloud: off. Sign in from Settings.", "iCloud : désactivé. Connectez-vous dans Réglages.";
    ICLOUD_NO_ACCOUNT_MAC = "iCloud: off. Sign in from System Settings.", "iCloud : désactivé. Voir Réglages Système.";
    ICLOUD_NO_CONTAINER = "iCloud: off, not available to this app", "iCloud : désactivé, indisponible pour cette app";
    ICLOUD_SYNC_OFF = "iCloud: sync off", "iCloud : synchro désactivée";
    ICLOUD_FULL = "iCloud: storage full", "iCloud : stockage plein";
    ICLOUD_DEVICE_FULL = "iCloud: device storage full", "iCloud : stockage de l'appareil plein";
    ICLOUD_OFFLINE = "iCloud: offline, will retry", "iCloud : hors ligne, nouvel essai plus tard";
    ICLOUD_FAILED = "iCloud: sync failed, will retry", "iCloud : échec de la synchro, nouvel essai plus tard";
    ICLOUD_SYNC = "Sync saves with iCloud", "Synchroniser avec iCloud";
    GAME_CENTER = "Game Center", "Game Center";
    GAME_CENTER_CHECKING = "Game Center: signing in", "Game Center : connexion";
    GAME_CENTER_SIGNED = "Game Center: signed in", "Game Center : connecté";
    GAME_CENTER_AS = "Game Center: signed in as {}", "Game Center : connecté en tant que {}";
    GAME_CENTER_NOT_SIGNED = "Game Center: not signed in", "Game Center : non connecté";
    GAME_CENTER_FAILED = "Game Center: unavailable", "Game Center : indisponible";
    FOUND = "Zoo Tycoon found ({})", "Zoo Tycoon trouvé ({})";
    TRIAL_NOTE = "Free trials have only a few animals and maps.", "Les démos gratuites ont peu d'animaux et de cartes.";
    TRIAL_FOUND = "Free trial with fewer animals and maps. Browse to pick the full game.", "Démo gratuite : moins d'animaux et de cartes. Parcourir pour le jeu complet.";
    NOT_AN_INSTALL = "No Zoo Tycoon install in this folder", "Aucune installation de Zoo Tycoon dans ce dossier";
    NOT_FOUND = "Zoo Tycoon not found. Choose its folder.", "Zoo Tycoon introuvable. Choisissez son dossier.";
    GAME_VERSION = "Game version", "Version du jeu";
    ORIGINAL = "Original", "Original";
    ENHANCED = "Enhanced", "Amélioré";
    ENHANCED_NOTE = "Enhanced fills wide screens and adds optional improvements.", "Amélioré remplit les écrans larges et ajoute des améliorations facultatives.";
    STATS_Q = "Send anonymous start statistics?", "Envoyer des statistiques de démarrage anonymes ?";
    STATS_NOTE = "Version, build, system, architecture and game version only. No identifier.", "Version, build, système, architecture et version du jeu seulement. Aucun identifiant.";
    CRASH_Q = "Send a report when the game crashes?", "Envoyer un rapport en cas de plantage du jeu ?";
    CRASH_NOTE = "The error, the version, your system. Never your files or saved games.", "L'erreur, la version, votre système. Jamais vos fichiers ni vos parties.";
    YES = "Yes", "Oui";
    NO = "No", "Non";
    PRIVACY = "Privacy policy", "Politique de confidentialité";
    QUIT = "Quit", "Quitter";
    PLAY = "Play", "Jouer";
    CANCEL = "Cancel", "Annuler";
    RESTART = "Restart", "Relancer";
    UPDATES = "Check for updates", "Chercher les mises à jour";
    SHOW = "Show this window at start", "Afficher au démarrage";
    STREAMER = "Streamer mode", "Mode streamer";
    UPDATE_TITLE = "RustyZoo {} is available (you have {})", "RustyZoo {} est disponible (vous avez {})";
    INSTALLING = "Downloading and installing...", "Téléchargement et installation...";
    UPDATE_HINT = "Nothing is downloaded until you choose Install.", "Rien n'est téléchargé avant que vous choisissiez Installer.";
    NOT_UPDATED = "Not updated: {}. Nothing was changed.", "Mise à jour impossible : {}. Rien n'a été modifié.";
    NOT_IMPORTED = "The game folder was not imported: {}.", "Le dossier du jeu n'a pas été importé : {}.";
    NOT_STARTED = "Updated, but the game did not start: {}. Start it again.", "Mise à jour faite, mais le jeu n'a pas démarré : {}. Relancez-le.";
    SKIP = "Skip this version", "Ignorer cette version";
    LATER = "Later", "Plus tard";
    INSTALL = "Install", "Installer";
    DOWNLOAD = "Download", "Télécharger";
    APP_STORE = "App Store", "App Store";
    PAGE_HINT = "This install does not update itself. Get the new version from its page.", "Cette installation ne se met pas à jour seule. Prenez la nouvelle version sur sa page.";
    BACK = "Back", "Retour";
    GET_TRIAL = "Get {} trial (limited)", "Obtenir {} (limitée)";
    USE_TRIAL = "Use the {} trial", "Utiliser la démo {}";
    CHECKING = "Checking the download...", "Vérification du téléchargement...";
    MEGABYTES = "{} of {} MB", "{} sur {} Mo";
    UNPACKING = "Unpacking the trial...", "Extraction de la démo...";
    LICENSE_TITLE = "{} trial: license agreement", "Démo de {} : contrat de licence";
    DECLINE = "Decline", "Refuser";
    ACCEPT = "Accept", "Accepter";
    NO_USER_FOLDER = "The system has no user folder for the trial.", "Le système n'a aucun dossier utilisateur pour la démo.";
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
    FORM_TITLE = "Report a bug", "Signaler un bug";
    FORM_WHAT = "What happened? (required)", "Que s'est-il passé ? (obligatoire)";
    FORM_EMAIL = "Email (optional, only to answer you)", "E-mail (facultatif, seulement pour vous répondre)";
    FORM_LOG = "Attach the log (the last warnings the game printed)", "Joindre le journal (les derniers avertissements du jeu)";
    FORM_SAVE = "Attach my current save (up to {} MB)", "Joindre ma sauvegarde actuelle (jusqu'à {} Mo)";
    FORM_NOTE_1 = "Sent to the RustyZoo team: your text, email, game version, system, whether the game", "Envoyé à l'équipe RustyZoo : votre texte, e-mail, version du jeu, système, type de jeu";
    FORM_NOTE_2 = "is the full game or a trial, and what you ticked. Folder paths are left out.", "(complet ou démo) et ce que vous avez coché. Les chemins de dossiers sont omis.";
    FORM_NOTE_3 = "No game file is sent. Your save goes only if you tick it.", "Aucun fichier du jeu n'est envoyé. Votre sauvegarde ne part que si vous la cochez.";
    FORM_NOTE_4 = "Your text may be a public GitHub issue: no personal data. Email is never published.", "Votre texte peut être public sur GitHub : pas de donnée personnelle. E-mail jamais publié.";
    FORM_TRIAL = "You are playing the free trial. It has no female animals, and many animals, staff and maps are only in the full game.", "Vous jouez à la démo gratuite. Il n'y a pas de femelles, et beaucoup d'animaux, d'employés et de cartes ne sont que dans le jeu complet.";
    FORM_PRIVACY = "Privacy policy: {}", "Politique de confidentialité : {}";
    FORM_SAY = "Say what happened first.", "Dites d'abord ce qui s'est passé.";
    FORM_BAD_EMAIL = "The email address does not look right.", "L'adresse e-mail ne semble pas correcte.";
    FORM_SENDING = "Sending...", "Envoi en cours...";
    FORM_NOT_SENT = "Not sent: {} Nothing was sent.", "Non envoyé : {} Rien n'a été envoyé.";
    FORM_SEND = "Send", "Envoyer";
    FORM_CANCEL = "Cancel", "Annuler";
    SENT_TITLE = "Thank you!", "Merci !";
    SENT_BODY = "Your report was sent to the RustyZoo team.", "Votre rapport a été envoyé à l'équipe RustyZoo.";
    SENT_ID = "Report id: {}", "Identifiant du rapport : {}";
    SENT_NO_SAVE = "Sent without your save: it is over {} MB.", "Envoyé sans votre sauvegarde : elle dépasse {} Mo.";
    OK_BUTTON = "OK", "OK";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_string_has_both_languages_with_the_same_holes() {
        // Words that are the same in both languages.
        let same = [
            "ORIGINAL",
            "OK_BUTTON",
            "APP_STORE",
            "GAME_CENTER",
            "PORT",
            "SECONDS",
            "MINUTES",
            "TIMES",
            "TAB_VOTES",
            "MODS",
        ];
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
