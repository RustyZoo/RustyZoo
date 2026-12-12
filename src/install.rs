//! Finding the player's game folder when neither `--data` nor `ZT_DATA_DIR` gives one: the folder
//! remembered in the user settings, then the usual install places (the CD and the Complete
//! Collection, Steam and GOG, Wine and Proton prefixes, CrossOver bottles), then on Windows the
//! registry. A folder counts only if [`Vfs::open`] accepts it. The store build (feature `store`)
//! tries only the remembered folder.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::bookmark;
use crate::userdir;
use crate::vfs::Vfs;

/// Where the remembered folder is kept in the user's `zoo.ini`.
pub(crate) const SECTION: &str = "RustyZoo";
const KEY: &str = "data";

/// The folders of an install below a `Program Files` folder.
const UNDER_PROGRAM_FILES: [&str; 3] = [
    "Microsoft Games/Zoo Tycoon",
    "Steam/steamapps/common/Zoo Tycoon",
    "GOG Galaxy/Games/Zoo Tycoon",
];

/// The registry keys whose values may name the install, read with all their subkeys.
const REGISTRY_KEYS: [&str; 4] = [
    r"HKLM\SOFTWARE\Microsoft\Microsoft Games\Zoo Tycoon",
    r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Microsoft Games\Zoo Tycoon",
    r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\zoo.exe",
    r"HKLM\SOFTWARE\WOW6432Node\GOG.com\Games",
];

/// Whether `dir` holds an install the engine can open.
pub fn usable(dir: &Path) -> bool {
    Vfs::open(dir).is_ok()
}

/// Whether the game reads the file at `path` (relative to the game folder, `/` between folders,
/// any letter case): what an import of the folder copies (the web build). Everything is, as the
/// folder itself is in the resource path, but documents, Windows Media videos, the DirectX setup,
/// the saved games of the original, and programs and libraries other than the game's own
/// (`zoo.exe` or `zoodemo.exe`, which tell the edition, and the `lang*.dll` and `res*.dll` of the
/// folder).
pub fn needed(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let (folder, name) = lower.rsplit_once('/').unwrap_or(("", &lower));
    let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
    let top = folder.is_empty();
    let first = lower.split('/').next().unwrap_or_default();
    match extension {
        _ if !top && ["directx", "saved games"].contains(&first) => false,
        "pdf" | "rtf" | "wmv" => false,
        "exe" => top && ["zoo.exe", "zoodemo.exe"].contains(&name),
        "dll" => top && (name.starts_with("lang") || name.starts_with("res")),
        _ => !name.is_empty(),
    }
}

/// The game folder found on this system, if any.
pub fn find() -> Option<PathBuf> {
    static RESTORED: std::sync::Once = std::sync::Once::new();
    RESTORED.call_once(restore);
    search(
        std::env::consts::OS,
        |name| std::env::var_os(name),
        registry,
    )
}

/// Keeps `dir` as the folder [`find`] tries first.
pub fn remember(dir: &Path) -> Result<(), String> {
    keep(
        &userdir::dir().ok_or("the system gives no user folder")?,
        dir,
    )
}

/// Keeps `dir` in the settings of the user folder `user`, as [`remember`] does, with the bookmark
/// that keeps the access to it in the sandbox of the store build.
pub fn keep(user: &Path, dir: &Path) -> Result<(), String> {
    let text = dir.to_str().ok_or("the path is not valid Unicode")?;
    userdir::save(user, SECTION, KEY, text)?;
    bookmark::picked(user, dir);
    Ok(())
}

/// Starts the access to the remembered folder through its bookmark, once per run, and keeps the
/// folder's path when the bookmark says it moved.
fn restore() {
    let Some(user) = userdir::dir() else { return };
    let Some(dir) = bookmark::resolve(&user) else {
        return;
    };
    if userdir::setting(&user, SECTION, KEY).as_deref() != dir.to_str()
        && let Err(e) = dir
            .to_str()
            .ok_or("the path is not valid Unicode".to_string())
            .and_then(|text| userdir::save(&user, SECTION, KEY, text))
    {
        eprintln!("rustyzoo: warning: the game folder is not remembered: {e}");
    }
}

/// [`find`] for the operating system `os` and the environment `env`.
fn search(
    os: &str,
    env: impl Fn(&str) -> Option<OsString>,
    registry: impl FnOnce() -> Vec<PathBuf>,
) -> Option<PathBuf> {
    let var = |name: &str| env(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let remembered = userdir::dir_of(os, &env)
        .and_then(|user| userdir::setting(&user, SECTION, KEY))
        .map(PathBuf::from);
    // The store build (sandboxed) looks only at the remembered pick, never at the usual places.
    let scan = !cfg!(feature = "store");
    let registry = std::iter::once(registry)
        .filter(|_| scan && os == "windows")
        .flat_map(|read| read());
    remembered
        .into_iter()
        .chain(places(os, var).into_iter().filter(|_| scan))
        .chain(registry)
        .find(|dir| usable(dir))
}

/// The usual install places of `os`, in the order they are tried.
fn places(os: &str, var: impl Fn(&str) -> Option<PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if os == "windows" {
        for name in ["ProgramFiles(x86)", "ProgramFiles"] {
            out.extend(var(name).into_iter().flat_map(program_files));
        }
        if let Some(drive) = var("SystemDrive") {
            let mut folder = drive.into_os_string();
            folder.push(r"\GOG Games\Zoo Tycoon");
            out.push(folder.into());
        }
        return out;
    }
    let Some(home) = var("HOME") else {
        return out;
    };
    let steam: &[&str] = if os == "macos" {
        &["Library/Application Support/Steam"]
    } else {
        &[".local/share/Steam", ".steam/steam"]
    };
    let mut prefixes: Vec<PathBuf> = var("WINEPREFIX").into_iter().collect();
    prefixes.push(home.join(".wine"));
    for root in steam {
        prefixes
            .extend(children(&home.join(root).join("steamapps/compatdata")).map(|p| p.join("pfx")));
    }
    if os == "macos" {
        prefixes.extend(children(
            &home.join("Library/Application Support/CrossOver/Bottles"),
        ));
    }
    for prefix in prefixes {
        let drive = prefix.join("drive_c");
        for folder in ["Program Files (x86)", "Program Files"] {
            out.extend(program_files(drive.join(folder)));
        }
        out.push(drive.join("GOG Games/Zoo Tycoon"));
    }
    out.extend(
        steam
            .iter()
            .map(|root| home.join(root).join("steamapps/common/Zoo Tycoon")),
    );
    out.push(home.join("GOG Games/Zoo Tycoon"));
    out
}

fn program_files(root: PathBuf) -> impl Iterator<Item = PathBuf> {
    UNDER_PROGRAM_FILES.iter().map(move |tail| root.join(tail))
}

/// The entries of `dir` in name order; none if it cannot be read.
fn children(dir: &Path) -> impl Iterator<Item = PathBuf> {
    let mut list: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .collect();
    list.sort();
    list.into_iter()
}

/// The folders named by the values of [`REGISTRY_KEYS`], read with the system's `reg` tool.
fn registry() -> Vec<PathBuf> {
    REGISTRY_KEYS
        .iter()
        .filter_map(|key| {
            let mut command = std::process::Command::new("reg");
            command.args(["query", key, "/s"]);
            // No console window flashing up from the GUI program.
            #[cfg(windows)]
            std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
            command.output().ok()
        })
        .flat_map(|out| registry_paths(&String::from_utf8_lossy(&out.stdout)))
        .collect()
}

/// The folders in the text of `reg query`: each text value, or the folder of a value that names
/// a program.
fn registry_paths(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|line| {
            let (_, value) = line
                .split_once("    REG_SZ    ")
                .or_else(|| line.split_once("    REG_EXPAND_SZ    "))?;
            let value = value.trim().trim_matches('"');
            // Split at `\`, not with `Path`: the text is a Windows path on every host.
            let program = value.to_ascii_lowercase().ends_with(".exe");
            let folder = match value.rsplit_once('\\') {
                Some((folder, _)) if program => folder,
                _ if program => "",
                _ => value,
            };
            Some(PathBuf::from(folder))
        })
        .filter(|path| !path.as_os_str().is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::TempDir;

    fn install(tree: &TempDir, relative: &str) -> PathBuf {
        tree.write(&format!("{relative}/zoo.ini"), b"[resource]\npath=.\n");
        tree.0.join(relative)
    }

    fn found(os: &str, tree: &TempDir, extra: &[(&str, &Path)]) -> Option<PathBuf> {
        found_with(os, tree, extra, Vec::new)
    }

    fn found_with(
        os: &str,
        tree: &TempDir,
        extra: &[(&str, &Path)],
        registry: impl FnOnce() -> Vec<PathBuf>,
    ) -> Option<PathBuf> {
        let home = tree.0.join("home");
        let user = tree.0.join("user");
        search(
            os,
            |name| match name {
                "HOME" => Some(home.clone().into()),
                "RUSTYZOO_USER_DIR" => Some(user.clone().into()),
                _ => extra
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, p)| p.as_os_str().to_owned()),
            },
            registry,
        )
    }

    #[cfg(not(feature = "store"))]
    #[test]
    fn the_registry_is_read_only_when_no_earlier_place_is_usable() {
        let tree = TempDir::new("install-lazy-registry");
        let reads = std::cell::Cell::new(0);
        let read = || {
            reads.set(reads.get() + 1);
            vec![install(&tree, "registry/Zoo Tycoon")]
        };
        let pf = install(&tree, "pf/Microsoft Games/Zoo Tycoon");
        let env = [("ProgramFiles", tree.0.join("pf"))];
        let env: Vec<(&str, &Path)> = env.iter().map(|(n, p)| (*n, p.as_path())).collect();
        assert_eq!(found_with("windows", &tree, &env, read), Some(pf));
        assert_eq!(reads.get(), 0);
        let registry = tree.0.join("registry/Zoo Tycoon");
        assert_eq!(found_with("windows", &tree, &[], read), Some(registry));
        assert_eq!(reads.get(), 1);
        assert_eq!(found_with("linux", &tree, &[], read), None);
        assert_eq!(reads.get(), 1);
    }

    #[cfg(not(feature = "store"))]
    #[test]
    fn the_search_tries_the_setting_then_the_usual_places_in_order() {
        let tree = TempDir::new("install-search");
        assert_eq!(found("linux", &tree, &[]), None);
        let gog = install(&tree, "home/GOG Games/Zoo Tycoon");
        assert_eq!(found("linux", &tree, &[]), Some(gog.clone()));
        let steam = install(&tree, "home/.local/share/Steam/steamapps/common/Zoo Tycoon");
        assert_eq!(found("linux", &tree, &[]), Some(steam));
        let proton = install(
            &tree,
            "home/.steam/steam/steamapps/compatdata/123/pfx/drive_c/Program Files/Microsoft Games/Zoo Tycoon",
        );
        assert_eq!(found("linux", &tree, &[]), Some(proton));
        let wine = install(
            &tree,
            "home/.wine/drive_c/Program Files (x86)/Microsoft Games/Zoo Tycoon",
        );
        assert_eq!(found("linux", &tree, &[]), Some(wine.clone()));
        let prefix = tree.0.join("prefix");
        let own = install(&tree, "prefix/drive_c/GOG Games/Zoo Tycoon");
        assert_eq!(found("linux", &tree, &[("WINEPREFIX", &prefix)]), Some(own));

        // The remembered folder comes first; one that is no install is passed over.
        let user = tree.0.join("user");
        userdir::save(&user, SECTION, KEY, gog.to_str().unwrap()).unwrap();
        assert_eq!(found("linux", &tree, &[]), Some(gog));
        userdir::save(&user, SECTION, KEY, "").unwrap();
        assert_eq!(found("linux", &tree, &[]), Some(wine.clone()));
        let long = "x".repeat(100_000);
        userdir::save(&user, SECTION, KEY, &long).unwrap();
        assert_eq!(found("linux", &tree, &[]), Some(wine.clone()));
        for value in ["0", "-1"] {
            userdir::save(&user, SECTION, KEY, value).unwrap();
            assert_eq!(found("linux", &tree, &[]), Some(wine.clone()));
        }
    }

    #[cfg(not(feature = "store"))]
    #[test]
    fn windows_and_macos_have_their_own_places() {
        let tree = TempDir::new("install-places");
        let x86 = tree.0.join("pf86");
        let pf = tree.0.join("pf");
        let vars = [
            ("ProgramFiles(x86)", x86.as_path()),
            ("ProgramFiles", pf.as_path()),
        ];
        let steam = install(&tree, "pf/Steam/steamapps/common/Zoo Tycoon");
        assert_eq!(found("windows", &tree, &vars), Some(steam));
        let cd = install(&tree, "pf86/Microsoft Games/Zoo Tycoon");
        assert_eq!(found("windows", &tree, &vars), Some(cd));

        let bottle = install(
            &tree,
            "home/Library/Application Support/CrossOver/Bottles/Zoo/drive_c/Program Files/Microsoft Games/Zoo Tycoon",
        );
        assert_eq!(found("macos", &tree, &[]), Some(bottle));
        // A Linux search does not look in the bottles.
        assert_eq!(found("linux", &tree, &[]), None);
    }

    #[cfg(feature = "store")]
    #[test]
    fn the_store_build_scans_no_default_place() {
        let tree = TempDir::new("install-store");
        install(&tree, "home/GOG Games/Zoo Tycoon");
        install(&tree, "pf/Microsoft Games/Zoo Tycoon");
        let pf = tree.0.join("pf");
        let registry = || vec![install(&tree, "registry/Zoo Tycoon")];
        for os in ["linux", "macos"] {
            assert_eq!(found(os, &tree, &[]), None);
        }
        assert_eq!(
            found_with("windows", &tree, &[("ProgramFiles", &pf)], registry),
            None
        );
        // The player's pick still counts.
        let pick = install(&tree, "pick/Zoo Tycoon");
        let user = tree.0.join("user");
        userdir::save(&user, SECTION, KEY, pick.to_str().unwrap()).unwrap();
        assert_eq!(found("macos", &tree, &[]), Some(pick));
    }

    #[test]
    fn an_import_keeps_the_files_the_game_reads() {
        for path in [
            "zoo.ini",
            "ZOODEMO.INI",
            "zoo.exe",
            "zoodemo.exe",
            "lang0.dll",
            "Lang100.DLL",
            "res200.dll",
            "animals.ztd",
            "BFLOGO.AVI",
            "maps/airport.zoo",
            "XPACK1/loc/loc.ztd",
            "updates/animal-yeti.dld",
            "mods/readme.txt",
        ] {
            assert!(needed(path), "{path}");
        }
        for path in [
            "",
            "maps/",
            "Manual.pdf",
            "EULA.RTF",
            "BFLOGO.WMV",
            "dw.exe",
            "UNINSTAL.EXE",
            "maps/zoo.exe",
            "ijl15.dll",
            "1033/dwintl.dll",
            "xpack1/lang0.dll",
            "DirectX/dxsetup.ini",
            "Saved Games/my zoo.zoo",
        ] {
            assert!(!needed(path), "{path}");
        }
    }

    #[test]
    fn a_folder_is_usable_when_the_engine_can_open_it() {
        let tree = TempDir::new("install-usable");
        assert!(!usable(&tree.0));
        assert!(!usable(&tree.0.join("missing")));
        tree.write("trial/zoodemo.ini", b"");
        assert!(usable(&tree.0.join("trial")));
        tree.write("full/ZOO.INI", b"[resource]\npath=.\n");
        assert!(usable(&tree.0.join("full")));
        tree.write("file", b"");
        assert!(!usable(&tree.0.join("file")));
    }

    #[test]
    fn the_registry_values_name_folders() {
        let text = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Microsoft Games\\Zoo Tycoon\\1.0\r\n    \
                    InstallationDirectory    REG_SZ    C:\\Games\\Zoo Tycoon\r\n    \
                    Version    REG_DWORD    0x1\r\n    \
                    (Default)    REG_SZ    \"D:\\Zoo\\zoo.exe\"\r\n    \
                    Path    REG_EXPAND_SZ    E:\\Zoo\r\n    \
                    Empty    REG_SZ    \r\n";
        assert_eq!(
            registry_paths(text),
            ["C:\\Games\\Zoo Tycoon", "D:\\Zoo", "E:\\Zoo"].map(PathBuf::from)
        );
        assert!(registry_paths("").is_empty());
    }
}
