//! The rules profile: `faithful` keeps the original's behaviour, `enhanced` turns on the
//! improvements, each one a [`Switch`] with its default in each profile. `--profile` of `run`
//! picks it, else `[RustyZoo] profile` of the settings of the user folder, else `faithful`.
//! The profile is the second line of a headless log (`profile enhanced`), which a replay reads
//! back.

use std::fmt;
use std::str::FromStr;

/// The section and the key of the setting.
pub const SECTION: &str = "RustyZoo";
pub const KEY: &str = "profile";
/// The key of the interface scale of the enhanced profile, in the same section.
pub const UI_SCALE_KEY: &str = "uiScale";

/// A set of defaults for the switches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    /// The behaviour of the original.
    #[default]
    Faithful,
    /// The improvements.
    Enhanced,
}

/// One improvement and whether it is on in each profile.
pub struct Switch {
    pub name: &'static str,
    pub faithful: bool,
    pub enhanced: bool,
}

/// Every switch. `fit_screen` is read by the window (`window::size::follows`), `view_in_map` by
/// the camera (`App::view_in_map`), `fix_original_bugs` by the simulation and the interface
/// (`World::fixes`, `App::fixes`), `external_commands` by the commands
/// (`App::external_commands`), `game_speed` by the speed button and its key (`App::game_speed`).
pub const SWITCHES: &[Switch] = &[
    Switch {
        name: "fit_screen",
        faithful: false,
        enhanced: true,
    },
    Switch {
        name: "view_in_map",
        faithful: false,
        enhanced: true,
    },
    Switch {
        name: "fix_original_bugs",
        faithful: false,
        enhanced: true,
    },
    Switch {
        name: "external_commands",
        faithful: false,
        enhanced: true,
    },
    Switch {
        name: "game_speed",
        faithful: false,
        enhanced: true,
    },
];

impl Profile {
    /// Whether the switch `name` is on in this profile; `None` for a name that is not a switch.
    pub fn on(self, name: &str) -> Option<bool> {
        let s = SWITCHES.iter().find(|s| s.name == name)?;
        Some(match self {
            Profile::Faithful => s.faithful,
            Profile::Enhanced => s.enhanced,
        })
    }
}

impl FromStr for Profile {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text {
            "faithful" => Ok(Profile::Faithful),
            "enhanced" => Ok(Profile::Enhanced),
            _ => Err(format!("not a profile (faithful or enhanced): {text:?}")),
        }
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Profile::Faithful => "faithful",
            Profile::Enhanced => "enhanced",
        })
    }
}

/// The profile of a run: the flag, which must be valid, else the setting, else faithful. A
/// setting that is not a profile is a warning and counts as missing.
pub fn resolve(flag: Option<Profile>, setting: Option<&str>) -> Profile {
    flag.or_else(|| {
        let text = setting?;
        text.trim()
            .parse()
            .map_err(|e| crate::sayln!("rustyzoo: warning: [{SECTION}] {KEY}: {e}"))
            .ok()
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_parse_and_print_back() {
        for p in [Profile::Faithful, Profile::Enhanced] {
            assert_eq!(p.to_string().parse(), Ok(p));
        }
        for bad in [
            "",
            "Faithful",
            "enhanced ",
            "0",
            "-1",
            "99999999999999999999",
        ] {
            assert!(bad.parse::<Profile>().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_flag_wins_then_the_setting_then_faithful() {
        let (f, e) = (Profile::Faithful, Profile::Enhanced);
        assert_eq!(resolve(None, None), f);
        assert_eq!(resolve(None, Some("enhanced")), e);
        assert_eq!(resolve(None, Some(" enhanced ")), e);
        assert_eq!(resolve(Some(f), Some("enhanced")), f);
        assert_eq!(resolve(Some(e), Some("faithful")), e);
        // A bad setting is ignored.
        assert_eq!(resolve(None, Some("fast")), f);
        assert_eq!(resolve(None, Some("")), f);
        assert_eq!(resolve(Some(e), Some("fast")), e);
    }

    #[test]
    fn a_switch_has_a_default_in_each_profile() {
        assert_eq!(Profile::Faithful.on("fit_screen"), Some(false));
        assert_eq!(Profile::Enhanced.on("fit_screen"), Some(true));
        assert_eq!(Profile::Faithful.on("view_in_map"), Some(false));
        assert_eq!(Profile::Enhanced.on("view_in_map"), Some(true));
        assert_eq!(Profile::Faithful.on("fix_original_bugs"), Some(false));
        assert_eq!(Profile::Enhanced.on("fix_original_bugs"), Some(true));
        assert_eq!(Profile::Faithful.on("external_commands"), Some(false));
        assert_eq!(Profile::Enhanced.on("external_commands"), Some(true));
        assert_eq!(Profile::Faithful.on("game_speed"), Some(false));
        assert_eq!(Profile::Enhanced.on("game_speed"), Some(true));
        assert_eq!(Profile::Enhanced.on("nothing"), None);
    }
}
