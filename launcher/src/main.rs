#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use anyhow::Result;
use slint::ComponentHandle;
fn main() {
    if let Err(error) = run() {
        eprintln!("{error:#}");
        #[cfg(windows)]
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
    slint::BackendSelector::new()
        .renderer_name("femtovg".into())
        .select()?;
    let controller = lollipop_launcher::ui::create(std::env::current_exe()?, None, true)?;
    controller.window.run()?;
    Ok(())
}
