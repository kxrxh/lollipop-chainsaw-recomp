use super::progress::{begin, fail, log_preview, progress_detail, reporter};
use super::*;
use std::fs;

mod dialogs;
#[cfg(any(windows, target_os = "linux"))]
mod installation;
mod progress;
mod updates;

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
