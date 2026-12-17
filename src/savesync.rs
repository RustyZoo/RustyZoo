//! Portable planner for mirroring the saved games (`.zoo`) with a synced folder (the iOS iCloud
//! container later): what to push, pull or keep as a conflict, from the two folders and a small
//! manifest of what the last sync left. Plain files only; nothing is ever deleted. The iOS build
//! runs [`sync`] after each save ([`on_save`]) and when iCloud answers.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;

/// The size and modification time (seconds since 1970) of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sig {
    pub size: u64,
    pub mtime: u64,
}

/// What the last sync left for one save: the signature on each side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Synced {
    pub local: Sig,
    pub remote: Sig,
}

/// Per save name, what the last sync left.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Manifest(pub BTreeMap<String, Synced>);

impl Manifest {
    /// Reads the manifest: one `size mtime size mtime<TAB>name` line per save. A missing file is
    /// an empty manifest (first sync); lines that do not parse are skipped.
    pub fn load(path: &Path) -> Manifest {
        let text = fs::read_to_string(path).unwrap_or_default();
        Manifest(text.lines().filter_map(parse_line).collect())
    }

    /// Writes the manifest through a temporary file, so a stop never leaves half of it.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut text = String::new();
        for (name, s) in &self.0 {
            let (l, r) = (s.local, s.remote);
            text += &format!("{} {} {} {}\t{name}\n", l.size, l.mtime, r.size, r.mtime);
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, path)
    }
}

fn parse_line(line: &str) -> Option<(String, Synced)> {
    let (nums, name) = line.split_once('\t')?;
    let mut n = nums.split(' ').map(|v| v.parse::<u64>());
    let mut next = || n.next()?.ok();
    let local = Sig {
        size: next()?,
        mtime: next()?,
    };
    let remote = Sig {
        size: next()?,
        mtime: next()?,
    };
    (!name.is_empty()).then(|| (name.to_string(), Synced { local, remote }))
}

/// One step of a plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Both sides are the same, or only one changed and the other is gone: nothing to copy.
    Nothing(String),
    /// Local to synced folder.
    Push(String),
    /// Synced folder to local.
    Pull(String),
    /// Both changed since the last sync: the newest keeps `name` on both sides, the other version
    /// is kept beside it as `sibling`, also on both sides.
    Conflict {
        name: String,
        sibling: String,
        local_wins: bool,
    },
}

/// The `.zoo` files of a folder (a missing folder is empty); hidden files, which include the
/// `.name.zoo.icloud` placeholders, and other files are ignored.
pub fn scan(dir: &Path) -> BTreeMap<String, Sig> {
    let mut found = BTreeMap::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return found;
    };
    for e in entries.flatten() {
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        let zoo = Path::new(&name)
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("zoo"));
        if name.starts_with('.') || !zoo {
            continue;
        }
        if let Some(sig) = e
            .metadata()
            .ok()
            .filter(|m| m.is_file())
            .map(|m| sig_of(&m))
        {
            found.insert(name, sig);
        }
    }
    found
}

/// The saves of a folder that iCloud lists but has not downloaded: a `.name.zoo.icloud` file.
fn placeholders(dir: &Path) -> BTreeSet<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return BTreeSet::new();
    };
    let names = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok());
    let saves =
        names.filter_map(|n| Some(n.strip_prefix('.')?.strip_suffix(".icloud")?.to_string()));
    saves
        .filter(|n| n.to_lowercase().ends_with(".zoo"))
        .collect()
}

fn sig_of(m: &fs::Metadata) -> Sig {
    let secs = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    Sig {
        size: m.len(),
        mtime: secs.map_or(0, |d| d.as_secs()),
    }
}

/// What to do for every save present in either folder, in name order. A first sync (empty
/// manifest) pushes or pulls what only one side has, keeps identical files, and makes a
/// conflict of different ones.
pub fn plan(local_dir: &Path, remote_dir: &Path, manifest: &Manifest) -> Vec<Action> {
    let (local, remote) = (scan(local_dir), scan(remote_dir));
    let waiting = placeholders(remote_dir);
    let names: BTreeSet<&String> = local.keys().chain(remote.keys()).chain(&waiting).collect();
    let mut taken: BTreeSet<String> = names.iter().map(|n| (*n).clone()).collect();
    let mut actions = Vec::new();
    for name in names {
        let last = manifest.0.get(name);
        let moved = |now: Sig, was: Option<Sig>| was != Some(now);
        let action = match (local.get(name), remote.get(name)) {
            // Not downloaded yet: the remote version is unknown, so nothing is pushed over it.
            (_, None) if waiting.contains(name) => Action::Nothing(name.clone()),
            (Some(&l), None) if moved(l, last.map(|s| s.local)) => Action::Push(name.clone()),
            (None, Some(&r)) if moved(r, last.map(|s| s.remote)) => Action::Pull(name.clone()),
            (Some(&l), Some(&r)) => {
                match (
                    moved(l, last.map(|s| s.local)),
                    moved(r, last.map(|s| s.remote)),
                ) {
                    (false, false) => Action::Nothing(name.clone()),
                    (true, false) => Action::Push(name.clone()),
                    (false, true) => Action::Pull(name.clone()),
                    (true, true) if same_bytes(local_dir, remote_dir, name, l, r) => {
                        Action::Nothing(name.clone())
                    }
                    (true, true) => {
                        let local_wins = l.mtime >= r.mtime;
                        let loser = if local_wins { r } else { l };
                        let sibling = sibling_name(name, loser.mtime, &taken);
                        taken.insert(sibling.clone());
                        Action::Conflict {
                            name: name.clone(),
                            sibling,
                            local_wins,
                        }
                    }
                }
            }
            _ => Action::Nothing(name.clone()),
        };
        actions.push(action);
    }
    actions
}

fn same_bytes(a: &Path, b: &Path, name: &str, sa: Sig, sb: Sig) -> bool {
    sa.size == sb.size
        && matches!((fs::read(a.join(name)), fs::read(b.join(name))), (Ok(x), Ok(y)) if x == y)
}

/// `stem (conflict YYYY-MM-DD HH.MM).zoo`, the time (UTC) being the modification time of the
/// version it keeps; ` 2`, ` 3`... is added when that name is taken.
fn sibling_name(name: &str, mtime: u64, taken: &BTreeSet<String>) -> String {
    let stem = &name[..name.len() - ".zoo".len()];
    let (y, mo, d) = civil(mtime / 86400);
    let (h, mi) = (mtime % 86400 / 3600, mtime % 3600 / 60);
    let base = format!("{stem} (conflict {y:04}-{mo:02}-{d:02} {h:02}.{mi:02}");
    let mut n = 1;
    loop {
        let name = if n == 1 {
            format!("{base}).zoo")
        } else {
            format!("{base} {n}).zoo")
        };
        if !taken.contains(&name) {
            return name;
        }
        n += 1;
    }
}

/// The date of a day count since 1970-01-01.
fn civil(days: u64) -> (u64, u64, u64) {
    let z = days + 719468;
    let era = z / 146097;
    let doe = z % 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + u64::from(m <= 2), m, d)
}

/// How one file is copied between the two folders; the iOS build replaces it with a coordinated
/// copy.
pub trait Copier {
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()>;

    /// Asks for the download of `path`, a save the synced folder lists but has not downloaded
    /// (a placeholder); a later sync copies it. Plain folders have none: nothing to do.
    fn download(&self, _path: &Path) {}
}

/// Plain copy through a hidden temporary file, keeping the modification time.
pub struct StdCopier;

impl Copier for StdCopier {
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        let tmp = to.with_file_name(format!(
            ".{}.tmp",
            to.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        ));
        fs::copy(from, &tmp)?;
        if let Ok(t) = fs::metadata(from).and_then(|m| m.modified()) {
            let _ = fs::File::options()
                .write(true)
                .open(&tmp)
                .and_then(|f| f.set_modified(t));
        }
        fs::rename(&tmp, to)
    }
}

/// Does the plan with `copier`, then notes in `manifest` what each copied or identical save
/// looks like on both sides. A save that fails is left as it was and returned with its error;
/// the others go on.
pub fn apply(
    actions: &[Action],
    local_dir: &Path,
    remote_dir: &Path,
    copier: &dyn Copier,
    manifest: &mut Manifest,
) -> Vec<(String, io::Error)> {
    let mut failed = Vec::new();
    for action in actions {
        let (l, r) = (local_dir, remote_dir);
        let name = match action {
            Action::Nothing(n) | Action::Push(n) | Action::Pull(n) => n,
            Action::Conflict { name, .. } => name,
        };
        // What the sources look like before they are copied: a save written during the copy
        // then differs from what is noted, and is synced again next time.
        let sig = |d: &Path, n: &str| fs::metadata(d.join(n)).ok().map(|m| sig_of(&m));
        let (before_l, before_r) = (sig(l, name), sig(r, name));
        let done = match action {
            Action::Nothing(_) => Ok(true),
            Action::Push(n) => copy_into(copier, l, r, n).map(|()| true),
            // A pull replaces only a local save that is absent or the one last synced.
            Action::Pull(n) => {
                let noted = manifest.0.get(n).map(|s| s.local);
                replace_local(copier, l, r, n, |now| now.is_none() || now == noted)
            }
            Action::Conflict {
                name,
                sibling,
                local_wins,
            } => {
                // The losing version first gets its own name on both sides, then the winner's
                // is copied over it.
                let loser = if *local_wins { r } else { l };
                let kept = copier.copy(&loser.join(name), &l.join(sibling));
                let kept = kept.and_then(|()| copy_into(copier, l, r, sibling));
                if kept.is_ok()
                    && let (Some(local), Some(remote)) = (sig(l, sibling), sig(r, sibling))
                {
                    manifest.0.insert(sibling.clone(), Synced { local, remote });
                }
                kept.and_then(|()| {
                    if *local_wins {
                        copy_into(copier, l, r, name).map(|()| true)
                    } else {
                        // Only over the local version just kept as the sibling.
                        replace_local(copier, l, r, name, |now| now == before_l)
                    }
                })
            }
        };
        match done {
            Err(e) => failed.push((name.clone(), e)),
            // The local save changed during the copy: left for the next sync, a conflict then.
            Ok(false) => {}
            Ok(true) => {
                let (local, remote) = match action {
                    Action::Nothing(_) => (before_l, before_r),
                    Action::Push(_)
                    | Action::Conflict {
                        local_wins: true, ..
                    } => (before_l, sig(r, name)),
                    Action::Pull(_)
                    | Action::Conflict {
                        local_wins: false, ..
                    } => (sig(l, name), before_r),
                };
                if let (Some(local), Some(remote)) = (local, remote) {
                    manifest.0.insert(name.clone(), Synced { local, remote });
                }
            }
        }
    }
    failed
}

/// Does the whole [`plan`] of `local` and `remote` with `copier` and asks for the download of the
/// placeholders, which a later sync pulls; the manifest file `manifest` is written only when it
/// changes. The saves that failed, with their errors (the manifest's own under its file name).
pub fn sync(
    local: &Path,
    remote: &Path,
    manifest: &Path,
    copier: &dyn Copier,
) -> Vec<(String, io::Error)> {
    let mut m = Manifest::load(manifest);
    let was = m.clone();
    let actions = plan(local, remote, &m);
    let mut failed = apply(&actions, local, remote, copier, &mut m);
    for name in placeholders(remote) {
        copier.download(&remote.join(name));
    }
    if m != was
        && let Err(e) = m.save(manifest)
    {
        failed.push((manifest.display().to_string(), e));
    }
    failed
}

/// What runs after each save is written; none until [`on_save`].
static ON_SAVE: OnceLock<fn()> = OnceLock::new();

/// Makes `hook` run after each save is written, on the game's thread: it must return at once. Only
/// the first hook is kept.
pub fn on_save(hook: fn()) {
    let _ = ON_SAVE.set(hook);
}

/// A save was written.
pub(crate) fn saved() {
    if let Some(hook) = ON_SAVE.get() {
        hook();
    }
}

fn copy_into(copier: &dyn Copier, from: &Path, to: &Path, name: &str) -> io::Result<()> {
    fs::create_dir_all(to)?;
    copier.copy(&from.join(name), &to.join(name))
}

/// Copies `remote/name` into a hidden file beside `local/name`, then puts it in place only if
/// `keep` accepts what `local/name` looks like now (the copy can wait for a download, during which
/// the player may save); otherwise drops it. Whether it was put in place.
fn replace_local(
    copier: &dyn Copier,
    local: &Path,
    remote: &Path,
    name: &str,
    keep: impl Fn(Option<Sig>) -> bool,
) -> io::Result<bool> {
    fs::create_dir_all(local)?;
    let tmp = local.join(format!(".{name}.pull"));
    copier.copy(&remote.join(name), &tmp)?;
    let now = fs::metadata(local.join(name)).ok().map(|m| sig_of(&m));
    if keep(now) {
        fs::rename(&tmp, local.join(name))?;
        Ok(true)
    } else {
        fs::remove_file(&tmp)?;
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::TempDir;
    use std::time::Duration;

    struct Pair {
        _root: TempDir,
        l: std::path::PathBuf,
        r: std::path::PathBuf,
    }

    fn pair() -> Pair {
        let root = TempDir::new("savesync");
        let (l, r) = (root.0.join("local"), root.0.join("remote"));
        fs::create_dir_all(&l).unwrap();
        fs::create_dir_all(&r).unwrap();
        Pair { _root: root, l, r }
    }

    /// Writes `body` as `dir/name`, dated `secs` seconds after 1970.
    fn put(dir: &Path, name: &str, body: &str, secs: u64) {
        let path = dir.join(name);
        fs::write(&path, body).unwrap();
        let t = UNIX_EPOCH + Duration::from_secs(secs);
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    fn run(p: &Pair, m: &mut Manifest) -> Vec<Action> {
        let actions = plan(&p.l, &p.r, m);
        assert!(apply(&actions, &p.l, &p.r, &StdCopier, m).is_empty());
        actions
    }

    fn text(dir: &Path, name: &str) -> String {
        fs::read_to_string(dir.join(name)).unwrap()
    }

    #[test]
    fn first_sync_pushes_and_pulls() {
        let p = pair();
        put(&p.l, "Zoo été.zoo", "mine", 1000);
        put(&p.r, "Other.zoo", "theirs", 2000);
        let mut m = Manifest::default();
        let actions = run(&p, &mut m);
        assert_eq!(
            actions,
            [
                Action::Pull("Other.zoo".into()),
                Action::Push("Zoo été.zoo".into())
            ]
        );
        assert_eq!(text(&p.r, "Zoo été.zoo"), "mine");
        assert_eq!(text(&p.l, "Other.zoo"), "theirs");
        assert_eq!(m.0.len(), 2);
        // A second run has nothing to do.
        assert!(
            run(&p, &mut m)
                .iter()
                .all(|a| matches!(a, Action::Nothing(_)))
        );
    }

    #[test]
    fn first_sync_identical_files_are_not_a_conflict() {
        let p = pair();
        put(&p.l, "A.zoo", "same", 1000);
        put(&p.r, "A.zoo", "same", 2000);
        let actions = run(&p, &mut Manifest::default());
        assert_eq!(actions, [Action::Nothing("A.zoo".into())]);
        assert_eq!(scan(&p.l).len() + scan(&p.r).len(), 2);
    }

    #[test]
    fn later_change_on_one_side_is_copied_over() {
        let p = pair();
        put(&p.l, "A.zoo", "v1", 1000);
        let mut m = Manifest::default();
        run(&p, &mut m);
        put(&p.l, "A.zoo", "version two", 3000);
        assert_eq!(run(&p, &mut m), [Action::Push("A.zoo".into())]);
        assert_eq!(text(&p.r, "A.zoo"), "version two");
        put(&p.r, "A.zoo", "from the other device", 5000);
        assert_eq!(run(&p, &mut m), [Action::Pull("A.zoo".into())]);
        assert_eq!(text(&p.l, "A.zoo"), "from the other device");
    }

    #[test]
    fn conflict_newest_keeps_the_name() {
        // 2024-03-05 14:07:00 UTC
        let (old, newer) = (1_709_647_620, 1_709_700_000);
        for local_newer in [true, false] {
            let p = pair();
            put(&p.l, "A b.zoo", "base", 1000);
            let mut m = Manifest::default();
            run(&p, &mut m);
            let (lt, rt) = if local_newer {
                (newer, old)
            } else {
                (old, newer)
            };
            put(&p.l, "A b.zoo", "local edit", lt);
            put(&p.r, "A b.zoo", "remote edit", rt);
            let actions = run(&p, &mut m);
            let sibling = "A b (conflict 2024-03-05 14.07).zoo";
            let want = Action::Conflict {
                name: "A b.zoo".into(),
                sibling: sibling.into(),
                local_wins: local_newer,
            };
            assert_eq!(actions, [want]);
            let (win, lose) = if local_newer {
                ("local edit", "remote edit")
            } else {
                ("remote edit", "local edit")
            };
            assert_eq!(text(&p.l, "A b.zoo"), win);
            assert_eq!(text(&p.r, "A b.zoo"), win);
            assert_eq!(text(&p.l, sibling), lose);
            assert_eq!(text(&p.r, sibling), lose);
            // Both are noted: the next sync has nothing to do.
            assert!(
                run(&p, &mut m)
                    .iter()
                    .all(|a| matches!(a, Action::Nothing(_)))
            );
        }
    }

    #[test]
    fn conflict_name_avoids_a_taken_one() {
        let taken = BTreeSet::from(["A (conflict 1970-01-01 00.00).zoo".to_string()]);
        assert_eq!(
            sibling_name("A.zoo", 0, &taken),
            "A (conflict 1970-01-01 00.00 2).zoo"
        );
        assert_eq!(
            sibling_name("A.zoo", 951_782_400 + 86399, &BTreeSet::new()),
            "A (conflict 2000-02-29 23.59).zoo"
        );
    }

    #[test]
    fn first_sync_with_different_files_is_a_conflict() {
        let p = pair();
        put(&p.l, "A.zoo", "x", 1000);
        put(&p.r, "A.zoo", "yy", 2000);
        let actions = run(&p, &mut Manifest::default());
        assert!(matches!(
            &actions[0],
            Action::Conflict {
                local_wins: false,
                ..
            }
        ));
        assert_eq!(text(&p.l, "A.zoo"), "yy");
    }

    #[test]
    fn deletions_are_never_copied() {
        let p = pair();
        put(&p.l, "A.zoo", "1", 1000);
        put(&p.l, "B.zoo", "2", 1000);
        let mut m = Manifest::default();
        run(&p, &mut m);
        fs::remove_file(p.l.join("A.zoo")).unwrap();
        fs::remove_file(p.r.join("B.zoo")).unwrap();
        let actions = run(&p, &mut m);
        assert!(actions.iter().all(|a| matches!(a, Action::Nothing(_))));
        assert!(p.r.join("A.zoo").exists() && p.l.join("B.zoo").exists());
        assert!(!p.l.join("A.zoo").exists() && !p.r.join("B.zoo").exists());
    }

    #[test]
    fn hidden_and_other_files_are_ignored_and_a_placeholder_only_waits() {
        let p = pair();
        put(&p.r, ".Cloud.zoo.icloud", "x", 1);
        put(&p.r, ".hidden.zoo", "x", 1);
        put(&p.r, "notes.txt", "x", 1);
        put(&p.r, "Real.ZOO", "x", 1);
        assert_eq!(
            plan(&p.l, &p.r, &Manifest::default()),
            [
                Action::Nothing("Cloud.zoo".into()),
                Action::Pull("Real.ZOO".into())
            ]
        );
    }

    #[test]
    fn missing_folders_and_failures_do_not_stop_the_run() {
        let p = pair();
        put(&p.l, "A.zoo", "a", 1);
        put(&p.l, "B.zoo", "b", 1);
        let remote = p.r.join("new");
        let actions = plan(&p.l, &remote, &Manifest::default());
        let mut m = Manifest::default();
        assert!(apply(&actions, &p.l, &remote, &StdCopier, &mut m).is_empty());
        assert_eq!(text(&remote, "B.zoo"), "b");

        struct Bad;
        impl Copier for Bad {
            fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
                if from.ends_with("A.zoo") {
                    Err(io::Error::other("no"))
                } else {
                    StdCopier.copy(from, to)
                }
            }
        }
        let (p, mut m) = (pair(), Manifest::default());
        put(&p.l, "A.zoo", "a", 1);
        put(&p.l, "B.zoo", "b", 1);
        let failed = apply(&plan(&p.l, &p.r, &m), &p.l, &p.r, &Bad, &mut m);
        assert_eq!(failed.len(), 1);
        assert!(m.0.contains_key("B.zoo") && !m.0.contains_key("A.zoo"));
    }

    #[test]
    fn manifest_round_trips_and_skips_bad_lines() {
        let dir = TempDir::new("savesync-manifest");
        let file = dir.0.join("sync.txt");
        assert_eq!(Manifest::load(&file), Manifest::default());
        let s = |size, mtime| Sig { size, mtime };
        let m = Manifest(BTreeMap::from([
            (
                "Zoo été (2).zoo".to_string(),
                Synced {
                    local: s(1, 2),
                    remote: s(3, 4),
                },
            ),
            (
                "B.zoo".to_string(),
                Synced {
                    local: s(0, 0),
                    remote: s(u64::MAX, 7),
                },
            ),
        ]));
        m.save(&file).unwrap();
        assert_eq!(Manifest::load(&file), m);
        fs::write(
            &file,
            "1 2 3 4\tA.zoo\nnonsense\n1 2 3\tB.zoo\n-1 2 3 4\tC.zoo\n1 2 3 4\t\n",
        )
        .unwrap();
        assert_eq!(
            Manifest::load(&file).0.keys().collect::<Vec<_>>(),
            ["A.zoo"]
        );
    }

    #[test]
    fn placeholder_blocks_a_push() {
        let p = pair();
        put(&p.l, "A.zoo", "v1", 1000);
        put(&p.r, ".A.zoo.icloud", "", 1000);
        let plan = plan(&p.l, &p.r, &Manifest::default());
        assert_eq!(plan, [Action::Nothing("A.zoo".into())]);
    }

    #[test]
    fn edit_during_copy_is_synced_again() {
        struct Racy(std::path::PathBuf);
        impl Copier for Racy {
            fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
                StdCopier.copy(from, to)?;
                if from.starts_with(&self.0) {
                    put(&self.0, "A.zoo", "racing edit", 9000);
                }
                Ok(())
            }
        }
        let p = pair();
        put(&p.l, "A.zoo", "v1", 1000);
        let mut m = Manifest::default();
        let a = plan(&p.l, &p.r, &m);
        assert!(apply(&a, &p.l, &p.r, &Racy(p.l.clone()), &mut m).is_empty());
        assert_eq!(plan(&p.l, &p.r, &m), [Action::Push("A.zoo".into())]);
    }

    /// Saves `local/A.zoo` while it reads `remote/A.zoo` (the read can wait for a download).
    struct SavesDuringPull(std::path::PathBuf);

    impl Copier for SavesDuringPull {
        fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
            if from.ends_with("remote/A.zoo") {
                put(&self.0, "A.zoo", "saved meanwhile", 9000);
            }
            StdCopier.copy(from, to)
        }
    }

    #[test]
    fn save_during_a_pull_is_kept_and_becomes_a_conflict() {
        // A pull, then the remote winning a conflict: neither replaces the newer local save.
        for local_moved in [false, true] {
            let (p, mut m) = (pair(), Manifest::default());
            put(&p.l, "A.zoo", "v1", 1000);
            run(&p, &mut m);
            let was = m.clone();
            if local_moved {
                put(&p.l, "A.zoo", "v2", 1500);
            }
            put(&p.r, "A.zoo", "theirs", 2000);
            let a = plan(&p.l, &p.r, &m);
            let copier = SavesDuringPull(p.l.clone());
            assert!(apply(&a, &p.l, &p.r, &copier, &mut m).is_empty());
            assert_eq!(text(&p.l, "A.zoo"), "saved meanwhile");
            assert_eq!(m.0["A.zoo"], was.0["A.zoo"]);
            // The dropped copy is gone.
            let mut names = fs::read_dir(&p.l).unwrap().flatten().map(|e| e.file_name());
            assert!(!names.any(|n| n.to_string_lossy().starts_with('.')));
            let next = plan(&p.l, &p.r, &m);
            let want = |a: &Action| matches!(a, Action::Conflict { name, local_wins: true, .. } if name == "A.zoo");
            assert!(next.last().is_some_and(want), "{next:?}");
        }
    }

    #[test]
    fn conflict_copy_name_avoids_both_folders_and_the_plan() {
        let p = pair();
        // Both conflicts get the same minute; the remote already has a save of that name.
        for n in ["A.zoo", "B.zoo"] {
            put(&p.l, n, "x", 1_709_647_620);
            put(&p.r, n, "yy", 1_709_700_000);
        }
        put(&p.r, "A (conflict 2024-03-05 14.07).zoo", "other", 5);
        let mut m = Manifest::default();
        let names: Vec<String> = plan(&p.l, &p.r, &m)
            .into_iter()
            .filter_map(|a| {
                if let Action::Conflict { sibling, .. } = a {
                    Some(sibling)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            names,
            [
                "A (conflict 2024-03-05 14.07 2).zoo",
                "B (conflict 2024-03-05 14.07).zoo"
            ]
        );
        run(&p, &mut m);
        assert_eq!(text(&p.l, "A (conflict 2024-03-05 14.07).zoo"), "other");
    }

    /// Copies with [`StdCopier`] and notes what it copied and what it was asked to download;
    /// `fail` names a save it refuses.
    #[derive(Default)]
    struct Fake {
        copied: std::cell::RefCell<Vec<String>>,
        downloads: std::cell::RefCell<Vec<std::path::PathBuf>>,
        fail: &'static str,
    }

    impl Copier for Fake {
        fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
            let name = from.file_name().unwrap().to_string_lossy().into_owned();
            if name == self.fail {
                return Err(io::Error::other("refused"));
            }
            self.copied.borrow_mut().push(name);
            StdCopier.copy(from, to)
        }

        fn download(&self, path: &Path) {
            self.downloads.borrow_mut().push(path.to_path_buf());
        }
    }

    #[test]
    fn sync_pushes_pulls_and_notes_them() {
        let p = pair();
        let file = p.l.with_file_name("sync.txt");
        put(&p.l, "Mine.zoo", "mine", 1000);
        put(&p.l, "Same.zoo", "same", 1000);
        put(&p.r, "Same.zoo", "same", 2000);
        put(&p.r, "Theirs.zoo", "theirs", 1500);
        let fake = Fake::default();
        assert!(sync(&p.l, &p.r, &file, &fake).is_empty());
        assert_eq!(*fake.copied.borrow(), ["Mine.zoo", "Theirs.zoo"]);
        assert_eq!(text(&p.r, "Mine.zoo"), "mine");
        assert_eq!(text(&p.l, "Theirs.zoo"), "theirs");
        // The pulled save keeps its date.
        assert_eq!(scan(&p.l)["Theirs.zoo"].mtime, 1500);
        let noted = Manifest::load(&file);
        let names = ["Mine.zoo", "Same.zoo", "Theirs.zoo"];
        assert_eq!(noted.0.keys().collect::<Vec<_>>(), names);
        // Nothing new: no copy, and the manifest is not written again (it keeps an old date).
        let body = fs::read_to_string(&file).unwrap();
        put(file.parent().unwrap(), "sync.txt", &body, 5);
        let again = Fake::default();
        assert!(sync(&p.l, &p.r, &file, &again).is_empty());
        assert!(again.copied.borrow().is_empty());
        let date = fs::metadata(&file).unwrap().modified().unwrap();
        assert_eq!(date, UNIX_EPOCH + Duration::from_secs(5));
        // A later save on either side is copied over the other.
        put(&p.l, "Mine.zoo", "mine, later", 3000);
        put(&p.r, "Theirs.zoo", "theirs, later", 3000);
        assert!(sync(&p.l, &p.r, &file, &again).is_empty());
        assert_eq!(*again.copied.borrow(), ["Mine.zoo", "Theirs.zoo"]);
        assert_eq!(text(&p.r, "Mine.zoo"), "mine, later");
        assert_eq!(text(&p.l, "Theirs.zoo"), "theirs, later");
    }

    #[test]
    fn sync_conflict_keeps_both_versions_on_both_sides() {
        let sibling = "Both (conflict 1970-01-01 00.16).zoo";
        for local_newer in [true, false] {
            let p = pair();
            let file = p.l.with_file_name("sync.txt");
            let (lt, rt) = if local_newer {
                (2000, 1000)
            } else {
                (1000, 2000)
            };
            put(&p.l, "Both.zoo", "local", lt);
            put(&p.r, "Both.zoo", "remote", rt);
            let fake = Fake::default();
            assert!(sync(&p.l, &p.r, &file, &fake).is_empty());
            let (win, lose) = if local_newer {
                ("local", "remote")
            } else {
                ("remote", "local")
            };
            for dir in [&p.l, &p.r] {
                assert_eq!(text(dir, "Both.zoo"), win);
                assert_eq!(text(dir, sibling), lose);
            }
            let noted = Manifest::load(&file);
            assert_eq!(noted.0.keys().collect::<Vec<_>>(), [sibling, "Both.zoo"]);
            let again = Fake::default();
            assert!(sync(&p.l, &p.r, &file, &again).is_empty());
            assert!(again.copied.borrow().is_empty(), "{local_newer}");
        }
    }

    #[test]
    fn sync_asks_for_a_placeholder_and_pulls_it_once_downloaded() {
        let p = pair();
        let file = p.l.with_file_name("sync.txt");
        put(&p.l, "A.zoo", "old", 1000);
        put(&p.r, ".A.zoo.icloud", "", 1);
        put(&p.r, ".New.zoo.icloud", "", 1);
        let fake = Fake::default();
        assert!(sync(&p.l, &p.r, &file, &fake).is_empty());
        // Nothing is copied over or from a save not downloaded yet; both are asked for.
        assert!(fake.copied.borrow().is_empty());
        let asked = [p.r.join("A.zoo"), p.r.join("New.zoo")];
        assert_eq!(*fake.downloads.borrow(), asked);
        assert_eq!(text(&p.l, "A.zoo"), "old");
        assert!(!p.l.join("New.zoo").exists());
        // Downloaded: the next sync pulls the new save, and keeps both versions of the other.
        for n in ["A", "New"] {
            fs::remove_file(p.r.join(format!(".{n}.zoo.icloud"))).unwrap();
            put(&p.r, &format!("{n}.zoo"), "theirs", 2000);
        }
        let again = Fake::default();
        assert!(sync(&p.l, &p.r, &file, &again).is_empty());
        assert!(again.downloads.borrow().is_empty());
        assert_eq!(text(&p.l, "New.zoo"), "theirs");
        assert_eq!(text(&p.l, "A.zoo"), "theirs");
        assert_eq!(text(&p.l, "A (conflict 1970-01-01 00.16).zoo"), "old");
    }

    #[test]
    fn sync_failures_are_returned_and_the_rest_goes_on() {
        let p = pair();
        let file = p.l.with_file_name("sync.txt");
        put(&p.l, "A.zoo", "a", 1);
        put(&p.l, "B.zoo", "b", 1);
        let fake = Fake {
            fail: "A.zoo",
            ..Fake::default()
        };
        let failed = sync(&p.l, &p.r, &file, &fake);
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].0, "A.zoo");
        assert_eq!(
            Manifest::load(&file).0.keys().collect::<Vec<_>>(),
            ["B.zoo"]
        );
        // A manifest that cannot be written: the copies are made, the error is returned.
        let dir = p.l.with_file_name("dir");
        fs::create_dir_all(dir.join("x")).unwrap();
        let failed = sync(&p.l, &p.r, &dir, &Fake::default());
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].0, dir.display().to_string());
        assert_eq!(text(&p.r, "A.zoo"), "a");
        // No local folder yet: the saves of the other side are pulled into a new one.
        let none = p.l.join("missing");
        assert!(sync(&none, &p.r, &file, &Fake::default()).is_empty());
        assert_eq!(text(&none, "A.zoo"), "a");
    }

    #[test]
    fn a_written_save_runs_the_hook() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        fn hook() {
            RUNS.fetch_add(1, Ordering::SeqCst);
        }
        let before = RUNS.load(Ordering::SeqCst);
        on_save(hook);
        on_save(|| panic!("only the first hook is kept"));
        saved();
        assert!(RUNS.load(Ordering::SeqCst) > before);
    }
}
