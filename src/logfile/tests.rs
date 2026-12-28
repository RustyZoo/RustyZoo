use super::*;
use crate::fixtures::TempDir;

fn log(dir: &TempDir, home: &str) -> Log {
    Log::open(&dir.0, variants(home)).unwrap()
}

fn read(dir: &TempDir, name: &str) -> String {
    std::fs::read_to_string(dir.0.join(name)).unwrap()
}

#[test]
fn a_line_reaches_the_file_with_the_home_folder_replaced() {
    let dir = TempDir::new("logfile-line");
    let mut log = log(&dir, "/home/bob/");
    log.add(
        "rustyzoo: warning: /home/bob/.config/RustyZoo/zoo.ini: no",
        false,
    );
    log.add("in /HOME/BOB and /home/bobby and /home/bob", false);
    assert_eq!(
        read(&dir, NAME),
        "rustyzoo: warning: ~/.config/RustyZoo/zoo.ini: no\n\
        in ~ and /home/bobby and ~\n"
    );
    let dir = TempDir::new("logfile-windows");
    let mut log = self::log(&dir, r"C:\Users\Bob");
    log.add(
        r"c:\users\bob\AppData and C:/Users/Bob/x and Ünï C:\Users\Bobby",
        false,
    );
    assert_eq!(
        read(&dir, NAME),
        "~\\AppData and ~/x and Ünï C:\\Users\\Bobby\n"
    );
}

#[test]
fn a_home_folder_too_short_to_name_anyone_is_not_cut() {
    for home in ["", "/", "C:\\", "/a"] {
        assert!(variants(home).is_empty(), "{home:?}");
    }
    assert_eq!(redact("/ and /a/b", &[]), "/ and /a/b");
}

#[test]
fn the_second_start_keeps_the_first_log_as_old() {
    let dir = TempDir::new("logfile-old");
    log(&dir, "/x/home").add("first", false);
    log(&dir, "/x/home").add("second", false);
    assert_eq!(read(&dir, NAME), "second\n");
    assert_eq!(read(&dir, OLD), "first\n");
    log(&dir, "/x/home").add("third", false);
    assert_eq!(read(&dir, OLD), "second\n");
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 2);
}

#[test]
fn a_folder_that_cannot_be_written_gives_no_file() {
    let dir = TempDir::new("logfile-blocked");
    dir.write("file", b"x");
    // A folder below a file, and a folder that is read only.
    assert!(Log::open(&dir.0.join("file").join("sub"), Vec::new()).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let locked = dir.0.join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        // A user who may write anywhere (root) gets a file, which is no failure either.
        let opened = Log::open(&locked, Vec::new());
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(opened.is_err() || locked.join(NAME).exists());
    }
}

#[test]
fn the_file_stops_at_the_cap_with_one_last_line_and_keeps_room_for_a_panic() {
    let dir = TempDir::new("logfile-cap");
    let mut log = log(&dir, "/x/home");
    let line = "x".repeat(999);
    for _ in 0..2000 {
        log.add(&line, false);
    }
    log.add("panic: after", true);
    let text = read(&dir, NAME);
    assert!(text.len() as u64 <= CAP + PANIC_ROOM);
    assert!(text.len() as u64 > CAP - 2000);
    assert!(text.contains(&format!("{FULL}\n")));
    assert_eq!(text.matches(FULL).count(), 1);
    assert!(text.ends_with("panic: after\n"));
    // A flood of panics ends too.
    for _ in 0..200 {
        log.add(&"y".repeat(1000), true);
    }
    assert!(read(&dir, NAME).len() as u64 <= CAP + PANIC_ROOM);
}

/// Child half of the test below: the log file of this whole process is opened in the folder named
/// by the environment, so the test runs alone; does nothing in a normal run.
#[test]
fn a_panic_reaches_the_file_for_the_parent_test() {
    let Some(dir) = std::env::var_os("ZT_TEST_LOGFILE_DIR") else {
        return;
    };
    crate::sayln!("rustyzoo: warning: /x/home/early.ini: said before the start");
    keep(Log::open(Path::new(&dir), variants("/x/home")).unwrap());
    crate::logln!("rustyzoo: warning: /x/home/zoo.ini: said by logln");
    crate::sayln!("rustyzoo: warning: /x/home/say.ini: said by sayln");
    let ring = crate::crash::recent_log().join("\n");
    assert!(ring.contains("said by logln") && !ring.contains("sayln") && !ring.contains("early"));
    let caught = std::panic::catch_unwind(|| panic!("broke /x/home/zoos/a.zoo"));
    assert!(caught.is_err());
}

#[test]
fn a_panic_reaches_the_file_with_its_place_and_the_home_folder_replaced() {
    let dir = TempDir::new("logfile-panic");
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "logfile::tests::a_panic_reaches_the_file_for_the_parent_test",
            "--exact",
            "--nocapture",
        ])
        .env("ZT_TEST_LOGFILE_DIR", &dir.0)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = read(&dir, NAME).replace('\\', "/");
    assert!(
        text.contains("rustyzoo: warning: ~/early.ini: said before the start\n"),
        "{text}"
    );
    assert!(
        text.contains("rustyzoo: warning: ~/zoo.ini: said by logln\n"),
        "{text}"
    );
    assert!(
        text.contains("rustyzoo: panic: panicked at src/logfile/tests.rs:"),
        "{text}"
    );
    assert!(text.contains("broke ~/zoos/a.zoo"), "{text}");
    assert!(text.contains("backtrace:\n"), "{text}");
    assert!(!text.contains("/x/home"), "{text}");
}

#[test]
fn a_panic_waits_for_a_line_being_written_but_not_for_ever() {
    let dir = TempDir::new("logfile-wait");
    let file = Mutex::new(Some(log(&dir, "/x/home")));
    let held = &std::sync::Barrier::new(2);
    std::thread::scope(|s| {
        let file = &file;
        s.spawn(move || {
            let _writing = file.lock().unwrap();
            held.wait();
            std::thread::sleep(Duration::from_millis(30));
        });
        held.wait();
        add_panic(&file, "panic: late", Duration::from_secs(10));
    });
    assert_eq!(read(&dir, NAME), "panic: late\n");
    // The lock of this very thread (a panic inside `write`) is given up.
    let _writing = file.lock().unwrap();
    let start = Instant::now();
    add_panic(&file, "panic: never", Duration::from_millis(20));
    assert!(start.elapsed() < Duration::from_secs(5));
}
