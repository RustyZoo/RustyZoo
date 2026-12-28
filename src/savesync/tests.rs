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
/// `fail` names a save it refuses. `versions` are the unresolved conflict versions (save, body,
/// date), each dropped once written; after `stop` of them, it fails.
#[derive(Default)]
struct Fake {
    copied: std::cell::RefCell<Vec<String>>,
    downloads: std::cell::RefCell<Vec<std::path::PathBuf>>,
    fail: &'static str,
    versions: std::cell::RefCell<Vec<(&'static str, &'static str, u64)>>,
    stop: Option<usize>,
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

    fn versions(&self, path: &Path) -> usize {
        let name = path.file_name().unwrap().to_string_lossy();
        self.versions
            .borrow()
            .iter()
            .filter(|v| v.0 == name)
            .count()
    }

    fn conflicts(&self, path: &Path, to: &Path) -> (usize, io::Result<()>) {
        let name = path.file_name().unwrap().to_string_lossy();
        let mut versions = self.versions.borrow_mut();
        let mut written = 0;
        while let Some(i) = versions.iter().position(|v| v.0 == name) {
            if self.stop == Some(written) {
                return (written, Err(io::Error::other("refused")));
            }
            let (_, body, secs) = versions.remove(i);
            let file = numbered(to, written);
            put(
                to.parent().unwrap(),
                &file.file_name().unwrap().to_string_lossy(),
                body,
                secs,
            );
            written += 1;
        }
        (written, Ok(()))
    }
}

/// `to` followed by `i`: the file of the `i`th version of [`Copier::conflicts`].
fn numbered(to: &Path, i: usize) -> std::path::PathBuf {
    let mut path = to.as_os_str().to_owned();
    path.push(i.to_string());
    std::path::PathBuf::from(path)
}

#[test]
fn sync_keeps_a_version_left_by_an_interrupted_sync() {
    let p = pair();
    let file = p.l.with_file_name("sync.txt");
    put(&p.l, "A.zoo", "mine", 1000);
    assert!(sync(&p.l, &p.r, &file, &Fake::default()).is_empty());
    // Left by a sync stopped after a version was resolved, before its rename.
    put(&p.l, ".A.zoo.version0", "orphan", 3600);
    put(&p.r, "A.zoo", "winner", 7200);
    let fake = Fake {
        versions: vec![("A.zoo", "other", 60)].into(),
        ..Fake::default()
    };
    assert!(sync(&p.l, &p.r, &file, &fake).is_empty());
    assert_eq!(text(&p.l, "A (conflict 1970-01-01 01.00).zoo"), "orphan");
    assert_eq!(text(&p.l, "A (conflict 1970-01-01 00.01).zoo"), "other");
    assert_eq!(text(&p.l, "A.zoo"), "winner");
    assert_eq!(fs::read_dir(&p.l).unwrap().count(), 3);
}

#[test]
fn sync_keeps_the_conflict_versions_of_a_pulled_save() {
    let p = pair();
    let file = p.l.with_file_name("sync.txt");
    put(&p.l, "A.zoo", "mine", 1000);
    put(&p.l, "B.zoo", "b", 1000);
    assert!(sync(&p.l, &p.r, &file, &Fake::default()).is_empty());
    // Another device's save won in iCloud; this device's and a third one are hidden versions.
    put(&p.r, "A.zoo", "winner", 7200);
    let fake = Fake {
        versions: vec![
            ("A.zoo", "mine", 3600),
            ("A.zoo", "third", 3610),
            ("Z.zoo", "not synced", 3600),
        ]
        .into(),
        ..Fake::default()
    };
    assert!(sync(&p.l, &p.r, &file, &fake).is_empty());
    assert_eq!(text(&p.l, "A.zoo"), "winner");
    assert_eq!(text(&p.l, "A (conflict 1970-01-01 01.00).zoo"), "mine");
    assert_eq!(text(&p.l, "A (conflict 1970-01-01 01.00 2).zoo"), "third");
    assert_eq!(
        scan(&p.l)["A (conflict 1970-01-01 01.00 2).zoo"].mtime,
        3610
    );
    // Resolved; only the versions of a synced save are looked at; no hidden file is left.
    assert_eq!(*fake.versions.borrow(), [("Z.zoo", "not synced", 3600)]);
    assert_eq!(fs::read_dir(&p.l).unwrap().count(), 4);
    // The next sync pushes them.
    assert!(sync(&p.l, &p.r, &file, &Fake::default()).is_empty());
    assert_eq!(text(&p.r, "A (conflict 1970-01-01 01.00 2).zoo"), "third");
    assert_eq!(scan(&p.r).len(), 4);
}

#[test]
fn sync_keeps_the_conflict_versions_of_a_save_it_does_not_pull() {
    let p = pair();
    let file = p.l.with_file_name("sync.txt");
    put(&p.l, "A.zoo", "mine", 1000);
    put(&p.l, "B.zoo", "b", 1000);
    put(&p.l, "C.zoo", "c", 1000);
    assert!(sync(&p.l, &p.r, &file, &Fake::default()).is_empty());
    // A is unchanged, B is pushed; both have a version left by another device.
    put(&p.l, "B.zoo", "mine again", 2000);
    let fake = Fake {
        versions: vec![("A.zoo", "other a", 60), ("B.zoo", "other b", 120)].into(),
        ..Fake::default()
    };
    assert!(sync(&p.l, &p.r, &file, &fake).is_empty());
    assert!(fake.versions.borrow().is_empty());
    assert_eq!(text(&p.l, "A (conflict 1970-01-01 00.01).zoo"), "other a");
    assert_eq!(text(&p.l, "B (conflict 1970-01-01 00.02).zoo"), "other b");
    assert_eq!(text(&p.r, "B.zoo"), "mine again");
    // A save without version gets no hidden file; the kept ones are pushed next time.
    assert_eq!(fs::read_dir(&p.l).unwrap().count(), 5);
    assert!(sync(&p.l, &p.r, &file, &Fake::default()).is_empty());
    assert_eq!(text(&p.r, "A (conflict 1970-01-01 00.01).zoo"), "other a");
}

#[test]
fn sync_keeps_the_conflict_versions_before_a_conflict_and_retries_a_failure() {
    let p = pair();
    let file = p.l.with_file_name("sync.txt");
    put(&p.l, "A.zoo", "local", 3600);
    put(&p.r, "A.zoo", "remote", 7200);
    let fake = Fake {
        versions: vec![("A.zoo", "v1", 3600), ("A.zoo", "v2", 60)].into(),
        stop: Some(1),
        ..Fake::default()
    };
    // The first version is kept, then a failure: nothing else is done and it is returned.
    let failed = sync(&p.l, &p.r, &file, &fake);
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].0, "A.zoo");
    assert_eq!(text(&p.l, "A.zoo"), "local");
    // The conflict's own copy keeps the plain name.
    assert_eq!(text(&p.l, "A (conflict 1970-01-01 01.00 2).zoo"), "v1");
    assert!(fake.copied.borrow().is_empty());
    // Next time: the other version, then the conflict.
    let again = Fake {
        versions: fake.versions.take().into(),
        ..Fake::default()
    };
    assert!(sync(&p.l, &p.r, &file, &again).is_empty());
    assert!(again.versions.borrow().is_empty());
    assert_eq!(text(&p.l, "A (conflict 1970-01-01 00.01).zoo"), "v2");
    assert_eq!(text(&p.l, "A.zoo"), "remote");
    assert_eq!(text(&p.l, "A (conflict 1970-01-01 01.00).zoo"), "local");
    assert_eq!(text(&p.r, "A (conflict 1970-01-01 01.00).zoo"), "local");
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

#[test]
fn review_a_version_left_by_an_interrupted_unpulled_sync_is_kept() {
    let p = pair();
    let file = p.l.with_file_name("sync.txt");
    put(&p.l, "A.zoo", "mine", 1000);
    assert!(sync(&p.l, &p.r, &file, &Fake::default()).is_empty());
    // Left by a sync killed after the shim resolved A's version, before its rename.
    put(&p.l, ".A.zoo.version0", "orphan", 60);
    assert!(sync(&p.l, &p.r, &file, &Fake::default()).is_empty());
    assert_eq!(text(&p.l, "A (conflict 1970-01-01 00.01).zoo"), "orphan");
}

#[test]
fn names_that_differ_only_in_case_are_never_copied_over_each_other() {
    let p = pair();
    put(&p.l, "Zoo.zoo", "mine", 1000);
    put(&p.r, "zoo.zoo", "theirs", 2000);
    put(&p.r, "Other.zoo", "other", 3000);
    let mut m = Manifest::default();
    let actions = run(&p, &mut m);
    assert_eq!(
        actions,
        [
            Action::Pull("Other.zoo".into()),
            Action::Clash("Zoo.zoo".into()),
            Action::Clash("zoo.zoo".into())
        ]
    );
    assert_eq!(text(&p.l, "Zoo.zoo"), "mine");
    assert_eq!(text(&p.r, "zoo.zoo"), "theirs");
    assert_eq!(scan(&p.l).len() + scan(&p.r).len(), 4);
    // Noted nowhere, and still a clash at the next sync.
    assert_eq!(m.0.len(), 1);
    assert_eq!(plan(&p.l, &p.r, &m).len(), 3);
    // A save that iCloud has not downloaded counts as a name of its side.
    put(&p.r, ".Zed.zoo.icloud", "", 1);
    put(&p.l, "ZED.ZOO", "mine", 1);
    assert!(plan(&p.l, &p.r, &m).contains(&Action::Clash("ZED.ZOO".into())));
}

#[test]
fn a_conflict_name_is_never_one_that_differs_only_in_case_from_a_save() {
    let p = pair();
    put(&p.l, "A.zoo", "mine", 1000);
    put(&p.r, "A.zoo", "theirs", 2000);
    put(&p.r, "a (CONFLICT 1970-01-01 00.16).zoo", "x", 3000);
    let actions = plan(&p.l, &p.r, &Manifest::default());
    let sibling = actions.iter().find_map(|a| match a {
        Action::Conflict { sibling, .. } => Some(sibling.as_str()),
        _ => None,
    });
    assert_eq!(sibling, Some("A (conflict 1970-01-01 00.16 2).zoo"));
}
