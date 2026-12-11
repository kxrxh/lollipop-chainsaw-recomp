use super::progress::{begin, fail, log_preview, progress_detail, reporter};
use super::*;
use std::fs;

mod dialogs;
#[cfg(any(windows, target_os = "linux"))]
mod installation;
mod progress;
mod updates;

fn write_game_build(build: &Path) {
    fs::create_dir_all(build).unwrap();
    fs::write(build.join(platform::executable("lollipop")), "test game").unwrap();
    for name in crate::packages::RUNTIME {
        fs::write(build.join(name), "runtime").unwrap();
    }
    #[cfg(target_os = "linux")]
    fs::write(build.join("pipelines.txt"), "pipelines").unwrap();
    fs::write(build.join("shader-precompile-v1.ready"), "").unwrap();
}

fn init_ui() {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: false,
            renderer_name: Some("software".into()),
        },
    )))
    .unwrap();
}
