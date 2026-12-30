//! The menu music of a windowed run: opened, faded by the model, muted while the window lacks the
//! focus (a minimised window has none), and reported at the end. The loop is kept going by the
//! audio thread, so it runs on, silently, while the window sleeps. A missing sound
//! device or music file is silence, as in the game; a music that fails stops for good.

use rustyzoo::app::App;
use rustyzoo::config::Config;
use rustyzoo::intro::{Intro, attenuation};
use rustyzoo::music::play_list::PlayList;
use rustyzoo::music::{
    LoopTurn, Music, START_LIMIT, base, exhibit_term, global_term, loop_turn, scene_turn,
    vehicle_turn,
};
use rustyzoo::timing::ini_whole;
use rustyzoo::vfs::Vfs;

use sdl3::audio::AudioFormat;
use std::collections::{HashMap, HashSet};

use crate::audio::{Audio, Sound as Wave, Voice};

pub struct Sound {
    /// The output device; kept open as long as the voice plays.
    audio: Option<Audio>,
    music: Option<Voice>,
    /// The voice of each interface sound, by name: a voice that is dropped stops, so it is kept
    /// until it has played.
    clicks: HashMap<&'static str, Voice>,
    /// The voice of each sound the units' animations began, by type and key: each key of
    /// each type has one sound object (sound 9.1), so two units that call it while it plays give
    /// one voice.
    units: HashMap<String, Voice>,
    /// The loop each tank filter plays, by voice, with its file (sound 8.2).
    loops: HashMap<String, (String, Voice)>,
    /// The soundscape's loops by voice, each with the sum last set, and the voices that were
    /// tried (sound 8.1): a loop is tried at its start only.
    scape: HashMap<String, (Voice, i32)>,
    scape_tried: HashSet<String>,
    /// When the sounds of the buildings may start, and the zoo they are of.
    list: PlayList,
    zoo: Option<u32>,
    /// The files of loops that could not be played, which are not tried again.
    failed: HashSet<String>,
    /// The vehicle loops an update looked at (ambients 6.2).
    tried: HashSet<String>,
    /// The global term `G`, from `userAttenuation`: the attenuation sum of the click, whose `B` and
    /// `F` are 0.
    click_sum: i32,
    /// `[UI] completedExhibitAttenuation` (100 when absent), the exhibit sound's `B` with the fixes.
    exhibit_atten: i32,
    /// The output is silent because the window has no focus.
    quiet: Quiet,
    /// The game is paused: the voices that were playing at its start are muted (sound 10).
    paused: bool,
}

/// Whether the output is silenced for lack of the focus. The voices are not touched: they run
/// on, silent, and are heard again where they have got to, as when the system mutes a program
/// that is in the background (sound 10.4, O8).
#[derive(Default)]
struct Quiet(bool);

impl Quiet {
    /// Tells whether the window has the focus; `Some(mute)` when the output has to change.
    fn focus(&mut self, focused: bool) -> Option<bool> {
        (self.0 == focused).then(|| {
            self.0 = !focused;
            !focused
        })
    }
}

/// `[advanced] use8BitSound` is a number other than 0: the 8-bit set is played (sound 2.3). Read once, at start-up.
fn use_8_bit(ini: &Config) -> bool {
    ini_whole(ini, "advanced", "use8BitSound").is_some_and(|n| n != 0)
}

impl Sound {
    /// Opens the default output device; a failure is a warning and silence.
    pub fn open(sdl: &sdl3::Sdl, ini: &Config) -> Sound {
        let audio = sdl
            .audio()
            .map_err(Into::into)
            .and_then(|a| Audio::open(&a));
        if let Err(e) = &audio {
            rustyzoo::logln!("rustyzoo: no sound: {e}");
        }
        let mut audio = audio.ok();
        if let Some(audio) = &mut audio {
            audio.eight_bit = use_8_bit(ini);
        }
        Sound {
            audio,
            music: None,
            clicks: HashMap::new(),
            units: HashMap::new(),
            loops: HashMap::new(),
            scape: HashMap::new(),
            scape_tried: HashSet::new(),
            list: PlayList::default(),
            zoo: None,
            failed: HashSet::new(),
            tried: HashSet::new(),
            click_sum: global_term(ini),
            exhibit_atten: exhibit_term(ini),
            quiet: Quiet::default(),
            paused: false,
        }
    }

    /// The main volume: the global term of the sound rules from now on (sound 4.3). The loops take
    /// it at their next refresh.
    pub fn global(&mut self, term: i32) {
        self.click_sum = term;
    }

    /// Mutes the voices that are playing when the game becomes paused or a dialog opens, and
    /// gives them their volume back when it ends (sound 10.2). Sounds that start meanwhile are
    /// not muted. A dialog that closes over a pause does not mute twice: the original's bug
    /// (10.3) is not reproduced.
    pub fn pause(&mut self, paused: bool) {
        if self.paused == paused {
            return;
        }
        self.paused = paused;
        let voices = (self.music.iter())
            .chain(self.clicks.values())
            .chain(self.units.values())
            .chain(self.loops.values().map(|(_, voice)| voice))
            .chain(self.scape.values().map(|(voice, _)| voice));
        for voice in voices {
            if let Err(e) = voice.mute(paused) {
                rustyzoo::logln!("rustyzoo: a sound cannot be muted: {e}");
            }
        }
    }

    /// The pass is at `now`, in milliseconds: the voices of the buildings of a zoo that was left
    /// stop, and the play list is swept (sound 9.2).
    pub fn sweep(&mut self, app: &App, now: u64) {
        if self.zoo != app.zoo_number() {
            self.zoo = app.zoo_number();
            self.list.clear();
            self.units.retain(|k, _| !k.starts_with("entered/"));
            self.loops
                .retain(|k, _| !(k.starts_with("use ") || k.starts_with("ambient ")));
        }
        let (units, loops) = (&self.units, &self.loops);
        self.list.advance(now, app.paused(), |voice| {
            units.get(voice).is_some_and(Voice::playing) || loops.contains_key(voice)
        });
    }

    /// Starts the menu music; the model of it is returned, which the game takes over.
    pub fn start_music(&mut self, vfs: &Vfs, ini: &Config) -> Option<Music> {
        let menu = Music::from_config(ini);
        if let (Some(audio), Some(menu)) = (&self.audio, &menu) {
            self.music = audio
                .menu_music(vfs, menu, true, false)
                .unwrap_or_else(|e| {
                    rustyzoo::logln!("rustyzoo: no menu music: {e}");
                    None
                });
        }
        menu
    }

    /// Plays the sound of an intro movie, at its own volume, until the voice is dropped. A movie
    /// without sound, or a sound that cannot be played, is silence (the last with a warning).
    pub fn movie(&self, intro: &Intro) -> Option<Voice> {
        let (audio, format) = (self.audio.as_ref()?, intro.movie.audio_format()?);
        let sound = Wave {
            freq: i32::try_from(format.rate).ok()?,
            channels: u8::try_from(format.channels).ok()?,
            format: match format.bits {
                8 => AudioFormat::U8,
                _ => AudioFormat::S16LE,
            },
            data: intro.movie.audio(),
        };
        audio
            .start(sound, attenuation(intro.volume), false, false)
            .map_err(|e| rustyzoo::logln!("rustyzoo: {}: {e}", intro.file))
            .ok()
    }

    /// Silences the output while the window has no focus, and restores it with the focus.
    pub fn focus(&mut self, focused: bool) {
        if let Some(mute) = self.quiet.focus(focused)
            && let Some(audio) = &self.audio
            && let Err(e) = audio.mute(mute)
        {
            rustyzoo::logln!("rustyzoo: the sound cannot be muted: {e}");
        }
    }

    /// Plays the sounds the interface asked for in the last pass (`sounds/<name>.wav`), at `G`
    /// and the sound's base term ([`base`]). Each
    /// sound has one voice: a sound asked for while its last one plays continues it, at the
    /// volume of the new start, and one that has played to its end starts again. A sound that cannot be played is a
    /// warning.
    pub fn clicks(&mut self, vfs: &Vfs, app: &App) {
        let Some(audio) = &self.audio else { return };
        for name in app.sounds() {
            let sum = self
                .click_sum
                .saturating_add(base(name, app.fixes(), self.exhibit_atten));
            if let Some(voice) = self.clicks.get(name)
                && voice.playing()
            {
                if let Err(e) = voice.set_sum(sum) {
                    rustyzoo::logln!("rustyzoo: sounds/{name}.wav: {e}");
                }
                continue;
            }
            let file = format!("sounds/{name}.wav");
            let played = audio
                .load(vfs, &file)
                .and_then(|wave| audio.play(wave, sum, false, false));
            match played {
                Ok(Some(voice)) => {
                    self.clicks.insert(name, voice);
                }
                Ok(None) => {}
                Err(e) => rustyzoo::logln!("rustyzoo: {e}"),
            }
        }
    }

    /// Plays the sounds the units' animations began in the last pass as positional one-shots:
    /// `S = G + B + X` with the base term of the key, the distance term of the unit's place, the pan of it, and not started over
    /// 6,000 (sound 4.2, 5). A file that is playing continues with the new volume and pan (9.1); the
    /// sound of an entered building does nothing until its voice is free (guest buildings 10.2
    /// point 3). Returns
    /// a line for each, `sound unit ID FILE at X,Y sum S pan P` and what became of it:
    /// `started`, `continued`, `busy`, `too far` or `failed` (a file that cannot be read or decoded is
    /// silence and a warning).
    pub fn units(&mut self, vfs: &Vfs, app: &App) -> Vec<String> {
        let Some(audio) = &self.audio else {
            return Vec::new();
        };
        let mut lines = Vec::new();
        // A rubble voice is its piece's, an entered one its building's: it goes when it has played out.
        self.units
            .retain(|k, v| !(k.starts_with("rubble/") || k.starts_with("entered/")) || v.playing());
        for s in app.unit_sounds() {
            let sum = (self.click_sum.saturating_add(s.base)).saturating_add(s.distance);
            let what = if s.voice.starts_with("entered/") && !self.list.takes(&s.voice) {
                "busy"
            } else if let Some(voice) = self.units.get(&s.voice)
                && voice.playing()
            {
                // Too far: the playing voice stays as it is (sound 4.2).
                if sum > START_LIMIT {
                    "too far"
                } else {
                    (voice.set_sum_x(sum, s.distance))
                        .and_then(|()| voice.set_pan(s.pan))
                        .map_or("failed", |()| "continued")
                }
            } else {
                let played = (audio.load(vfs, &s.file))
                    .and_then(|wave| audio.play_at(wave, s.pan, sum, s.distance, false));
                match played {
                    Ok(Some(voice)) => {
                        self.units.insert(s.voice.clone(), voice);
                        "started"
                    }
                    Ok(None) => "too far",
                    Err(e) => {
                        rustyzoo::logln!("rustyzoo: {e}");
                        "failed"
                    }
                }
            };
            lines.push(format!(
                "sound unit {} {} at {},{} sum {sum} pan {} {what}",
                s.id, s.file, s.at.0, s.at.1, s.pan
            ));
        }
        lines
    }

    /// Keeps the loops of [`App::loop_sounds`] (sound 4.2, 8.2, ambients 6): a loop
    /// that is no longer asked for, or that has another file, is stopped; one that is not playing
    /// starts when its sum is not over 6,000; one that is playing gets its volume and pan, and stops
    /// over 9,000. A vehicle's loop is tried at its first update only, never started later, and a
    /// building's ambient sound has rules of its own ([`PlayList::ambient`]). While the game is
    /// paused no owner is updated: nothing starts, moves or stops but a loop whose owner is gone,
    /// and a set volume would end the muting (sound 10.2). A file that cannot be read or decoded is
    /// silence and a warning.
    pub fn loops(&mut self, vfs: &Vfs, app: &App) {
        let wanted = app.loop_sounds();
        self.loops
            .retain(|key, (file, _)| (wanted.iter()).any(|s| s.voice == *key && s.file == *file));
        self.tried
            .retain(|key| wanted.iter().any(|s| s.voice == *key));
        let Some(audio) = self.audio.as_ref().filter(|_| !self.paused) else {
            return;
        };
        for s in wanted {
            let sum = (self.click_sum.saturating_add(s.base)).saturating_add(s.distance);
            let playing = self.loops.contains_key(&s.voice);
            if self.failed.contains(&s.file) {
                continue;
            }
            let turn = match s.voice.split_once(' ') {
                Some(("vehicle", _)) => vehicle_turn(
                    !self.tried.insert(s.voice.clone()),
                    playing,
                    sum,
                    app.fixes(),
                ),
                Some(("ambient", _)) => {
                    let near = s.base.saturating_add(s.distance);
                    self.list.ambient(&s.voice, playing, near, self.click_sum)
                }
                _ => loop_turn(playing, sum),
            };
            match turn {
                LoopTurn::Start => {
                    let played = (audio.load(vfs, &s.file))
                        .and_then(|wave| audio.play_at(wave, s.pan, sum, s.distance, true));
                    match played {
                        Ok(voice) => {
                            let voice = voice.map(|v| (s.file.clone(), v));
                            self.loops.extend(voice.map(|v| (s.voice.clone(), v)));
                        }
                        Err(e) => {
                            rustyzoo::logln!("rustyzoo: {e}");
                            self.failed.insert(s.file.clone());
                        }
                    }
                }
                LoopTurn::Refresh => {
                    if let Some((_, voice)) = self.loops.get(&s.voice) {
                        let moved =
                            (voice.set_sum_x(sum, s.distance)).and_then(|()| voice.set_pan(s.pan));
                        if let Err(e) = moved {
                            rustyzoo::logln!("rustyzoo: {}: {e}", s.file);
                        }
                    }
                }
                LoopTurn::Stop => {
                    self.loops.remove(&s.voice);
                }
                LoopTurn::Idle => {}
            }
        }
    }

    /// Keeps the world loop and the crowd loop (sound 8.1): a loop that is no longer asked for is
    /// stopped; one is tried once, at its start, which needs `S = G + B + F` not over 6,000 (so
    /// the crowd loop never starts with the slider below 100, the original's bug, unless the fixes
    /// are on: then it always starts); one that plays
    /// takes the sum of the model when it changes. A file that cannot be read or decoded is a
    /// warning.
    pub fn scene(&mut self, vfs: &Vfs, app: &App) {
        let wanted = app.scene_loops();
        self.scape
            .retain(|key, _| wanted.iter().any(|s| s.voice == *key));
        self.scape_tried
            .retain(|key| wanted.iter().any(|s| s.voice == *key));
        let Some(audio) = &self.audio else { return };
        let fixes = app.fixes();
        for s in wanted {
            let sum = self.click_sum.saturating_add(s.terms);
            let tried = self.scape_tried.contains(&s.voice);
            match scene_turn(tried, self.scape.contains_key(&s.voice), sum, fixes) {
                LoopTurn::Start => {
                    self.scape_tried.insert(s.voice.clone());
                    // A start over the limit is only asked for by the fixes: it is not refused.
                    match (audio.load(vfs, &s.file)).and_then(|wave| match fixes {
                        true => audio.start(wave, sum, true, false).map(Some),
                        false => audio.play(wave, sum, true, false),
                    }) {
                        Ok(voice) => self.scape.extend(voice.map(|v| (s.voice, (v, sum)))),
                        Err(e) => rustyzoo::logln!("rustyzoo: {e}"),
                    }
                }
                // A paused game does not change the sum, and a set volume would end the muting.
                LoopTurn::Refresh => {
                    if let Some((voice, last)) = self.scape.get_mut(&s.voice)
                        && *last != sum
                    {
                        *last = sum;
                        if let Err(e) = voice.set_sum(sum) {
                            rustyzoo::logln!("rustyzoo: {}: {e}", s.file);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// The fade of the menu music: the volume follows the model, which ends by stopping it.
    pub fn fade(&mut self, app: &App) {
        if let Some((model, true)) = app.music()
            && let Some(voice) = &self.music
        {
            match model.stopped() {
                true => self.music = None,
                false => {
                    if let Err(e) = voice.set_sum(model.sum()) {
                        self.fail(e);
                    }
                }
            }
        }
    }

    /// The menu music starts again from its beginning when the game asks: the voice that was
    /// playing, if any, is replaced.
    pub fn restart(&mut self, vfs: &Vfs, app: &App) {
        if !app.music_restarted() {
            return;
        }
        self.music = None;
        if let (Some(audio), Some((model, _))) = (&self.audio, app.music()) {
            self.music = audio
                .menu_music(vfs, model, true, false)
                .unwrap_or_else(|e| {
                    rustyzoo::logln!("rustyzoo: no menu music: {e}");
                    None
                });
        }
    }

    /// Prints the state of the music at the end of the run.
    pub fn summary(&self, app: &App) {
        match (&self.music, app.music()) {
            (Some(voice), _) => match (voice.gain(), voice.queued_bytes()) {
                (Ok(gain), Ok(bytes)) => println!("music gain {gain:.3} queued {bytes} bytes"),
                (Err(e), _) | (_, Err(e)) => {
                    rustyzoo::logln!("rustyzoo: the menu music state: {e}")
                }
            },
            (None, Some((model, _))) if model.stopped() => println!("music stopped"),
            _ => println!("music none"),
        }
    }

    fn fail(&mut self, e: Box<dyn std::error::Error>) {
        rustyzoo::logln!("rustyzoo: the menu music stops: {e}");
        self.music = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_8_bit_set_is_asked_for_by_a_number_other_than_0() {
        let ini = |text: &str| use_8_bit(&Config::parse(text.as_bytes()).unwrap());
        assert!(ini("[advanced]\nuse8BitSound=1\n"));
        assert!(ini("[advanced]\nuse8BitSound = 1\n"));
        for on in ["2", "-1", "1;", "99999999999"] {
            assert!(ini(&format!("[advanced]\nuse8BitSound={on}\n")), "{on}");
        }
        // The ini reader of Windows matches names ignoring case.
        assert!(ini("[ADVANCED]\nUSE8bitsound=1\n"));
        for off in [
            "",
            "[advanced]\n",
            "[advanced]\nuse8BitSound=0\n",
            "[advanced]\nuse8BitSound=\n",
            "[advanced]\nuse8BitSound=x\n",
            "[ui]\nuse8BitSound=1\n",
            "[advanced]\nuse8BitSound=0x10\n",
        ] {
            assert!(!ini(off), "{off:?}");
        }
    }

    #[test]
    fn the_output_follows_the_focus_once_per_change() {
        let mut quiet = Quiet::default();
        assert_eq!(
            quiet.focus(true),
            None,
            "a window that starts with the focus"
        );
        assert_eq!(quiet.focus(false), Some(true));
        assert_eq!(quiet.focus(false), None);
        assert_eq!(quiet.focus(true), Some(false));
        assert_eq!(quiet.focus(true), None);
        let mut quiet = Quiet::default();
        assert_eq!(
            quiet.focus(false),
            Some(true),
            "a window that starts without it"
        );
    }
}
