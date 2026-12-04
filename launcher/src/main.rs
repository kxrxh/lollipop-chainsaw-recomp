#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use anyhow::Result;
use slint::ComponentHandle;
fn main() {
    if let Err(error) = run() {
        eprintln!("{error:#}");
        #[cfg(windows)]
        if !std::env::args()
            .skip(1)
            .any(|s| s == "--prepare" || s == "--play")
        {
            rfd::MessageDialog::new()
                .set_title("Lollipop Chainsaw Launcher")
                .set_description(format!("{error:#}"))
                .set_level(rfd::MessageLevel::Error)
                .show();
        }
        std::process::exit(1);
    }
}
fn run() -> Result<()> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    if let Some(request) = lollipop_launcher::cli::Request::parse(
        &arguments,
        lollipop_launcher::platform::data_directory(),
    )? {
        return lollipop_launcher::cli::run(&request, &std::env::current_exe()?);
    }
    if arguments
        .first()
        .is_some_and(|s| s == lollipop_launcher::updater::FINISH)
    {
        return lollipop_launcher::updater::complete(&arguments);
    }
    if arguments.first().is_some_and(|s| s == "--version") {
        println!("{}", lollipop_launcher::releases::LAUNCHER_VERSION.trim());
        return Ok(());
    }
    let mut backend = slint::BackendSelector::new();
    if cfg!(windows)
        && std::env::var_os("STEAM_COMPAT_DATA_PATH").is_some()
        && std::env::var_os("SLINT_BACKEND").is_none()
    {
        // The launcher can run before a Wine OpenGL context is available.
        backend = backend.renderer_name("software".into());
    }
    backend.select()?;
    let controller = lollipop_launcher::ui::create(std::env::current_exe()?, None, true)?;
    controller.window.run()?;
    Ok(())
}
