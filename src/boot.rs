//! The start-up of `rustyzoo run` without a map (main menu 3): the picture and the progress bar
//! while the game data is loaded, then the main menu. The window (or nothing, headless) is
//! reached through the `present` callback.

use rustyzoo::Framebuffer;
use rustyzoo::config::Config;
use rustyzoo::entity::{Catalogue, Loader};
use rustyzoo::lists::{Freeforms, Scenarios};
use rustyzoo::menu::{self, Menu};
use rustyzoo::startup::{self, Startup};
use rustyzoo::ui::interface::Interface;
use rustyzoo::ui::layout::{Kind, installed_expansions};
use rustyzoo::userdir;
use rustyzoo::vfs::Vfs;

use crate::cli::CliError;
use crate::layout::{Fill, load_interface};

/// What the start-up made: the types, the interface and the menu, and the lines that tell how it
/// went (the log opens with them).
pub struct Booted {
    pub catalogue: Catalogue,
    pub interface: Interface,
    pub menu: Menu,
    pub lines: Vec<String>,
}

/// Counts a step of the start-up; the picture is shown when the bar moved. A picture that cannot
/// be shown is the first failure, which ends the start-up at its end.
fn tick(
    screen: &mut Startup,
    failure: &mut Option<CliError>,
    present: &mut dyn FnMut(&Framebuffer) -> Result<(), CliError>,
) {
    if screen.step()
        && let Err(e) = present(screen.frame())
    {
        failure.get_or_insert(e);
    }
}

/// What the start-up has made before the menu.
struct Made {
    catalogue: Catalogue,
    interface: Interface,
    lines: Vec<String>,
    scenarios: Scenarios,
    freeforms: Freeforms,
    /// The scenarios are read, the freeform maps are next.
    scenarios_done: bool,
}

/// Where a start-up is.
enum Stage {
    /// The directories of the resource search, then the menu music.
    Directories,
    /// The types, a definition file at a time.
    Catalogue(Box<Loader>),
    /// The interface and its layouts.
    Interface(Box<Catalogue>),
    /// The lists of scenarios and of freeform maps, then the menu.
    Lists(Box<Made>),
    Done,
}

/// The start-up of a window, a stretch of work at a time: `Boot::step` loads a definition file or
/// a stage and gives the browser's page its turn between two (see [`boot`] for what it does).
pub struct Boot<'v> {
    vfs: &'v Vfs,
    ini: Config,
    size: (u32, u32),
    show: Vec<i32>,
    expansions: i32,
    screen: Startup,
    lines: Vec<String>,
    failure: Option<CliError>,
    stage: Stage,
}

impl<'v> Boot<'v> {
    /// Opens the start-up of a window of `size` pixels, and shows the first picture.
    pub fn new(
        vfs: &'v Vfs,
        ini: &Config,
        size: (u32, u32),
        show: &[i32],
        present: &mut dyn FnMut(&Framebuffer) -> Result<(), CliError>,
    ) -> Result<Boot<'v>, CliError> {
        let expansions = installed_expansions(vfs);
        let screen = Startup::new(vfs.root(), ini, expansions, size);
        let lines = vec![screen.log_line()];
        present(screen.frame())?;
        Ok(Boot {
            vfs,
            ini: ini.clone(),
            size,
            show: show.to_vec(),
            expansions,
            screen,
            lines,
            failure: None,
            stage: Stage::Directories,
        })
    }

    /// The next stretch of work; the start-up when it is over.
    pub fn step(
        &mut self,
        present: &mut dyn FnMut(&Framebuffer) -> Result<(), CliError>,
        music: &mut dyn FnMut(),
    ) -> Result<Option<Booted>, CliError> {
        let vfs = self.vfs;
        match std::mem::replace(&mut self.stage, Stage::Done) {
            Stage::Directories => {
                for _ in 0..vfs.directory_count() {
                    tick(&mut self.screen, &mut self.failure, present);
                }
                music();
                tick(&mut self.screen, &mut self.failure, present);
                self.stage = Stage::Catalogue(Box::new(Loader::new(vfs)));
            }
            Stage::Catalogue(mut loader) => {
                let (screen, failure) = (&mut self.screen, &mut self.failure);
                if loader.step(vfs, &mut || tick(screen, failure, present))? {
                    let catalogue = loader.finish(vfs);
                    catalogue.print_warnings();
                    self.stage = Stage::Interface(Box::new(catalogue));
                    tick(&mut self.screen, &mut self.failure, present);
                } else {
                    self.stage = Stage::Catalogue(loader);
                }
            }
            Stage::Interface(catalogue) => {
                let made = self.interface(*catalogue, present)?;
                self.stage = Stage::Lists(Box::new(made));
            }
            Stage::Lists(mut made) => {
                // A description file a turn: the maps of every one are read.
                if !made.scenarios_done {
                    made.scenarios_done = made.scenarios.step(vfs, self.expansions);
                } else if made.freeforms.step(vfs) {
                    return Ok(Some(self.menu(*made)));
                }
                self.stage = Stage::Lists(made);
            }
            Stage::Done => {}
        }
        Ok(None)
    }

    /// The interface, counted by its layouts.
    fn interface(
        &mut self,
        catalogue: Catalogue,
        present: &mut dyn FnMut(&Framebuffer) -> Result<(), CliError>,
    ) -> Result<Made, CliError> {
        let interface = load_interface(self.vfs, self.size, &self.show, &Fill::default())?
            .ok_or("no interface")?;
        let layouts = interface
            .tree
            .elements
            .iter()
            .filter(|e| matches!(e.kind, Kind::Layout))
            .count();
        for _ in 0..=layouts {
            tick(&mut self.screen, &mut self.failure, present);
        }
        if let Some(e) = self.failure.take() {
            return Err(e);
        }
        let mut lines = std::mem::take(&mut self.lines);
        lines.push(format!("steps {}", self.screen.steps()));
        match userdir::dir() {
            Some(dir) => {
                if let Err(e) = userdir::save(
                    &dir,
                    "UI",
                    "progresscalls",
                    &self.screen.steps().to_string(),
                ) {
                    rustyzoo::logln!("rustyzoo: warning: {e}");
                }
            }
            None => {
                rustyzoo::logln!(
                    "rustyzoo: warning: no user folder, the progress count is not kept"
                )
            }
        }
        Ok(Made {
            catalogue,
            interface,
            lines,
            scenarios: Scenarios::new(self.vfs),
            freeforms: Freeforms::new(self.vfs),
            scenarios_done: false,
        })
    }

    /// The main menu, with the lists.
    fn menu(&self, made: Made) -> Booted {
        let (vfs, expansions) = (self.vfs, self.expansions);
        let Made {
            catalogue,
            interface,
            lines,
            scenarios,
            freeforms,
            ..
        } = made;
        let mut menu = Menu::new(
            self.ini.clone(),
            vfs.root(),
            userdir::dir(),
            startup::product_version(vfs.root()),
            expansions,
        );
        let (pages, delay) = menu::credit_pages(vfs);
        menu.set_credits(pages, delay);
        menu.set_user_types(rustyzoo::usertext::user_made(&catalogue, &interface));
        menu.set_lists(scenarios.finish(), freeforms.finish());
        Booted {
            catalogue,
            interface,
            menu,
            lines,
        }
    }
}

/// Loads the game for a window of `size` pixels. `present` shows the start-up picture when the
/// bar moves; `music` is called where the menu music starts. The steps are counted as the original
/// counts its own (main menu 3.3 and M2): one per directory of the resource search, one per entity
/// type, one per layout of the interface and one after each stage, and the count is written to
/// `[UI] progresscalls` of the settings of the user at the end.
pub fn boot(
    vfs: &Vfs,
    ini: &Config,
    size: (u32, u32),
    show: &[i32],
    present: &mut dyn FnMut(&Framebuffer) -> Result<(), CliError>,
    music: &mut dyn FnMut(),
) -> Result<Booted, CliError> {
    let mut boot = Boot::new(vfs, ini, size, show, present)?;
    loop {
        if let Some(made) = boot.step(present, music)? {
            return Ok(made);
        }
    }
}
