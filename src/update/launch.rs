//! How the new install is started after an update.

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::Command;

pub fn is_ours(name: &OsStr) -> bool {
    name.to_str().is_some_and(|n| n.starts_with("RUSTYZOO_"))
}

/// Whether `open` of this macOS knows `--env` (macOS 13 and later). Unknown counts as no.
pub fn open_takes_env() -> bool {
    let out = Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output();
    let version = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let major = version.as_deref().unwrap_or("").split('.').next();
    major.and_then(|m| m.trim().parse::<u32>().ok()) >= Some(13)
}

/// The command that starts the new install: `open -n <app>` on macOS, with `--env NAME=VALUE` for
/// each RUSTYZOO_* variable of `vars` (sorted), since `open` does not pass the environment on; the
/// new file itself elsewhere, which inherits it.
pub fn start_command(os: &str, target: &Path, vars: Vec<(OsString, OsString)>) -> Command {
    if os != "macos" {
        return Command::new(target);
    }
    let mut open = Command::new("/usr/bin/open");
    open.arg("-n");
    let mut ours: Vec<_> = vars.into_iter().filter(|(k, _)| is_ours(k)).collect();
    ours.sort();
    for (mut pair, value) in ours {
        pair.extend(["=".into(), value]);
        open.arg("--env").arg(pair);
    }
    open.arg(target);
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_open_gets_the_rustyzoo_variables_only() {
        let v = |k: &str, v: &str| (OsString::from(k), OsString::from(v));
        let args = |os, vars| {
            let c = start_command(os, Path::new("/A/Z.app"), vars);
            format!(
                "{:?} {:?}",
                c.get_program(),
                c.get_args().collect::<Vec<_>>()
            )
        };
        assert_eq!(
            args("macos", vec![v("HOME", "/h"), v("RUSTYZOO", "x")]),
            r#""/usr/bin/open" ["-n", "/A/Z.app"]"#
        );
        let two = vec![
            v("RUSTYZOO_B", "/a b"),
            v("HOME", "/h"),
            v("RUSTYZOO_A", ""),
        ];
        let want = r#"["-n", "--env", "RUSTYZOO_A=", "--env", "RUSTYZOO_B=/a b", "/A/Z.app"]"#;
        assert_eq!(
            args("macos", two.clone()),
            format!(r#""/usr/bin/open" {want}"#)
        );
        assert_eq!(args("linux", two), r#""/A/Z.app" []"#);
    }
}
