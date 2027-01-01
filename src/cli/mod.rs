//! The command line: the words after `--data` pick a command, and each family of commands lives in
//! its own module.

mod checks;
pub(crate) mod files;
mod ground;
mod make_ani;
mod maps;
mod pick;
mod render;
mod sprites;
mod usage;

use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rustyzoo::anim;
use rustyzoo::install;
use rustyzoo::mods;
use rustyzoo::userdir;
use rustyzoo::vfs::Vfs;

use crate::{findcmd, layout, run, simcmd, textcmd};

use usage::HELP;
pub use usage::USAGE;

pub enum CliError {
    Usage,
    Failed(Box<dyn Error>),
}

impl<E: Into<Box<dyn Error>>> From<E> for CliError {
    fn from(err: E) -> Self {
        CliError::Failed(err.into())
    }
}

/// Where the game takes its mods from in this process.
#[derive(Clone)]
enum Mods {
    /// Nowhere: what every command does unless it is asked to.
    Off,
    /// The folder of `--mods`, every mod on, in name order.
    Folder(PathBuf),
    /// The player's own `Mods` folder, with the on and off and the order of the settings.
    Own,
}

static MODS: Mutex<Mods> = Mutex::new(Mods::Off);

pub fn run(args: Vec<OsString>) -> Result<(), CliError> {
    let mut data_dir = None;
    let mut mods_dir = None;
    let mut no_mods = false;
    let mut words = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--data" {
            data_dir = Some(args.next().ok_or(CliError::Usage)?);
        } else if arg == "--mods" {
            mods_dir = Some(PathBuf::from(args.next().ok_or(CliError::Usage)?));
        } else if arg == "--no-mods" {
            no_mods = true;
        } else {
            words.push(arg.into_string().map_err(|_| CliError::Usage)?);
        }
    }
    let words = command(&words);
    let choice = choose(mods_dir, no_mods, own_game(&words))?;
    *MODS.lock().unwrap_or_else(|e| e.into_inner()) = choice;
    if data_dir.is_none() && pick::wanted(&words) {
        data_dir = game_folder(None)
            .ok()
            .or_else(pick::folder)
            .map(PathBuf::into_os_string);
    }

    match words.as_slice() {
        ["help" | "--help" | "-h"] => {
            ignore_closed_pipe(io::stdout().lock().write_all(HELP.as_bytes()))
        }
        ["window-smoke"] => Ok(checks::window_smoke()?),
        ["ls"] => files::list(open_game(data_dir)?, None),
        ["ls", pattern] => files::list(open_game(data_dir)?, Some(pattern)),
        ["cat", member] => {
            let bytes = open_patched(data_dir)?.read(member)?;
            ignore_closed_pipe(io::stdout().lock().write_all(&bytes))
        }
        ["dump-strings", dll] => files::dump_strings(game_folder(data_dir)?, dll, None),
        ["dump-strings", dll, "--text", name] => {
            files::dump_strings(game_folder(data_dir)?, dll, Some(name))
        }
        ["strings"] => files::merged_strings(&open_game(data_dir)?),
        ["types"] => files::types(&open_patched(data_dir)?),
        ["check-config"] => files::check_config(&open_patched(data_dir)?),
        ["check-mods"] => files::check_mods(game_folder(data_dir)?),
        ["check-behaviours"] => files::check_behaviours(&open_patched(data_dir)?, None),
        ["check-behaviours", "--type", name] => {
            files::check_behaviours(&open_patched(data_dir)?, Some(name))
        }
        ["check-sprites"] => sprites::check_sprites(&open_game(data_dir)?),
        ["which", member] => files::which(open_patched(data_dir)?, member),
        ["movie-info", source] => maps::movie_info(data_dir, source, None),
        ["movie-info", source, "--dump", k, dir] => {
            let k = k.parse().ok().filter(|k| *k > 0).ok_or(CliError::Usage)?;
            maps::movie_info(data_dir, source, Some((k, Path::new(dir))))
        }
        ["check-maps"] => maps::check_maps(&open_game(data_dir)?),
        ["save-report", file] => files::save_report(Path::new(file), None),
        ["save-report", file, "--game"] => {
            files::save_report(Path::new(file), Some(&open_game(data_dir)?))
        }
        ["check-exhibits", map] => maps::check_exhibits(&open_game(data_dir)?, map),
        ["check-rating", map] => maps::check_rating(&open_game(data_dir)?, map),
        ["render-ani", member, dir] => {
            sprites::render_ani(&open_game(data_dir)?, member.to_string(), Path::new(dir))
        }
        ["render-ani", root, dir, "--anim", name] => sprites::render_ani(
            &open_game(data_dir)?,
            anim::resolve_path(root, name),
            Path::new(dir),
        ),
        ["make-ani", pictures, out, flags @ ..] => make_ani::make_ani(
            Path::new(pictures),
            Path::new(out),
            &make_ani::Flags::parse(flags)?,
        ),
        ["check-bitmaps"] => checks::check_bitmaps(&open_game(data_dir)?),
        ["check-wavs"] => checks::check_wavs(&open_game(data_dir)?),
        ["check-music"] => checks::check_music(&open_game(data_dir)?),
        ["check-anis"] => sprites::check_anis(&open_game(data_dir)?),
        ["text-width", text, flags @ ..] => textcmd::text_width(text, flags),
        ["draw-text", out, rest @ ..] => match rest.split_last() {
            Some((text, flags)) => textcmd::draw_text(out, text, flags),
            None => Err(CliError::Usage),
        },
        ["check-ground"] => ground::check_ground(&open_game(data_dir)?),
        ["render-ground", key, out] => {
            ground::render_ground(&open_game(data_dir)?, key, Path::new(out))
        }
        ["render-map", member, out, flags @ ..] => {
            let (rotation, options) = render::render_flags(flags)?;
            render::render_map(&open_game(data_dir)?, member, out, rotation, &options)
        }
        ["check-layouts", flags @ ..] => layout::check_layouts(&open_game(data_dir)?, flags),
        ["dump-layout", flags @ ..] => layout::dump_layout(data_dir, flags),
        ["render-ui", out, flags @ ..] => layout::render_ui(data_dir, out, flags),
        ["run", flags @ ..] if flags.first().is_none_or(|w| w.starts_with("--")) => {
            in_window(data_dir, |vfs| run::run(vfs, None, None, flags))
        }
        ["run", member, flags @ ..] => {
            in_window(data_dir, |vfs| run::run(vfs, Some(member), None, flags))
        }
        ["find-path", member, flags @ ..] => {
            findcmd::find_path(&open_game(data_dir)?, member, flags)
        }
        ["sim", member, flags @ ..] => simcmd::sim(&open_game(data_dir)?, member, flags),
        ["mcp"] => {
            let stdin = io::stdin().lock();
            Ok(rustyzoo::mcp::serve(
                &open_game(data_dir)?,
                stdin,
                io::stdout().lock(),
            )?)
        }
        ["check-render"] => render::check_render(&open_game(data_dir)?, 0),
        ["check-render", "--rotation", n] => render::check_render(
            &open_game(data_dir)?,
            n.parse().map_err(|_| CliError::Usage)?,
        ),
        // A saved game given alone is opened in place of the menu, as a file association passes it.
        [path, flags @ ..] if !COMMANDS.contains(path) && !path.starts_with('-') => {
            in_window(data_dir, |vfs| run::run(vfs, None, Some(path), flags))
        }
        _ => Err(CliError::Usage),
    }
}

/// The mods for this run: the folder of `--mods`, else the player's own folder when `own` (a
/// player's own game) and not `--no-mods`, else none.
fn choose(mods_dir: Option<PathBuf>, no_mods: bool, own: bool) -> Result<Mods, CliError> {
    match (mods_dir, no_mods) {
        (Some(_), true) => Err("--mods and --no-mods cannot go together".into()),
        (Some(dir), false) => Ok(Mods::Folder(dir)),
        (None, false) if own && !cfg!(target_os = "emscripten") => Ok(Mods::Own),
        (None, _) => Ok(Mods::Off),
    }
}

/// Whether the words start a player's own game (the window, the launcher's start, a saved game
/// opened from the file manager), which reads the player's mods folder, or the check of the
/// player's mods. A headless, scripted, seeded or replayed run does not.
fn own_game(words: &[&str]) -> bool {
    match words {
        ["check-mods"] => true,
        ["run", flags @ ..] if flags.first().is_none_or(|w| w.starts_with("--")) => {
            run::player_game(flags, false)
        }
        ["run", _member, flags @ ..] => run::player_game(flags, false),
        [path, flags @ ..] if !COMMANDS.contains(path) && !path.starts_with('-') => {
            run::player_game(flags, true)
        }
        _ => false,
    }
}

/// The words of the command; none (a program opened from the file manager) starts the game.
fn command(words: &[String]) -> Vec<&str> {
    if words.is_empty() {
        return vec!["run"];
    }
    words.iter().map(String::as_str).collect()
}

/// The first words of the commands above.
const COMMANDS: &[&str] = &[
    "help",
    "window-smoke",
    "ls",
    "cat",
    "dump-strings",
    "strings",
    "types",
    "check-config",
    "check-behaviours",
    "check-mods",
    "check-sprites",
    "which",
    "movie-info",
    "check-maps",
    "save-report",
    "check-exhibits",
    "check-rating",
    "render-ani",
    "make-ani",
    "check-bitmaps",
    "check-wavs",
    "check-music",
    "check-anis",
    "text-width",
    "draw-text",
    "check-ground",
    "render-ground",
    "render-map",
    "check-layouts",
    "dump-layout",
    "render-ui",
    "run",
    "find-path",
    "sim",
    "mcp",
    "check-render",
];

/// The game folder given by `--data`, or else by `ZT_DATA_DIR`, or else found on the system
/// ([`install::find`]).
pub fn game_folder(data_dir: Option<OsString>) -> Result<PathBuf, CliError> {
    data_dir
        .or_else(|| std::env::var_os("ZT_DATA_DIR").filter(|dir| !dir.is_empty()))
        .map(PathBuf::from)
        .or_else(install::find)
        .ok_or_else(|| "no game folder found: pass --data <dir> or set ZT_DATA_DIR".into())
}

/// The mods to use, the ones that are on in order, and what was wrong with the folder.
fn mods_in_use() -> (Vec<PathBuf>, Vec<String>) {
    let (found, warnings) = mods_found();
    (mods::enabled(&found), warnings)
}

/// Every mod of the choice of this run, on or off, in order, and what was wrong with the folder.
fn mods_found() -> (Vec<mods::Mod>, Vec<String>) {
    let choice = MODS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    found(&choice, userdir::mods(), userdir::dir())
}

/// [`mods_found`] for a `choice`, the player's `Mods` folder and the user folder.
fn found(
    choice: &Mods,
    own: Option<PathBuf>,
    user: Option<PathBuf>,
) -> (Vec<mods::Mod>, Vec<String>) {
    let mut warnings = Vec::new();
    let found = match (choice, own, user) {
        (Mods::Folder(dir), ..) => mods::list(dir, &[], &mut warnings),
        (Mods::Own, Some(dir), Some(user)) => mods::list(&dir, &mods::read(&user), &mut warnings),
        _ => Vec::new(),
    };
    (found, warnings)
}

/// [`mods_in_use`] for a `choice`, the player's `Mods` folder and the user folder.
#[cfg(test)]
fn chosen(
    choice: &Mods,
    own: Option<PathBuf>,
    user: Option<PathBuf>,
) -> (Vec<PathBuf>, Vec<String>) {
    let (found, warnings) = found(choice, own, user);
    (mods::enabled(&found), warnings)
}

pub fn open_game(data_dir: Option<OsString>) -> Result<Vfs, CliError> {
    let (used, mod_warnings) = mods_in_use();
    for warning in mod_warnings {
        rustyzoo::sayln!("rustyzoo: warning: {warning}");
    }
    open_with(&game_folder(data_dir)?, &used, true)
}

/// [`open_game`] with the patches of the mods, for the commands that show the definition files: they
/// have no version, and what a patch does must be seen. The other commands read what the Original
/// version reads.
fn open_patched(data_dir: Option<OsString>) -> Result<Vfs, CliError> {
    let mut vfs = open_game(data_dir)?;
    apply_patches(&mut vfs);
    Ok(vfs)
}

/// Applies the patches of the mods of `vfs` and prints what is wrong with them.
pub fn apply_patches(vfs: &mut Vfs) {
    for warning in vfs.apply_patches() {
        rustyzoo::sayln!("rustyzoo: warning: {warning}");
    }
}

/// The game folder `install` with the mods `used`, and the settings of the user folder; the
/// warnings of the files are printed when `say`.
pub fn open_with(install: &Path, used: &[PathBuf], say: bool) -> Result<Vfs, CliError> {
    open_keeping(install, used, say, None)
}

/// [`open_with`] with only the first `keep` archives kept open, when given: for a command that
/// holds the game open twice.
pub fn open_keeping(
    install: &Path,
    used: &[PathBuf],
    say: bool,
    keep: Option<usize>,
) -> Result<Vfs, CliError> {
    let mut vfs = match keep {
        Some(keep) => Vfs::open_keeping(install, used, keep)?,
        None => Vfs::open_with(install, used)?,
    };
    for warning in vfs.warnings().iter().filter(|_| say) {
        rustyzoo::sayln!("rustyzoo: warning: {warning}");
    }
    if let Some(dir) = userdir::dir()
        && let Err(e) = userdir::apply(&mut vfs, &dir)
    {
        rustyzoo::sayln!("rustyzoo: warning: settings of the user folder not used: {e}");
    }
    Ok(vfs)
}

/// Runs `play` on the game files, for a run in a window. The web build returns from the run at
/// once and plays on in the browser's turns, so the files are kept for the life of the page.
fn in_window(
    data_dir: Option<OsString>,
    play: impl FnOnce(&mut Vfs) -> Result<(), CliError>,
) -> Result<(), CliError> {
    let mut vfs = open_game(data_dir)?;
    #[cfg(target_os = "emscripten")]
    let vfs = Box::leak(Box::new(vfs));
    #[cfg(not(target_os = "emscripten"))]
    let vfs = &mut vfs;
    play(vfs)
}

/// A reader that stops early (`| head`) is not an error of ours.
pub fn ignore_closed_pipe(result: io::Result<()>) -> Result<(), CliError> {
    match result {
        Err(err) if err.kind() != io::ErrorKind::BrokenPipe => Err(err.into()),
        _ => Ok(()),
    }
}

/// Lines for standard output that keep the work going when the reader has gone away: after the
/// first failed write nothing more is written, and [`Report::finish`] treats a closed pipe like
/// `ls` and `cat` do.
pub struct Report {
    out: io::StdoutLock<'static>,
    written: io::Result<()>,
}

impl Report {
    pub fn new() -> Report {
        Report {
            out: io::stdout().lock(),
            written: Ok(()),
        }
    }

    pub fn line(&mut self, line: fmt::Arguments) {
        if self.written.is_ok() {
            self.written = writeln!(self.out, "{line}");
        }
    }

    pub fn finish(mut self) -> Result<(), CliError> {
        let flushed = self.out.flush();
        ignore_closed_pipe(self.written.and(flushed))
    }
}

#[cfg(test)]
mod tests {
    use super::{Mods, choose, chosen, command, own_game, pick};

    #[test]
    fn no_words_start_the_game() {
        assert_eq!(command(&[]), ["run"]);
        assert!(pick::wanted(&command(&[])));
        assert_eq!(command(&["ls".into()]), ["ls"]);
        assert_eq!(command(&["--help".into()]), ["--help"]);
    }

    fn own(words: &[&str]) -> bool {
        own_game(&command(
            &words.iter().map(|w| w.to_string()).collect::<Vec<_>>(),
        ))
    }

    /// Only a player's window (and the check of the mods) reads the mods folder: not a
    /// headless, scripted, seeded, replayed or picture run, and not a command.
    #[test]
    fn only_a_players_own_game_reads_the_mods_folder() {
        assert!(own(&[]) && own(&["run"]) && own(&["run", "maps/a.zoo"]));
        assert!(own(&["check-mods"]) && !own(&["check-config"]));
        assert!(own(&["run", "--log", "x"]) && own(&["run", "--size", "800x600"]));
        assert!(own(&["Saved Games/a.zoo"]) && own(&["a.zoo", "other.zoo"]));
        for not in [
            vec!["run", "--headless", "--passes", "1", "--clock", "1"],
            vec!["run", "maps/a.zoo", "--seed", "1"],
            vec!["run", "maps/a.zoo", "--script", "s"],
            vec!["run", "--shot", "x.png"],
            vec!["run", "--passes", "3"],
            vec!["run", "--replay", "log", "--headless"],
            vec!["a.zoo", "--seed", "1"],
            vec!["run", "--no-such-flag"],
            vec!["sim", "maps/a.zoo"],
            vec!["mcp"],
            vec!["ls"],
            vec!["--help"],
        ] {
            assert!(!own(&not), "{not:?}");
        }
    }

    #[test]
    fn no_mods_turns_the_players_folder_off_and_cannot_go_with_mods() {
        let kind = |dir: Option<&str>, no, own| match choose(dir.map(Into::into), no, own) {
            Ok(Mods::Off) => "off",
            Ok(Mods::Own) => "own",
            Ok(Mods::Folder(_)) => "folder",
            Err(_) => "refused",
        };
        assert_eq!(kind(None, false, true), "own");
        assert_eq!(kind(None, true, true), "off");
        assert_eq!(kind(None, false, false), "off");
        assert_eq!(kind(Some("d"), false, false), "folder");
        assert_eq!(kind(Some("d"), false, true), "folder");
        assert_eq!(kind(Some("d"), true, true), "refused");
    }

    #[test]
    fn the_player_folder_follows_the_settings_and_a_given_folder_has_every_mod_on() {
        let root = std::env::temp_dir().join(format!("cli-chosen-{}", std::process::id()));
        let (mods, user) = (root.join("Mods"), root.join("user"));
        let _ = std::fs::remove_dir_all(&root);
        for name in ["a.ztd", "b.ztd", "c.zip"] {
            std::fs::create_dir_all(&mods).unwrap();
            std::fs::write(mods.join(name), b"x").unwrap();
        }
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(user.join("zoo.ini"), "[RustyZoo]\nmods=+c.zip|-a.ztd\n").unwrap();
        let names = |(paths, warnings): (Vec<std::path::PathBuf>, Vec<String>)| {
            assert!(warnings.is_empty(), "{warnings:?}");
            let name =
                |p: &std::path::PathBuf| p.file_name().unwrap().to_str().unwrap().to_string();
            paths.iter().map(name).collect::<Vec<_>>().join(",")
        };
        let (own, some) = (Some(mods.clone()), Some(user.clone()));
        assert_eq!(
            names(chosen(&Mods::Own, own.clone(), some.clone())),
            "c.zip,b.ztd"
        );
        // A folder of `--mods` has every mod on in name order, whatever the settings say.
        let given = Mods::Folder(mods.clone());
        assert_eq!(
            names(chosen(&given, own.clone(), some.clone())),
            "a.ztd,b.ztd,c.zip"
        );
        // Nothing asked, no folder or no user folder: no mods.
        assert!(chosen(&Mods::Off, own.clone(), some.clone()).0.is_empty());
        assert!(chosen(&Mods::Own, None, some).0.is_empty());
        assert!(chosen(&Mods::Own, own, None).0.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
