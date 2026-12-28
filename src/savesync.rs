//! Portable planner for mirroring the saved games (`.zoo`) with a synced folder (the iCloud
//! container of iOS and of the Mac App Store build): what to push, pull or keep as a conflict, from
//! the two folders and a small manifest of what the last sync left. Plain files only; nothing is
//! ever deleted. Those builds run [`sync`] after each save ([`on_save`]) and when iCloud answers.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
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
    /// Two saves of one name but for its letter case, one on each side: a file system that ignores
    /// the case holds only one of them, so copying either would replace the other. Nothing is
    /// copied; they stay as they are, with a warning.
    Clash(String),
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
    let mut folded: BTreeMap<String, usize> = BTreeMap::new();
    for name in &names {
        *folded.entry(name.to_lowercase()).or_default() += 1;
    }
    let mut taken: BTreeSet<String> = names.iter().map(|n| (*n).clone()).collect();
    let mut actions = Vec::new();
    for name in names {
        if folded[&name.to_lowercase()] > 1 {
            actions.push(Action::Clash(name.clone()));
            continue;
        }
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
        // The case of a name is not told apart by every file system.
        let lower = name.to_lowercase();
        if !taken.iter().any(|t| t.to_lowercase() == lower) {
            return name;
        }
        n += 1;
    }
}

/// The date of a day count since 1970-01-01.
pub(crate) fn civil(days: u64) -> (u64, u64, u64) {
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

/// How one file is copied between the two folders; the iCloud builds replace it with a coordinated
/// copy.
pub trait Copier {
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()>;

    /// Asks for the download of `path`, a save the synced folder lists but has not downloaded
    /// (a placeholder); a later sync copies it. Plain folders have none: nothing to do.
    fn download(&self, _path: &Path) {}

    /// Why the last upload of `path`, a save of the synced folder, failed, if it did. Plain
    /// folders upload nothing: no failure.
    fn uploaded(&self, _path: &Path) -> io::Result<()> {
        Ok(())
    }

    /// How many unresolved conflict versions iCloud keeps of `path`, a save of the synced folder:
    /// a cheap look, before [`Copier::conflicts`] copies them. Plain folders keep no versions:
    /// none.
    fn versions(&self, _path: &Path) -> usize {
        0
    }

    /// Copies each version of `path`, a save of the synced folder, that iCloud keeps as an
    /// unresolved conflict to `to` followed by 0, 1... dated as the version, and marks it
    /// resolved: how many files were written, and the error that stopped it. Plain folders keep
    /// no versions: none.
    fn conflicts(&self, _path: &Path, _to: &Path) -> (usize, io::Result<()>) {
        (0, Ok(()))
    }
}

/// Keeps each unresolved conflict version of `remote/name` as a conflict save of `local`, named
/// as a conflict's sibling after the version's date (never `planned`); the next sync pushes it.
/// The version files left by a sync stopped before their rename are kept first: the copier
/// writes over them. The versions kept before a failure stay; the failure is returned.
fn keep_versions(
    copier: &dyn Copier,
    (local, remote): (&Path, &Path),
    name: &str,
    planned: Option<&String>,
) -> io::Result<()> {
    fs::create_dir_all(local)?;
    let prefix = format!(".{name}.version");
    rename_versions((local, remote), name, planned, &prefix)?;
    let (count, done) = copier.conflicts(&remote.join(name), &local.join(&prefix));
    if count > 0 {
        rename_versions((local, remote), name, planned, &prefix)?;
    }
    done
}

/// [`keep_versions`] for a save the plan does not pull, only when the container has versions of it.
/// The version files left by a sync stopped before their rename are kept first.
fn unpulled(copier: &dyn Copier, dirs: (&Path, &Path), name: &str) -> io::Result<()> {
    let prefix = format!(".{name}.version");
    rename_versions(dirs, name, None, &prefix)?;
    if copier.versions(&dirs.1.join(name)) == 0 {
        return Ok(());
    }
    keep_versions(copier, dirs, name, None)
}

/// Renames each `local/<prefix><i>` file of [`Copier::conflicts`], in order, to a conflict
/// sibling of `name` named after its date.
fn rename_versions(
    (local, remote): (&Path, &Path),
    name: &str,
    planned: Option<&String>,
    prefix: &str,
) -> io::Result<()> {
    let mut files: Vec<(u64, PathBuf)> = fs::read_dir(local)?
        .filter_map(|e| {
            let e = e.ok()?;
            let i = e.file_name().to_str()?.strip_prefix(prefix)?.parse().ok()?;
            Some((i, e.path()))
        })
        .collect();
    if files.is_empty() {
        return Ok(());
    }
    files.sort();
    let mut taken: BTreeSet<String> = scan(local).into_keys().collect();
    taken.extend(scan(remote).into_keys().chain(placeholders(remote)));
    taken.extend(planned.cloned());
    for (_, file) in files {
        let mtime = sig_of(&fs::metadata(&file)?).mtime;
        let sibling = sibling_name(name, mtime, &taken);
        fs::rename(&file, local.join(&sibling))?;
        taken.insert(sibling);
    }
    Ok(())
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
            Action::Nothing(n) | Action::Push(n) | Action::Pull(n) | Action::Clash(n) => n,
            Action::Conflict { name, .. } => name,
        };
        // What the sources look like before they are copied: a save written during the copy
        // then differs from what is noted, and is synced again next time.
        let sig = |d: &Path, n: &str| fs::metadata(d.join(n)).ok().map(|m| sig_of(&m));
        let (before_l, before_r) = (sig(l, name), sig(r, name));
        let done = match action {
            Action::Clash(n) => {
                crate::sayln!(
                    "rustyzoo: warning: {n} is on both sides under names that differ in case"
                );
                Ok(false)
            }
            // The container's save stays as it is, but its versions are kept: once this device's
            // save is the one left, nothing else shows the others.
            Action::Nothing(n) => unpulled(copier, (l, r), n).map(|()| true),
            Action::Push(n) => unpulled(copier, (l, r), n)
                .and_then(|()| copy_into(copier, l, r, n))
                .map(|()| true),
            // A pull replaces only a local save that is absent or the one last synced. The
            // conflict versions of the container's save are kept first: once pulled, nothing
            // else shows them.
            Action::Pull(n) => keep_versions(copier, (l, r), n, None).and_then(|()| {
                let noted = manifest.0.get(n).map(|s| s.local);
                replace_local(copier, l, r, n, |now| now.is_none() || now == noted)
            }),
            Action::Conflict {
                name,
                sibling,
                local_wins,
            } => {
                // The conflict versions of the container's save are kept, the losing version
                // then gets its own name on both sides, and the winner's is copied over it.
                let loser = if *local_wins { r } else { l };
                let kept = keep_versions(copier, (l, r), name, Some(sibling));
                let kept = kept.and_then(|()| copier.copy(&loser.join(name), &l.join(sibling)));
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
                    Action::Nothing(_) | Action::Clash(_) => (before_l, before_r),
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
mod tests;
