mod actions;
mod events;
mod pages;
mod progress;
mod settings_page;
mod updates;

use actions::handle;
use events::receive;
use pages::{refresh_costumes, refresh_home};
use settings_page::{refresh_fields, reload_settings};
use updates::check_release;

use crate::{
    dlc, files, game, notes, platform,
    releases::{self, Release},
    settings::{self, Settings},
    tools::Progress,
};
use anyhow::Result;
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
slint::include_modules!();

type Outcome<T> = std::result::Result<T, String>;
enum Event {
    Progress(Progress),
    Release(Outcome<Option<Release>>),
    GameDone(Outcome<String>),
    DlcScan(Outcome<Arc<dlc::Import>>),
    DlcDone(Outcome<()>),
    LauncherUpdate(Outcome<Option<(PathBuf, String)>>),
    Shortcut(Outcome<()>),
}
fn outcome<T>(result: Result<T>) -> Outcome<T> {
    result.map_err(|e| format!("{e:#}"))
}

struct State {
    executable: PathBuf,
    data: PathBuf,
    location: PathBuf,
    destination: Option<PathBuf>,
    source: Option<PathBuf>,
    profile: Option<Settings>,
    choices: Vec<Vec<String>>,
    import: Option<Arc<dlc::Import>>,
    latest: Option<Release>,
    dismissed: Option<String>,
    failure: bool,
    start: Instant,
    progress: Arc<Mutex<Option<Progress>>>,
}
pub struct Controller {
    pub window: MainWindow,
    _timer: slint::Timer,
    #[cfg(test)]
    state: Rc<RefCell<State>>,
    #[cfg(test)]
    events: mpsc::Sender<Event>,
}

fn default_data(executable: &Path) -> PathBuf {
    if let Some(data) = platform::data_directory() {
        return data.join("cache/launcher");
    }
    #[cfg(windows)]
    {
        executable
            .parent()
            .unwrap_or(Path::new("."))
            .join("launcher-data")
    }
    #[cfg(not(windows))]
    {
        let _ = executable;
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        if cfg!(target_os = "macos") {
            home.join("Library/Application Support/Lollipop Chainsaw Recomp/launcher")
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(".local/share"))
                .join("lollipop-chainsaw-recomp/launcher")
        }
    }
}

pub fn create(
    executable: PathBuf,
    location_file: Option<PathBuf>,
    check_updates: bool,
) -> Result<Controller> {
    if let Some(data) = platform::data_directory() {
        anyhow::ensure!(
            data.is_absolute(),
            "The data folder must be an absolute path."
        );
        crate::files::no_links(&data)?;
        crate::game::initialize(&data)?;
    }
    let executable = platform::canonical_path(&executable).unwrap_or(executable);
    let window = MainWindow::new()?;
    window.set_windows_tools(cfg!(windows));
    window.set_game_supported(platform::GAME_AVAILABLE);
    window.set_managed_updates(platform::managed());
    window.set_game_version(releases::GAME_VERSION.trim().into());
    window.set_launcher_version(releases::LAUNCHER_VERSION.trim().into());
    #[cfg(feature = "main-source")]
    window
        .set_launcher_version(format!("{} (main test)", releases::LAUNCHER_VERSION.trim()).into());
    let data = location_file
        .as_ref()
        .and_then(|p| p.parent())
        .map(Path::to_owned)
        .unwrap_or_else(|| default_data(&executable));
    let location = location_file.unwrap_or_else(|| data.join("game-location.txt"));
    let installed = executable
        .parent()
        .filter(|p| game::ready(p) || game::can_update(p))
        .map(Path::to_owned);
    let destination = platform::data_directory()
        .or(installed)
        .or_else(|| files::load_location(&location));
    let destination = destination.map(|path| platform::canonical_path(&path).unwrap_or(path));
    let state = Rc::new(RefCell::new(State {
        executable,
        data,
        location,
        destination,
        source: None,
        profile: None,
        choices: Vec::new(),
        import: None,
        latest: None,
        dismissed: None,
        failure: false,
        start: Instant::now(),
        progress: Arc::default(),
    }));
    let (tx, rx) = mpsc::channel();
    reload_settings(&window, &mut state.borrow_mut());
    refresh_home(&window, &mut state.borrow_mut());
    refresh_costumes(&window, &state.borrow());
    let weak = window.as_weak();
    let action_state = state.clone();
    let action_tx = tx.clone();
    window.on_action(move |name| {
        if let Some(window) = weak.upgrade() {
            handle(
                &window,
                &mut action_state.borrow_mut(),
                name.as_str(),
                &action_tx,
            );
        }
    });
    let weak = window.as_weak();
    let field_state = state.clone();
    window.on_field_changed(move |index, choice| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        if window.get_busy() || index < 0 || choice < 0 {
            return;
        }
        let mut s = field_state.borrow_mut();
        let value = s
            .choices
            .get(index as usize)
            .and_then(|c| c.get(choice as usize))
            .cloned();
        if let (Some(field), Some(value)) = (settings::FIELDS.get(index as usize), value)
            && let Some(profile) = &mut s.profile
        {
            profile.values.insert(field.name.into(), value);
            refresh_fields(&window, &mut s);
        }
    });
    let weak = window.as_weak();
    window.on_web_link(move |url| {
        if let Some(window) = weak.upgrade()
            && let Some(url) = notes::link_target(url.as_str())
            && let Err(error) = platform::open_url(&url)
        {
            window.set_description(format!("Couldn't open the link. {error}").into());
        }
    });
    let weak = window.as_weak();
    window.on_window_action(move |action| {
        if let Some(window) = weak.upgrade() {
            match action.as_str() {
                "minimize" => window.window().set_minimized(true),
                "maximize" => window
                    .window()
                    .set_maximized(!window.window().is_maximized()),
                "close" if !window.get_busy() => {
                    let _ = slint::quit_event_loop();
                }
                _ => (),
            }
        }
    });
    let weak = window.as_weak();
    window.on_window_drag(move |dx, dy| {
        if let Some(window) = weak.upgrade() {
            {
                let position = window.window().position();
                let scale = window.window().scale_factor();
                window.window().set_position(slint::PhysicalPosition::new(
                    position.x + (dx * scale) as i32,
                    position.y + (dy * scale) as i32,
                ));
            }
        }
    });
    let weak = window.as_weak();
    window.on_window_resize(move |dx, dy| {
        if let Some(window) = weak.upgrade() {
            let size = window.window().size();
            let scale = window.window().scale_factor();
            window.window().set_size(slint::PhysicalSize::new(
                (size.width as f32 + dx * scale).max(900.0 * scale) as u32,
                (size.height as f32 + dy * scale).max(640.0 * scale) as u32,
            ));
        }
    });
    let weak = window.as_weak();
    window.window().on_close_requested(move || {
        if weak.upgrade().is_some_and(|w| w.get_busy()) {
            slint::CloseRequestResponse::KeepWindowShown
        } else {
            slint::CloseRequestResponse::HideWindow
        }
    });
    let timer = slint::Timer::default();
    let weak = window.as_weak();
    let tick_state = state.clone();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(100),
        move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            // Native pickers pump timers while the action still owns State. Keep events queued.
            let Ok(mut s) = tick_state.try_borrow_mut() else {
                return;
            };
            let progress = s.progress.lock().unwrap().take();
            if let Some(progress) = progress {
                receive(&window, &mut s, Event::Progress(progress));
            }
            while let Ok(event) = rx.try_recv() {
                receive(&window, &mut s, event);
            }
            if window.get_busy() {
                let seconds = s.start.elapsed().as_secs();
                window.set_elapsed(
                    format!(
                        "Elapsed {:02}:{:02}:{:02}",
                        seconds / 3600,
                        seconds / 60 % 60,
                        seconds % 60
                    )
                    .into(),
                );
            }
            if !window.get_busy() && !s.failure {
                let primary = if !platform::GAME_AVAILABLE {
                    "Coming soon"
                } else if s.destination.as_ref().is_some_and(|p| game::ready(p)) {
                    "Play"
                } else if s.destination.as_ref().is_some_and(|p| game::can_update(p)) {
                    "Repair game"
                } else if window.get_page() == 1 {
                    "Install game"
                } else {
                    "Set up game"
                };
                window.set_primary_label(primary.into());
                window.set_primary_enabled(
                    platform::GAME_AVAILABLE
                        && (window.get_page() != 1
                            || window.get_ready()
                            || window.get_repairable()
                            || (s.source.is_some() && s.destination.is_some())),
                );
            }
        },
    );
    if check_updates {
        check_release(&window, &tx);
    }
    Ok(Controller {
        window,
        _timer: timer,
        #[cfg(test)]
        state,
        #[cfg(test)]
        events: tx,
    })
}

#[cfg(test)]
mod tests;
