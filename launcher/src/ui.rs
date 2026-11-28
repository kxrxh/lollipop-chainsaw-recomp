use crate::{
    dlc, files, game, notes, packages, platform,
    releases::{self, Release},
    settings::{self, Settings},
    tools::{Progress, Reporter, Tools},
    updater,
};
use anyhow::{Context, Result};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, mpsc},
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
    let executable = platform::canonical_path(&executable).unwrap_or(executable);
    let window = MainWindow::new()?;
    window.set_game_supported(platform::GAME_AVAILABLE);
    window.set_game_version(releases::GAME_VERSION.trim().into());
    window.set_launcher_version(releases::LAUNCHER_VERSION.trim().into());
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
    let destination = installed
        .or_else(|| files::load_location(&location))
        .or_else(|| platform::legacy_location().and_then(|p| files::load_location(&p)));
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
    }));
    let (tx, rx) = mpsc::channel();
    reload_settings(&window, &mut state.borrow_mut());
    refresh_home(&window, &mut state.borrow_mut());
    refresh_costumes(&window, &state.borrow());
    set_notes(
        &window,
        "Release notes are loaded from the latest stable GitHub release.",
    );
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
            window.set_settings_dirty(true);
            window.set_settings_status("Unsaved changes · Save or Play to apply.".into());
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
fn refresh_home(window: &MainWindow, state: &mut State) {
    state.failure = false;
    window.set_busy(false);
    window.set_log_text("".into());
    window.set_detail("".into());
    let ready = state.destination.as_ref().is_some_and(|p| game::ready(p));
    let repair = state
        .destination
        .as_ref()
        .is_some_and(|p| game::can_update(p));
    window.set_ready(ready);
    window.set_repairable(repair);
    window.set_shaders_available(state.destination.as_ref().is_some_and(|p| {
        platform::build_directory(p)
            .join("shader-precompile-v1.ready")
            .is_file()
    }));
    window.set_destination(
        state
            .destination
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Select a game folder".into())
            .into(),
    );
    window.set_iso_name(
        state
            .source
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Select an ISO file".into())
            .into(),
    );
    window.set_installed_version(
        state
            .destination
            .as_ref()
            .map(|p| releases::installed_version(p))
            .unwrap_or_else(|| "Not installed".into())
            .into(),
    );
    let (status, heading, description, primary) = if !platform::GAME_AVAILABLE {
        (
            "Game port pending",
            "Native game port pending",
            "Setup and play unlock with the Linux/macOS game ports.",
            "Coming soon",
        )
    } else if ready {
        (
            "Ready to play",
            "Ready when you are.",
            "Jump back into San Romero.",
            "Play",
        )
    } else if repair {
        (
            "Repair needed",
            "Finish your game setup",
            "Rebuild from your imported disc. Your saves are kept.",
            "Repair game",
        )
    } else {
        (
            "Not installed",
            "Ready to get started?",
            "Install your Xbox 360 copy or locate an existing game.",
            if window.get_page() == 1 {
                "Install game"
            } else {
                "Set up game"
            },
        )
    };
    window.set_status(status.into());
    window.set_heading(heading.into());
    window.set_description(description.into());
    window.set_primary_label(primary.into());
    window.set_secondary_label("Locate game".into());
    window.set_primary_enabled(platform::GAME_AVAILABLE);
}
fn fail(window: &MainWindow, state: &mut State, message: &str) {
    state.failure = true;
    window.set_busy(false);
    window.set_heading("Needs attention".into());
    window.set_status("Needs attention".into());
    window.set_description(message.into());
    window.set_primary_label("Back to game".into());
    window.set_primary_enabled(true);
    if let Some(path) = state
        .destination
        .as_ref()
        .map(|p| p.join("out/launcher/latest.log"))
        .filter(|p| p.is_file())
    {
        window.set_secondary_label("Open launcher log".into());
        let log =
            fs::read_to_string(path).unwrap_or_else(|e| format!("Could not read the log: {e}"));
        window.set_log_text(log.chars().take(2 * 1024 * 1024).collect::<String>().into());
    }
}
fn refresh_fields(window: &MainWindow, state: &mut State) {
    state.choices.clear();
    let rows = settings::FIELDS
        .iter()
        .map(|f| {
            let mut choices: Vec<_> = f.choices.iter().map(|(v, _)| v.to_string()).collect();
            let mut labels: Vec<SharedString> =
                f.choices.iter().map(|(_, s)| (*s).into()).collect();
            let value = state
                .profile
                .as_ref()
                .and_then(|s| s.values.get(f.name))
                .map_or(f.default, String::as_str);
            let selected = if let Some(i) = choices.iter().position(|s| s == value) {
                i
            } else {
                choices.push(value.into());
                labels.push(format!("{value} / Custom").into());
                choices.len() - 1
            };
            state.choices.push(choices);
            SettingRow {
                label: f.label.into(),
                help: f.help.into(),
                choices: ModelRc::new(VecModel::from(labels)),
                selected: selected as i32,
            }
        })
        .collect::<Vec<_>>();
    window.set_fields(ModelRc::new(VecModel::from(rows)));
}
fn reload_settings(window: &MainWindow, state: &mut State) {
    state.profile = None;
    window.set_settings_dirty(false);
    if let Some(destination) = &state.destination {
        if game::ready(destination) || game::can_update(destination) {
            match Settings::load(destination) {
                Ok(settings) => {
                    state.profile = Some(settings);
                    window.set_settings_status("Changes apply on the next launch.".into());
                }
                Err(e) => window.set_settings_status(e.to_string().into()),
            }
        } else {
            window.set_settings_status(
                "Locate an installed game to configure graphics and display.".into(),
            );
        }
    } else {
        window.set_settings_status(
            "Locate an installed game to configure graphics and display.".into(),
        );
    }
    window.set_settings_available(state.profile.is_some());
    refresh_fields(window, state);
}
fn save_settings(window: &MainWindow, state: &mut State) -> bool {
    if !window.get_settings_dirty() {
        return true;
    }
    let result = (|| {
        let destination = state
            .destination
            .as_deref()
            .context("Choose a game folder first.")?;
        state
            .profile
            .as_ref()
            .context("Reload the settings first.")?
            .save(destination, &state.executable)
    })();
    match result {
        Ok(()) => {
            reload_settings(window, state);
            window.set_settings_status("Saved · Applies on the next launch.".into());
            true
        }
        Err(error) => {
            window.set_page(3);
            window.set_settings_status(format!("Could not save settings. {error:#}").into());
            false
        }
    }
}
fn refresh_costumes(window: &MainWindow, state: &State) {
    let packs = state.destination.as_ref().map(|p| dlc::list(p)).transpose();
    let installed = match packs {
        Ok(packs) => packs.unwrap_or_default(),
        Err(e) => {
            window.set_costume_status(e.to_string().into());
            Vec::new()
        }
    };
    window.set_installed_packs(ModelRc::new(VecModel::from(
        installed
            .into_iter()
            .map(|p| PackRow {
                name: p.name.into(),
                detail: "Installed".into(),
            })
            .collect::<Vec<_>>(),
    )));
    let candidates: Vec<PackRow> = state
        .import
        .as_ref()
        .map(|i| {
            i.packs
                .iter()
                .map(|p| PackRow {
                    name: p.name.clone().into(),
                    detail: format!(
                        "{} / {:.1} MiB{}",
                        p.source,
                        p.size as f64 / 1048576.0,
                        if state
                            .destination
                            .as_ref()
                            .is_some_and(|d| dlc::installed(d, &p.id))
                        {
                            " / Already installed"
                        } else {
                            ""
                        }
                    )
                    .into(),
                })
                .collect()
        })
        .unwrap_or_default();
    window.set_candidates(ModelRc::new(VecModel::from(candidates)));
}
fn set_notes(window: &MainWindow, markdown: &str) {
    window.set_notes(ModelRc::new(VecModel::from(
        notes::blocks(markdown)
            .into_iter()
            .map(|b| NoteBlock {
                content: slint::StyledText::from_markdown(&b.markdown)
                    .unwrap_or_else(|_| slint::StyledText::from_plain_text(&b.plain)),
                size: b.size,
                code: b.code,
            })
            .collect::<Vec<_>>(),
    )));
}
fn check_release(window: &MainWindow, tx: &mpsc::Sender<Event>) {
    if window.get_checking() || window.get_busy() {
        return;
    }
    window.set_checking(true);
    let tx = tx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(Event::Release(outcome(releases::latest())));
    });
}
fn reporter(tx: &mpsc::Sender<Event>) -> Reporter {
    let tx = tx.clone();
    Arc::new(move |p| {
        let _ = tx.send(Event::Progress(p));
    })
}
fn begin(window: &MainWindow, state: &mut State, heading: &str) {
    window.set_busy(true);
    window.set_heading(heading.into());
    window.set_description("Keep the launcher open while this finishes.".into());
    window.set_status("Working".into());
    window.set_primary_label("Working…".into());
    window.set_detail("".into());
    window.set_progress(-1);
    state.start = Instant::now();
}
fn handle(window: &MainWindow, state: &mut State, name: &str, tx: &mpsc::Sender<Event>) {
    if window.get_busy()
        || window.get_release_notes_open()
        || (window.get_help_open() && name != "notices")
    {
        return;
    }
    match name {
        "notices" => {
            let result = (|| -> Result<()> {
                let kit = packages::extract_kit(&state.data.join("source"))?;
                let rust = kit.join("launcher/assets/NOTICES.Rust");
                platform::open_path(if rust.is_file() {
                    rust
                } else {
                    kit.join("THIRD_PARTY.md")
                })
            })();
            if let Err(error) = result {
                window.set_description(format!("Couldn't open the notices. {error:#}").into());
            }
        }

        "primary" if state.failure => refresh_home(window, state),
        "primary" if !window.get_ready() && !window.get_repairable() && window.get_page() != 1 => {
            window.set_page(1)
        }
        "primary" | "repair" | "shaders" => {
            if let Err(e) = platform::require_game_support() {
                fail(window, state, &e.to_string());
                return;
            }
            if !save_settings(window, state) {
                return;
            }
            let Some(destination) = state.destination.clone() else {
                fail(window, state, "Choose a game folder first.");
                return;
            };
            let action = if name == "shaders" {
                game::Action::Shaders
            } else if name == "repair" || window.get_repairable() && !window.get_ready() {
                game::Action::Repair
            } else if window.get_ready() {
                game::Action::Play
            } else {
                game::Action::Install
            };
            let shortcut = window.get_desktop_shortcut()
                && (matches!(action, game::Action::Install)
                    || matches!(action, game::Action::Repair) && !window.get_ready());
            begin(
                window,
                state,
                if matches!(action, game::Action::Play) {
                    "Getting ready to play"
                } else {
                    "Preparing your game"
                },
            );
            let data = state.data.clone();
            let executable = state.executable.clone();
            let source = state.source.clone();
            let report = reporter(tx);
            let tx = tx.clone();
            std::thread::spawn(move || {
                let result = (|| {
                    let kit = packages::extract_kit(&data.join("source"))?;
                    game::run(
                        &kit,
                        &destination,
                        &executable,
                        source.as_deref(),
                        action,
                        report,
                    )?;
                    let message = if shortcut {
                        match updater::create_shortcut(&destination, &executable) {
                            Ok(()) => "Desktop shortcut created.".into(),
                            Err(e) => format!(
                                "Game setup finished. Couldn't create the desktop shortcut. {e}"
                            ),
                        }
                    } else if matches!(action, game::Action::Shaders) {
                        "Shader preparation complete. Ready when you are.".into()
                    } else {
                        String::new()
                    };
                    Ok(message)
                })();
                let _ = tx.send(Event::GameDone(outcome(result)));
            });
        }
        "choose-folder" | "secondary" => {
            if state.failure && name == "secondary" {
                if let Some(d) = &state.destination {
                    let _ = platform::open_path(d.join("out/launcher/latest.log"));
                }
                return;
            }
            if !save_settings(window, state) {
                return;
            }
            let mut picker = rfd::FileDialog::new().set_title("Choose your game folder");
            if let Some(path) = &state.destination {
                picker = picker.set_directory(path);
            }
            if let Some(path) = picker.pick_folder() {
                let path = platform::canonical_path(&path).unwrap_or(path);
                state.destination = Some(path.clone());
                state.import = None;
                let remembered = files::save_location(&state.location, &path);
                reload_settings(window, state);
                refresh_home(window, state);
                refresh_costumes(window, state);
                if let Err(e) = remembered {
                    window.set_description(
                        format!("Couldn't remember this folder for next time. {e}").into(),
                    );
                }
            }
        }
        "choose-iso" => {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Choose your Xbox 360 disc image")
                .add_filter("Xbox 360 disc image", &["iso"])
                .pick_file()
            {
                state.source = Some(path);
                refresh_home(window, state);
            }
        }
        "settings-save" => {
            save_settings(window, state);
        }
        "settings-reload" => reload_settings(window, state),
        "settings-recommended" => {
            if let Some(s) = &mut state.profile {
                s.recommended();
                window.set_settings_dirty(true);
                window.set_settings_status(
                    "Recommended settings selected · Save or Play to apply.".into(),
                );
                refresh_fields(window, state);
            }
        }
        "open-game" | "open-saves" => {
            if let Some(d) = &state.destination {
                let path = if name == "open-saves" {
                    d.join("user")
                } else {
                    d.clone()
                };
                if let Err(e) = platform::open_path(path) {
                    window.set_description(format!("Couldn't open the folder. {e}").into());
                }
            }
        }
        "shortcut" => {
            if let Some(destination) = state.destination.clone() {
                begin(window, state, "Creating desktop shortcut");
                let executable = state.executable.clone();
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(Event::Shortcut(outcome(updater::create_shortcut(
                        &destination,
                        &executable,
                    ))));
                });
            }
        }
        "check-updates" => check_release(window, tx),
        "view-release" => {
            let url = state
                .latest
                .as_ref()
                .map(|r| format!("{}/tag/{}", releases::PAGE, r.tag))
                .unwrap_or_else(|| releases::PAGE.into());
            if let Err(e) = platform::open_url(&url) {
                window.set_update_detail(e.to_string().into());
            }
        }
        "dismiss-update" => {
            state.dismissed = state.latest.as_ref().map(|r| r.tag.clone());
            window.set_update_notice(false);
        }
        "update-launcher" => {
            if window.get_checking() || !save_settings(window, state) {
                return;
            }
            begin(window, state, "Updating launcher");
            let executable = state.executable.clone();
            let data = state.data.clone();
            let report = reporter(tx);
            let tx = tx.clone();
            std::thread::spawn(move || {
                let result = (|| {
                    platform::require_game_support()?;
                    let release = releases::latest()?
                        .context("No stable launcher release is available yet.")?;
                    fs::create_dir_all(&data)?;
                    let tools = Tools::new(report, &data.join("launcher-update.log"))?;
                    updater::prepare(&release, &executable, &data.join("updates"), &tools)
                })();
                let _ = tx.send(Event::LauncherUpdate(outcome(result)));
            });
        }
        "dlc-zips" | "dlc-folder" => {
            if !window.get_ready() {
                return;
            }
            let paths = if name == "dlc-folder" {
                rfd::FileDialog::new()
                    .set_title("Choose DLC folder")
                    .pick_folder()
                    .map(|p| vec![p])
            } else {
                rfd::FileDialog::new()
                    .set_title("Choose DLC ZIPs")
                    .add_filter("ZIP archives", &["zip"])
                    .pick_files()
            };
            if let (Some(paths), Some(destination)) = (paths, state.destination.clone()) {
                begin(window, state, "Reading DLC packages");
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(Event::DlcScan(outcome(
                        dlc::scan(&paths, &destination.join("out/launcher/dlc")).map(Arc::new),
                    )));
                });
            }
        }
        "dlc-refresh" => refresh_costumes(window, state),
        "dlc-clear" => {
            state.import = None;
            refresh_costumes(window, state);
            window.set_costume_status("Selection cleared. Your installed packs were kept.".into());
        }
        "dlc-install" => {
            if let (Some(import), Some(destination)) =
                (state.import.clone(), state.destination.clone())
            {
                begin(window, state, "Installing DLC");
                let executable = state.executable.clone();
                let report = reporter(tx);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = (|| {
                        let tools =
                            Tools::new(report, &destination.join("out/launcher/dlc-install.log"))?;
                        dlc::install(&import, &destination, &executable, &tools)
                    })();
                    let _ = tx.send(Event::DlcDone(outcome(result)));
                });
            }
        }
        _ => (),
    }
}
fn receive(window: &MainWindow, state: &mut State, event: Event) {
    match event {
        Event::Progress(p) => {
            window.set_progress(p.percent);
            window.set_detail(
                format!(
                    "{} / {}{}",
                    p.activity,
                    p.status,
                    if p.percent >= 0 {
                        format!(" ({}%)", p.percent)
                    } else {
                        String::new()
                    }
                )
                .into(),
            );
            if p.activity == "Game is running" {
                window.set_status("In game".into());
                window.set_heading("Game is running".into());
                window.set_description("Close the game window to return to the launcher.".into());
            }
        }
        Event::Release(result) => {
            window.set_checking(false);
            match result {
                Ok(Some(release)) => {
                    let newer = releases::is_newer(&release.tag, releases::GAME_VERSION.trim())
                        .unwrap_or(false);
                    window.set_update_badge(newer);
                    window.set_update_notice(
                        newer && state.dismissed.as_deref() != Some(&release.tag),
                    );
                    window.set_update_notice_text(
                        format!("Recomp {} is available", release.tag).into(),
                    );
                    window.set_update_status(
                        if newer {
                            format!("Recomp {} is available", release.tag)
                        } else {
                            "You have the latest stable recomp release.".into()
                        }
                        .into(),
                    );
                    window.set_notes_heading(format!("What's new in {}", release.tag).into());
                    set_notes(
                        window,
                        release
                            .body
                            .as_deref()
                            .unwrap_or("No release notes were published."),
                    );
                    state.latest = Some(release);
                }
                Ok(None) => window.set_update_status("No stable release is available yet.".into()),
                Err(e) => {
                    window.set_update_status("Couldn't check for updates.".into());
                    window.set_update_detail(
                        format!("Check your connection and try again, or browse releases. {e}")
                            .into(),
                    );
                }
            }
        }
        Event::GameDone(result) => {
            refresh_home(window, state);
            reload_settings(window, state);
            refresh_costumes(window, state);
            match result {
                Ok(message) if !message.is_empty() => window.set_description(message.into()),
                Ok(_) => (),
                Err(e) => fail(window, state, &e),
            }
        }
        Event::DlcScan(result) => {
            refresh_home(window, state);
            match result {
                Ok(import) => {
                    window.set_costume_status(
                        format!(
                            "{} DLC pack(s) found. Review them before installing.",
                            import.packs.len()
                        )
                        .into(),
                    );
                    state.import = Some(import);
                    refresh_costumes(window, state);
                }
                Err(e) => window.set_costume_status(e.into()),
            }
        }
        Event::DlcDone(result) => {
            refresh_home(window, state);
            match result {
                Ok(()) => {
                    state.import = None;
                    window.set_costume_status("DLC installed. Restart the game to use it.".into());
                }
                Err(e) => window.set_costume_status(e.into()),
            }
            refresh_costumes(window, state);
        }
        Event::Shortcut(result) => {
            refresh_home(window, state);
            window.set_description(
                match result {
                    Ok(()) => "Desktop shortcut created.".into(),
                    Err(e) => e,
                }
                .into(),
            );
        }
        Event::LauncherUpdate(result) => {
            refresh_home(window, state);
            window.set_page(4);
            match result {
                Ok(Some((path, hash))) => {
                    match updater::start_replacement(&path, &state.executable, &hash) {
                        Ok(()) => std::process::exit(0),
                        Err(e) => window.set_update_detail(
                            format!("Couldn't update the launcher. {e:#}").into(),
                        ),
                    }
                }
                Ok(None) => window.set_update_status("You have the latest stable launcher.".into()),
                Err(e) => {
                    window.set_update_status("Couldn't update the launcher.".into());
                    window.set_update_detail(e.into());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_picker_defers_timer_events_until_the_state_is_released() {
        slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
            i_slint_backend_testing::TestingBackendOptions {
                mock_time: true,
                threading: false,
                renderer_name: Some("software".into()),
            },
        )))
        .unwrap();
        let temp = tempfile::tempdir().unwrap();
        let controller = create(
            temp.path().join("launcher.exe"),
            Some(temp.path().join("launcher-data/game-location.txt")),
            false,
        )
        .unwrap();
        controller.window.set_checking(true);
        controller
            .events
            .send(Event::Release(Err(
                "queued while the picker was open".into()
            )))
            .unwrap();

        // A native modal loop pumps Slint timers while handle() still owns State.
        let dialog_state = controller.state.borrow_mut();
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(110));
        slint::platform::update_timers_and_animations();
        assert!(controller.window.get_checking());

        drop(dialog_state);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(110));
        slint::platform::update_timers_and_animations();
        assert!(!controller.window.get_checking());
        assert_eq!(
            controller.window.get_update_status().as_str(),
            "Couldn't check for updates."
        );
        assert!(
            controller
                .window
                .get_update_detail()
                .contains("queued while the picker was open")
        );
    }
}
