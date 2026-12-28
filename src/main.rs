// On Windows no console opens when the game is started from the file manager; a command typed in
// a terminal writes to that terminal's console (`console::attach`).
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod audio;
mod boot;
mod cli;
#[cfg(windows)]
mod console;
mod findcmd;
mod gamecenter;
mod icloud;
mod input;
#[cfg(target_os = "ios")]
mod ios;
mod launcher;
mod layout;
mod macos;
mod opened;
mod probe;
mod report_form;
mod run;
mod simcmd;
mod textcmd;
mod window;

use std::ffi::OsString;
use std::io::{self, Write};
use std::process::ExitCode;

use sdl3::messagebox::{
    ButtonData, ClickedButton, MessageBoxButtonFlag, MessageBoxFlag, show_message_box,
    show_simple_message_box,
};
use sdl3::video::Window;

use cli::{CliError, USAGE};

/// For the web page (`web/index.html`): whether an import copies the file at the C string `path` of
/// the game folder (see [`rustyzoo::install::needed`]).
#[cfg(target_os = "emscripten")]
#[unsafe(no_mangle)]
pub extern "C" fn rustyzoo_needed(path: *const std::ffi::c_char) -> bool {
    // SAFETY: the page passes a NUL-terminated string that it keeps for the call.
    let path = unsafe { std::ffi::CStr::from_ptr(path) };
    rustyzoo::install::needed(&path.to_string_lossy())
}

fn main() -> ExitCode {
    // On iOS SDL owns the run loop of the application and calls `start` once it is up.
    #[cfg(target_os = "ios")]
    let code = ios::run_app();
    #[cfg(not(target_os = "ios"))]
    let code = start();
    ExitCode::from(code)
}

/// The program: the exit code (0, 1 for a failure, 2 for a wrong command line).
fn start() -> u8 {
    #[cfg(windows)]
    console::attach();
    #[cfg(target_os = "macos")]
    macos::install();
    icloud::start();
    gamecenter::start(rustyzoo::userdir::dir().as_deref());
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    // `--setup` alone, or a start without arguments with Shift held, reopens the launcher.
    let mut setup = args == ["--setup"] || (args.is_empty() && launcher::shift_held());
    let mut back = false;
    loop {
        let kept = if args == ["--setup"] {
            Vec::new()
        } else {
            args.clone()
        };
        let (code, quit) = play(args, setup, back);
        // The settings entry of the game shows the launcher, which Cancel leaves for the same run.
        back = launcher::take_reopen();
        if back {
            (args, setup) = (kept, true);
        } else if again(cfg!(target_os = "ios"), quit) {
            // The launcher shows even when it is not shown at the start.
            (args, setup) = (Vec::new(), true);
        } else {
            return code;
        }
    }
}

/// Whether the launcher shows again once the game has ended: only on iOS, where a program that
/// ends leaves its last picture and stops answering (an app does not quit), and not after the
/// launcher's own Quit (`quit`).
fn again(ios: bool, quit: bool) -> bool {
    ios && !quit
}

/// One run: the launcher (with `setup`, or without arguments) then the command; the exit code, and
/// whether the launcher was quit.
fn play(args: Vec<OsString>, setup: bool, back: bool) -> (u8, bool) {
    let boxed = setup || in_a_box(&args);
    rustyzoo::streamer::load();
    let args = if boxed {
        match launcher::start(setup, back) {
            Some(args) => args,
            // Cancel: the game starts again as it did.
            None if back => args,
            None => return (0, true),
        }
    } else {
        args
    };
    // The launcher may have changed the box.
    rustyzoo::streamer::load();
    let install = rustyzoo::streamer::install_of(&args);
    let code = match cli::run(args) {
        Ok(()) => 0,
        Err(CliError::Usage) => {
            // A closed standard error is not worth a panic, which `eprintln!` would raise.
            let _ = writeln!(io::stderr(), "{USAGE}");
            2
        }
        Err(CliError::Failed(err)) => {
            rustyzoo::sayln!("rustyzoo: {err}");
            if boxed {
                show_box(&rustyzoo::streamer::hide(&err.to_string(), &install));
            }
            1
        }
    };
    (code, false)
}

/// Whether an error is also shown in a message box: a program opened from the file manager, with
/// no arguments, has no visible error output.
fn in_a_box(args: &[OsString]) -> bool {
    args.is_empty()
}

fn show_box(message: &str) {
    if let Err(e) = show_simple_message_box(MessageBoxFlag::ERROR, "RustyZoo", message, None) {
        let _ = writeln!(io::stderr(), "rustyzoo: warning: no message box: {e}");
    }
}

/// Asks whether to send a crash report: `Some(true)` for Yes, `Some(false)` for No, `None` when the
/// box cannot be shown or is closed without an answer.
fn ask_crash_report(question: &str, french: bool) -> Option<bool> {
    ask(MessageBoxFlag::ERROR, question, french)
}

/// Asks whether to share anonymous statistics, like [`ask_crash_report`].
fn ask_statistics(question: &str, french: bool) -> Option<bool> {
    ask(MessageBoxFlag::INFORMATION, question, french)
}

/// The words of the Yes and No buttons.
fn answers(french: bool) -> (&'static str, &'static str) {
    if french {
        ("Oui", "Non")
    } else {
        ("Yes", "No")
    }
}

/// A box with Yes and No (Oui and Non when `french`) and no button chosen beforehand: neither
/// Return nor Escape answers.
fn ask(icon: MessageBoxFlag, question: &str, french: bool) -> Option<bool> {
    let (yes, no) = answers(french);
    let buttons = [
        ButtonData {
            flags: MessageBoxButtonFlag::NOTHING,
            button_id: 1,
            text: yes,
        },
        ButtonData {
            flags: MessageBoxButtonFlag::NOTHING,
            button_id: 0,
            text: no,
        },
    ];
    let title = "RustyZoo";
    match show_message_box(icon, &buttons, title, question, None::<&Window>, None) {
        Ok(ClickedButton::CustomButton(button)) => Some(button.button_id == 1),
        Ok(ClickedButton::CloseButton) => None,
        Err(e) => {
            let _ = writeln!(io::stderr(), "rustyzoo: warning: no message box: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{again, answers, in_a_box};

    #[test]
    fn the_buttons_follow_the_language() {
        assert_eq!(answers(false), ("Yes", "No"));
        assert_eq!(answers(true), ("Oui", "Non"));
    }

    #[test]
    fn only_ios_shows_the_launcher_again_after_the_game() {
        assert!(again(true, false));
        assert!(!again(true, true));
        assert!(!again(false, false));
        assert!(!again(false, true));
    }

    #[test]
    fn only_a_start_without_arguments_shows_errors_in_a_box() {
        assert!(in_a_box(&[]));
        assert!(!in_a_box(&["run".into()]));
        assert!(!in_a_box(&["--help".into()]));
        assert!(!in_a_box(&["Saved Games/a.zoo".into()]));
    }

    /// Every image of the application icon is stored as is in the resources of the .exe.
    #[cfg(windows)]
    #[test]
    fn the_exe_carries_the_application_icon() {
        let ico = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/packaging/icon/rustyzoo.ico"
        ))
        .unwrap();
        let word = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
        let exe = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        for entry in (0..usize::from(ico[4])).map(|n| 6 + 16 * n) {
            let image = &ico[word(entry + 12)..word(entry + 12) + word(entry + 8)];
            assert!(exe.windows(image.len()).any(|w| w == image));
        }
    }
}
